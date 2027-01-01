pub mod backup_preview;
pub mod backups;
pub mod center;
pub mod handoff;
pub mod layout;
pub mod library;
pub mod memory;
mod model;
mod native;
mod paths;
pub mod placement;
pub mod reports;
mod store;
#[cfg(test)]
mod tests;

use crate::{error, notify, permit, present, record, Answer};
use model::{Action, Config, Kind};
use paths::Pick;
use rusqlite::Connection;
use serde::Serialize;
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
pub use store::Overview;
use store::{Job, Start, Store};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

// Close the store first, then explicitly release the lock. A concurrent
// fork can briefly keep the file description alive after we close our handle.
struct WorkspaceLock(File);
impl Drop for WorkspaceLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub struct Workspace {
    state: Mutex<Store>,
    scanner: library::Scanner,
    // Serialize only native dispatch, never hold the database lock while waiting for an app.
    launcher: Mutex<()>,
    _lock: Option<WorkspaceLock>,
    backups: Option<backups::Vault>,
}

impl Workspace {
    pub fn new(dir: Option<&Path>) -> Answer<Self> {
        let (store, lock, backups) = if let Some(root) = dir {
            let lock = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(root.join("workbench.lock"))
                .map_err(error)?;
            lock.try_lock()
                .map_err(|_| "此数据目录已在另一个工作台中打开")?;
            let lock = WorkspaceLock(lock);
            let (store, vault) = backups::open(root)?;
            (store, Some(lock), Some(vault))
        } else {
            (
                Store::new(Connection::open_in_memory().map_err(error)?)?,
                None,
                None,
            )
        };
        Ok(Self {
            state: Mutex::new(store),
            backups,
            scanner: library::Scanner::default(),
            launcher: Mutex::new(()),
            _lock: lock,
        })
    }
    fn store(&self) -> Answer<MutexGuard<'_, Store>> {
        self.state.lock().map_err(error)
    }
    pub fn snapshot(&self, label: &str) -> Answer<Option<Overview>> {
        match label {
            "main" | "quick" => self.store()?.overview(label == "main").map(Some),
            "project" => self.store()?.current_only().map(Some),
            _ => Ok(None),
        }
    }
    #[cfg(any(target_os = "macos", test))]
    pub fn active_project_id(&self) -> Option<String> {
        self.store().ok()?.overview(false).ok()?.active
    }
    #[cfg(any(target_os = "macos", test))]
    pub fn select_matching_project(
        &self,
        id: Option<&str>,
        name: Option<&str>,
    ) -> Option<(String, String, usize)> {
        let mut store = self.store().ok()?;
        // An explicit ID is authoritative. Names are a fallback only for
        // name-only routes, and must be unique across the project library.
        let found = if let Some(key) = id {
            store.projects.iter().find(|p| p.id == key)?
        } else {
            let name = name?.trim();
            let mut matches = store
                .projects
                .iter()
                .filter(|p| p.config.name.trim() == name);
            let hit = matches.next()?;
            if matches.next().is_some() {
                return None;
            }
            hit
        };
        let pid = found.id.clone();
        let pname = found.config.name.clone();
        let count = store.projects.len();
        store.select(&pid).ok()?;
        Some((pid, pname, count))
    }
}

pub fn can_inspect() -> bool {
    native::trusted()
}

#[derive(Serialize, Clone)]
struct DropSelection {
    items: Vec<Pick>,
    errors: Vec<String>,
}

// No IPC accepts a raw path for issuing native file selection authority.
pub fn dropped(app: AppHandle, files: Vec<PathBuf>) {
    tauri::async_runtime::spawn_blocking(move || {
        let mut selected = DropSelection {
            items: Vec::new(),
            errors: Vec::new(),
        };
        if files.len() > 64 {
            selected.errors.push("一次最多拖入 64 项".into());
        }
        for path in files.into_iter().take(64) {
            match paths::pick(&path) {
                Ok(item) => selected.items.push(item),
                Err(e) => selected.errors.push(e),
            }
        }
        if let Ok(mut store) = app.state::<Workspace>().store() {
            for item in &selected.items {
                store.choices.register(item);
            }
        }
        let _ = app.emit_to("main", "workbench-files", selected);
    });
}

