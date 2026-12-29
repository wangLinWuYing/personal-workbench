use super::*;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::{self, SyncSender},
    time::{Duration, Instant},
};

#[derive(Default, Serialize)]
pub struct ResultCount {
    added: usize,
    failed: usize,
}
enum Request {
    Open(Option<String>),
    Dirty(String),
    Refresh(Option<String>, mpsc::Sender<ResultCount>),
}
struct Queue(SyncSender<Request>);

fn watch(
    id: String,
    path: PathBuf,
    excluded: Option<PathBuf>,
    queue: SyncSender<Request>,
) -> Option<RecommendedWatcher> {
    if path.parent().is_none()
        || !path.is_dir()
        || path.canonicalize().ok()? != path
        || excluded.as_ref().is_some_and(|d| path.starts_with(d))
    {
        return None;
    }
    let root = path.clone();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        if let Ok(event) = result {
            if event.kind.is_access() {
                return;
            }
            if !event.need_rescan()
                && !event.paths.is_empty()
                && !event.paths.iter().any(|p| {
                    !excluded.as_ref().is_some_and(|x| p.starts_with(x))
                        && p.strip_prefix(&root).is_ok_and(scan::relevant)
                })
            {
                return;
            }
        }
        // Bursts are coalesced. Periodic reconciliation catches dropped notifications.
        let _ = queue.try_send(Request::Dirty(id.clone()));
    })
    .ok()?;
    watcher.watch(&path, RecursiveMode::Recursive).ok()?;
    Some(watcher)
}

// Only requests received before a walk may be coalesced. Changes arriving
// during a walk stay on the channel and are handled by the next iteration.
#[derive(Default)]
struct Checks {
    opened: HashSet<String>,
    dirty: HashSet<String>,
    check_at: Option<Instant>,
    flush: Option<Instant>,
}
impl Checks {
    fn open(&mut self, project: Option<String>, now: Instant) {
        if let Some(id) = project {
            self.dirty.remove(&id);
            self.opened.insert(id);
            if self.dirty.is_empty() {
                self.flush = None;
            }
        }
        // A removal (None) also needs a pass to release stale watchers.
        self.check_at
            .get_or_insert(now + Duration::from_millis(200));
    }
    fn change(&mut self, id: String, now: Instant) {
        if !self.opened.contains(&id) {
            self.dirty.insert(id);
            self.flush.get_or_insert(now + Duration::from_millis(650));
        }
    }
    fn deadline(&self, next: Instant) -> Instant {
        self.flush
            .unwrap_or(next)
            .min(next)
            .min(self.check_at.unwrap_or(next))
    }
    fn take_opened(&mut self, now: Instant) -> Option<HashSet<String>> {
        if self.check_at? > now {
            return None;
        }
        self.check_at = None;
        Some(std::mem::take(&mut self.opened))
    }
    fn take_dirty(&mut self, now: Instant) -> Option<HashSet<String>> {
        if self.flush? > now {
            return None;
        }
        self.flush = None;
        Some(std::mem::take(&mut self.dirty))
    }
}

