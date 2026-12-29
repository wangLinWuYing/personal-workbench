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
        let mut opened = HashSet::new();
        let mut check_at = None;
        let mut pending = HashSet::new();
        let mut flush = None;
        loop {
            let timeout = flush
                .unwrap_or(next)
                .min(next)
                .min(check_at.unwrap_or(next))
                .saturating_duration_since(Instant::now());
            match rx.recv_timeout(timeout) {
                Ok(Request::Dirty(id)) => {
                    pending.insert(id);
                    flush.get_or_insert_with(|| Instant::now() + Duration::from_millis(650));
                }
                Ok(Request::Open(project)) => {
                    // A burst of switches still checks every distinct project.
                    // Keep a deadline even for removal (None) to prune watchers.
                    opened.extend(project);
                    check_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(200));
                }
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
            if check_at.is_some_and(|t| Instant::now() >= t) {
                let _ = self.run(&app, Some(&opened), true);
                opened.clear();
                check_at = None;
            }
            if Instant::now() >= next {
                let _ = self.run(&app, None, true);
                next = Instant::now() + Duration::from_secs(120);
                pending.clear();
                flush = None;
            } else if flush.is_some_and(|t| t <= Instant::now()) {
                let _ = self.run(&app, Some(&pending), false);
                pending.clear();
                flush = None;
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