#[tauri::command]
pub async fn choose_location(
    window: WebviewWindow,
    app: AppHandle,
    kind: Kind,
) -> Answer<Option<Pick>> {
    permit(window.label(), "edit")?;
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(native::choose(kind));
    })
    .map_err(error)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = rx.recv().map_err(error)?? else {
            return Ok(None);
        };
        let item = paths::pick(Path::new(&path))?;
        match (kind, item.kind) {
            (Kind::Root, Kind::Folder) | (Kind::Project, Kind::File | Kind::Folder) => (),
            (expected, actual) if expected == actual => (),
            _ => return Err("类型不匹配，请选择对应的文件、目录或应用".into()),
        }
        app.state::<Workspace>().store()?.choices.register(&item);
        Ok(Some(item))
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub fn save_project(
    window: WebviewWindow,
    app: AppHandle,
    id: Option<String>,
    revision: u64,
    config: Config,
    forget: bool,
) -> Answer<String> {
    permit(window.label(), "edit")?;
    let key = app
        .state::<Workspace>()
        .store()?
        .save(id, revision, config, forget)?;
    memory::check(&app, Some(&key));
    notify(&app);
    Ok(key)
}

#[tauri::command]
pub fn remove_project(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
    revision: u64,
) -> Answer<()> {
    permit(window.label(), "edit")?;
    app.state::<Workspace>().store()?.remove(&id, revision)?;
    memory::check(&app, None);
    notify(&app);
    Ok(())
}

#[tauri::command]
pub fn select_project(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
    details: bool,
    board: Option<bool>,
    ticket: Option<bool>,
    require_current: Option<bool>,
) -> Answer<Option<String>> {
    if !matches!(window.label(), "main" | "project" | "quick") {
        return Err("此窗口无法切换项目".into());
    }
    let (previous, activated) = {
        let state = app.state::<Workspace>();
        let mut store = state.store()?;
        store.ensure_current(window.label(), &id, require_current.unwrap_or(false))?;
        store.select(&id)?;
        let activated = store
            .get(&id)
            .ok()
            .map(|p| (p.id.clone(), p.config.name.clone(), store.projects.len()));
        let previous = if window.label() == "main" {
            store.previous()?
        } else {
            None
        };
        (previous, activated)
    };
    if let Some((pid, pname, count)) = activated {
        crate::suite::notify_project_activated(&app, &pid, &pname, count);
    }
    memory::check(&app, Some(&id));
    if window.label() == "main" {
        // The caller already knows the selected ID. Other windows still need
        // their own permission-scoped snapshots.
        app.emit("selection-changed", ()).map_err(error)?;
    } else {
        notify(&app);
    }
    if details || board == Some(true) {
        present(&app, "main")?;
        let event = if ticket == Some(true) {
            "show-ticket"
        } else if details {
            "show-project"
        } else {
            "show-board"
        };
        app.emit_to("main", event, &id).map_err(error)?;
    }
    Ok(previous)
}

fn execute(app: &AppHandle, job: &Job, source: &str) -> Answer<()> {
    let state = app.state::<Workspace>();
    loop {
        let guard = state.launcher.lock().map_err(error)?;
        let Some(task) = state.store()?.next(job)? else {
            break;
        };
        notify(app);
        let outcome = native::launch(&task.target, task.previous.as_deref(), job.force);
        let done = state.store()?.finish(job, &task, outcome)?;
        drop(guard);
        notify(app);
        if done {
            break;
        }
    }
    let summary = {
        let store = state.store()?;
        let p = store.get(&job.project)?;
        if p.run.as_ref().is_none_or(|r| r.id != job.run) {
            return Ok(());
        }
        p.summary(false)?
    };
    let msg = format!(
        "启动结果 · 已完成 {} 项，未确认 {} 项，未完成 {} 项",
        summary.done, summary.unknown, summary.failed
    );
    record(app, source, &msg)
}

#[tauri::command]
pub fn launch_project(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
    revision: u64,
    action: Action,
    require_current: Option<bool>,
) -> Answer<Option<String>> {
    let source = window.label().to_owned();
    let (start, activated) = {
        let state = app.state::<Workspace>();
        let mut store = state.store()?;
        // Check and launch under the same lock, before writing any job.
        if require_current.unwrap_or(false) {
            store.ensure_current(&source, &id, true)?;
        }
        let start = store.begin(&id, revision, &source, action)?;
        let activated = store
            .get(&id)
            .ok()
            .map(|p| (p.id.clone(), p.config.name.clone(), store.projects.len()));
        (start, activated)
    };
    if let Some((pid, pname, count)) = activated {
        crate::suite::notify_project_activated(&app, &pid, &pname, count);
    }
    memory::check(&app, Some(&id));
    notify(&app);
    match start {
        Start::Work(job) => {
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = execute(&app, &job, &source) {
                    let _ = app.emit_to("main", "launch-error", e);
                    notify(&app);
                }
            });
            Ok(None)
        }
        Start::Joined => Ok(Some("已处理相同请求，请查看当前结果".into())),
        Start::Updated(s) => Ok(Some(s.into())),
    }
}