struct Worker {
    tx: SyncSender<Request>,
    excluded: Option<PathBuf>,
    watchers: HashMap<String, (PathBuf, RecommendedWatcher)>,
}
impl Worker {
    fn run(
        &mut self,
        app: &AppHandle,
        only: Option<&HashSet<String>>,
        catchup: bool,
    ) -> Answer<ResultCount> {
        let ws = app.state::<Workspace>();
        let projects: HashMap<String, PathBuf> = ws
            .store()?
            .projects
            .iter()
            .map(|p| (p.id.clone(), p.config.root.clone().into()))
            .collect();
        self.watchers
            .retain(|id, (root, _)| projects.get(id) == Some(root));
        let mut result = ResultCount::default();
        for (id, root) in projects {
            if only.is_some_and(|ids| !ids.contains(&id)) {
                continue;
            }
            if !self.watchers.contains_key(&id) {
                if let Some(w) = watch(
                    id.clone(),
                    root.clone(),
                    self.excluded.clone(),
                    self.tx.clone(),
                ) {
                    self.watchers.insert(id.clone(), (root.clone(), w));
                }
            }
            let watching = self.watchers.contains_key(&id);
            match scan::reconcile(&ws, &id, &root, self.excluded.as_deref(), catchup, watching) {
                Ok(n) => result.added += n,
                Err(_) => {
                    self.watchers.remove(&id);
                    result.failed += 1;
                }
            }
        }
        changed(app);
        Ok(result)
    }
    fn listen(mut self, app: AppHandle, rx: mpsc::Receiver<Request>) {
        let _ = self.run(&app, None, true);
        let mut next = Instant::now() + Duration::from_secs(120);
        let mut prune = Instant::now() + Duration::from_secs(3600);
        let mut checks = Checks::default();
        loop {
            let timeout = checks
                .deadline(next)
                .saturating_duration_since(Instant::now());
            match rx.recv_timeout(timeout) {
                Ok(Request::Dirty(id)) => checks.change(id, Instant::now()),
                Ok(Request::Open(project)) => checks.open(project, Instant::now()),
                Ok(Request::Refresh(project, reply)) => {
                    let ids = project.map(|id| HashSet::from([id]));
                    if let Ok(counts) = self.run(&app, ids.as_ref(), true) {
                        let _ = reply.send(counts);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if Instant::now() >= prune {
                if let Ok(store) = app.state::<Workspace>().store() {
                    let _ = expire(&store.db, now());
                    if let Some(vault) = &app.state::<Workspace>().backups {
                        let _ = vault.prune(now());
                    }
                }
                prune = Instant::now() + Duration::from_secs(3600);
            }
            if Instant::now() >= next {
                let _ = self.run(&app, None, true);
                next = Instant::now() + Duration::from_secs(120);
                checks = Checks::default();
            } else {
                if let Some(ids) = checks.take_opened(Instant::now()) {
                    let _ = self.run(&app, Some(&ids), true);
                }
                if let Some(ids) = checks.take_dirty(Instant::now()) {
                    let _ = self.run(&app, Some(&ids), false);
                }
            }
        }
    }
}

pub fn start(app: AppHandle, dir: Option<&Path>) {
    let (tx, rx) = mpsc::sync_channel(256);
    app.manage(Queue(tx.clone()));
    let worker = Worker {
        tx,
        excluded: dir.and_then(|p| p.canonicalize().ok()),
        watchers: HashMap::new(),
    };
    std::thread::spawn(move || worker.listen(app, rx));
}
pub fn check(app: &AppHandle, project: Option<&str>) {
    let _ = app
        .state::<Queue>()
        .0
        .try_send(Request::Open(project.map(str::to_owned)));
}
#[tauri::command]
pub async fn memory_check(
    window: WebviewWindow,
    app: AppHandle,
    project: Option<String>,
) -> Answer<ResultCount> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = &project {
            app.state::<Workspace>().store()?.get(id)?;
        }
        let (tx, rx) = mpsc::channel();
        app.state::<Queue>()
            .0
            .try_send(Request::Refresh(project, tx))
            .map_err(|_| "正在检查项目，请稍后重试")?;
        rx.recv_timeout(Duration::from_secs(120))
            .map_err(|_| "补查仍未完成，请稍后查看时间线".into())
    })
    .await
    .map_err(error)?
}

#[test]
fn switches_absorb_matching_watcher_bursts_without_losing_later_writes() {
    let now = Instant::now();
    let mut checks = Checks::default();
    let ms = |n| now + Duration::from_millis(n);
    checks.change("A".into(), now);
    checks.change("C".into(), now);
    for i in 0..10_000 {
        let id = if i % 2 == 0 { "A" } else { "B" };
        checks.open(Some(id.into()), ms(i / 100));
        checks.change(id.into(), ms(i / 100));
    }
    assert_eq!(checks.deadline(ms(120_000)), ms(200));
    assert!(checks.take_opened(ms(199)).is_none());
    assert_eq!(
        checks.take_opened(ms(200)).unwrap(),
        HashSet::from(["A".into(), "B".into()])
    );
    assert_eq!(
        checks.take_dirty(ms(650)).unwrap(),
        HashSet::from(["C".into()])
    );
    checks.change("A".into(), ms(651));
    assert_eq!(
        checks.take_dirty(ms(1301)).unwrap(),
        HashSet::from(["A".into()])
    );
    checks.open(None, ms(1500));
    assert!(checks.take_opened(ms(1700)).unwrap().is_empty());
}
