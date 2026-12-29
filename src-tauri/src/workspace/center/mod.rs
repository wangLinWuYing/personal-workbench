mod commands;
mod docker;
mod platform;
mod scan;
mod trend;
pub use commands::*;
#[cfg(test)]
mod tests;

use super::{model, native, paths, Workspace};
use crate::{error, permit, Answer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::Path,
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use trend::Trend;

fn hash(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Ai,
    Dev,
    Docker,
    Database,
    Resident,
    Custom,
}
#[derive(Clone)]
enum Target {
    Process(i32),
    App(i32),
    Docker(String),
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    kind: Kind,
    name: String,
    location: String,
    cwd: Option<String>,
    ports: Vec<u16>,
    live: bool,
    available: bool,
    bytes: Option<u64>,
    cpu: Option<f64>,
    alerts: Vec<&'static str>,
    grant: Option<&'static str>,
    can_control: bool,
    app: bool,
    // The UI must present the current revision, not a PID, address or command.
    revision: String,
    #[serde(skip)]
    token: String,
    #[serde(skip)]
    ns: Option<f64>,
    #[serde(skip)]
    sampled: std::time::Instant,
    #[serde(skip)]
    target: Target,
}
impl Item {
    fn new(
        kind: Kind,
        name: &str,
        location: String,
        stable: &str,
        token: String,
        target: Target,
    ) -> Self {
        Self {
            id: hash(&format!("{kind:?}\0{stable}")),
            kind,
            name: name.into(),
            location,
            cwd: None,
            ports: vec![],
            live: true,
            available: true,
            bytes: None,
            cpu: None,
            alerts: vec![],
            grant: None,
            can_control: true,
            app: matches!(target, Target::App(_)),
            revision: hash(&token),
            token,
            ns: None,
            sampled: std::time::Instant::now(),
            target,
        }
    }
}

#[derive(Clone, Serialize)]
struct Application {
    id: String,
    name: String,
    favorite: bool,
    bytes: Option<u64>,
    path: String,
    #[serde(skip)]
    pid: Option<i32>,
    #[serde(skip)]
    token: Option<String>,
}
#[derive(Clone, Serialize, Default)]
pub struct Overview {
    at: u64,
    cpu: Option<f64>,
    used: Option<u64>,
    capacity: Option<u64>,
    items: Vec<Item>,
    docker: bool,
    ports: bool,
    running: bool,
    pressure: bool,
}
#[derive(Default)]
struct Monitor {
    view: Overview,
    apps: Vec<Application>,
    trends: HashMap<String, Trend>,
    temporary: HashMap<String, String>,
    intentional: HashMap<String, (String, u64)>,
    lost: HashMap<String, u64>,
    host: platform::Host,
}
impl Monitor {
    fn ingest(&mut self, batch: scan::Batch, now: u64, grants: &HashSet<String>) {
        let scan::Batch {
            mut items,
            apps,
            host,
            docker,
            ports,
            running,
        } = batch;
        let cpu = host
            .total
            .zip(self.host.total)
            .and_then(|(n, p)| n.checked_sub(p))
            .filter(|&n| n > 0)
            .and_then(|n| {
                Some((1. - (host.idle?.checked_sub(self.host.idle?)? as f64 / n as f64)) * 100.)
            })
            .map(|c| c.clamp(0., 100.));
        let threshold = host.capacity.map(|n| n * 9 / 10).unwrap_or(u64::MAX);
        let pressure = self
            .trends
            .entry("host".into())
            .or_default()
            .sample(now, cpu, host.used, threshold);
        let prev = std::mem::take(&mut self.view.items);
        self.apps = apps;
        let mut counts = HashMap::new();
        for row in &items {
            *counts.entry(row.id.clone()).or_insert(0) += 1;
        }
        for row in &mut items {
            if counts[&row.id] > 1 {
                // A shared listener may be a prefork server. Never pick an arbitrary worker.
                row.can_control = false;
                row.id = hash(&format!("{}\0{}", row.id, row.token));
            }
        }
        let mut known = HashSet::new();
        for row in &mut items {
            known.insert(row.id.clone());
            let old = prev.iter().find(|i| i.id == row.id);
            if row.live {
                self.lost.remove(&row.id);
                if let Some(old) = old.filter(|i| i.live && i.available && i.token == row.token) {
                    let elapsed = row
                        .sampled
                        .saturating_duration_since(old.sampled)
                        .as_secs_f64();
                    if elapsed < 0.25 {
                        row.ns = old.ns;
                        row.sampled = old.sampled;
                        row.cpu = old.cpu;
                        continue;
                    }
                    row.cpu = row
                        .ns
                        .zip(old.ns)
                        .filter(|(n, p)| n >= p && elapsed <= 20.)
                        .map(|(n, p)| (n - p) / 1e7 / elapsed);
                }
            } else if old.is_some_and(|o| o.live && !self.expected(o, now)) {
                self.lost.insert(row.id.clone(), now);
            }
        }
        for mut old in prev {
            if known.contains(&old.id) {
                continue;
            }
            let readable = match old.target {
                Target::Docker(_) => docker,
                Target::App(_) => running,
                Target::Process(_) => ports,
            };
            if readable {
                if old.live && !self.expected(&old, now) {
                    self.lost.insert(old.id.clone(), now);
                }
                old.live = false;
            }
            old.available = readable;
            old.can_control = false;
            old.cpu = None;
            old.bytes = None;
            old.ns = None;
            old.alerts.clear();
            if !readable
                || self
                    .lost
                    .get(&old.id)
                    .is_some_and(|at| now.saturating_sub(*at) < 3600)
                || grants.contains(&old.id)
            {
                items.push(old);
            }
        }
        let used_ports: HashSet<_> = items
            .iter()
            .filter(|i| i.live && i.available && i.kind != Kind::Docker)
            .flat_map(|i| i.ports.iter().copied())
            .collect();
        self.temporary.retain(|id, token| {
            items
                .iter()
                .any(|i| &i.id == id && i.available && i.can_control && &i.token == token)
        });
        self.intentional
            .retain(|_, (_, at)| now.saturating_sub(*at) < 45);
        self.lost.retain(|_, at| now.saturating_sub(*at) < 3600);
        for row in &mut items {
            row.grant = if grants.contains(&row.id) {
                Some("always")
            } else if self.temporary.contains_key(&row.id) {
                Some("once")
            } else {
                None
            };
            if !row.available {
                row.alerts.push("状态不可用");
            } else if !row.live && self.lost.contains_key(&row.id) {
                row.alerts.push(if row.kind == Kind::Ai {
                    "本地 AI 不可用"
                } else {
                    "服务意外退出"
                });
                if row.kind != Kind::Docker && row.ports.iter().any(|p| used_ports.contains(p)) {
                    row.alerts.push("端口已被占用");
                }
            }
            let limit = host.capacity.map_or(2 << 30, |c| (c / 4).min(2 << 30));
            if self
                .trends
                .entry(row.id.clone())
                .or_default()
                .sample(now, row.cpu, row.bytes, limit)
            {
                row.alerts.push("内存持续过高");
            }
        }
        self.trends.retain(|_, t| {
            t.points
                .back()
                .is_some_and(|p| now.saturating_sub(p.0) < 3600)
        });
        items.sort_by_key(|i| {
            (
                i.alerts.is_empty(),
                i.grant.is_none(),
                !i.live,
                i.name.to_lowercase(),
            )
        });
        self.view = Overview {
            at: now,
            cpu,
            used: host.used,
            capacity: host.capacity,
            pressure,
            items,
            docker,
            ports,
            running,
        };
        self.host = host;
    }
    fn expected(&self, row: &Item, now: u64) -> bool {
        self.intentional
            .get(&row.id)
            .is_some_and(|(token, at)| token == &row.token && now.saturating_sub(*at) < 45)
    }
    fn check(&self, id: &str, rev: &str) -> Answer<&Item> {
        self.view
            .items
            .iter()
            .find(|i| i.id == id && i.revision == rev && i.can_control && i.available)
            .ok_or_else(|| "服务已变化或当前只支持查看，请刷新后确认".into())
    }
    fn control(&mut self, id: &str, rev: &str, action: Operation, now: u64) -> Answer<()> {
        let row = self.check(id, rev)?;
        if row.grant.is_none() {
            return Err("请先手动授权接管".into());
        }
        let wake = action == Operation::Wake;
        let start = action == Operation::Start;
        if start == row.live || (wake && !row.app) {
            return Err("操作与当前状态不符".into());
        }
        match &row.target {
            Target::Process(pid) => {
                scan::check(*pid, row)?;
                platform::control(*pid, &row.token, false, false)?;
            }
            Target::App(pid) => platform::control(*pid, &row.token, true, wake)?,
            Target::Docker(container) => docker::control(container, &row.token, start)?,
        }
        if action == Operation::Stop {
            self.intentional
                .insert(id.to_owned(), (row.token.clone(), now));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Center {
    monitor: Mutex<Monitor>,
    serial: Mutex<()>,
    catalog: Mutex<(u64, Vec<String>)>,
    containers: Mutex<docker::Cache>,
    expanded: Mutex<HashMap<String, tauri::LogicalSize<f64>>>,
}
impl Center {
    pub fn forget_size(&self, label: &str) {
        if let Ok(mut sizes) = self.expanded.lock() {
            sizes.remove(label);
        }
    }
    fn poll(&self, ws: &Workspace) -> Answer<()> {
        let extra = {
            let store = ws.store()?;
            let mut stmt = store
                .db
                .prepare("SELECT path,custom FROM center_apps")
                .map_err(error)?;
            let mut apps = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))
                .map_err(error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(error)?;
            for p in &store.projects {
                for path in p.applications() {
                    apps.push((path.into(), false));
                }
            }
            apps
        };
        let now = model::now();
        let paths = {
            let mut list = self.catalog.lock().map_err(error)?;
            if now.saturating_sub(list.0) >= 60 {
                *list = (now, scan::catalog(&extra));
            }
            list.1.clone()
        };
        let custom = extra
            .iter()
            .filter(|(_, on)| *on)
            .map(|(p, _)| p.clone())
            .collect();
        let mut batch = scan::collect(&paths, &custom);
        if let Some(containers) = self.containers.lock().map_err(error)?.current() {
            batch.items.extend(containers.iter().cloned());
            batch.docker = true;
        }
        let grants = {
            let store = ws.store()?;
            let mut stmt = store
                .db
                .prepare("SELECT path FROM center_apps WHERE favorite=1")
                .map_err(error)?;
            let favorites = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(error)?
                .collect::<Result<HashSet<_>, _>>()
                .map_err(error)?;
            for a in &mut batch.apps {
                a.favorite = favorites.contains(&a.path);
            }
            let mut stmt = store
                .db
                .prepare("SELECT id FROM center_grants")
                .map_err(error)?;
            let grants = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(error)?
                .collect::<Result<HashSet<_>, _>>()
                .map_err(error)?;
            grants
        };
        self.monitor
            .lock()
            .map_err(error)?
            .ingest(batch, model::now(), &grants);
        Ok(())
    }
    fn changed(app: &AppHandle) {
        // A single payload-free invalidation. Each reader retains its own permissions.
        let _ = app.emit("center-changed", ());
    }
    // A slow local engine must not stall host metrics and app discovery.
    fn refresh_docker(&self) -> Answer<()> {
        let started = std::time::Instant::now();
        let items = docker::list();
        self.containers
            .lock()
            .map_err(error)?
            .replace(started, items);
        Ok(())
    }
    fn has_readers(app: &AppHandle) -> bool {
        ["main", "quick", "service"].iter().any(|label| {
            app.get_webview_window(label).is_some_and(|w| {
                w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false)
            })
        })
    }
    fn wait_for_sample(app: &AppHandle) {
        use std::time::Duration;
        // Keep the gap below the trend discontinuity threshold (20 seconds).
        for _ in 0..3 {
            std::thread::sleep(Duration::from_secs(5));
            if Self::has_readers(app) {
                break;
            }
        }
    }
    pub fn start(app: AppHandle) {
        // Let the system WebView start before catalog enumeration and lsof.
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            Self::start_sampling(app);
        });
    }
    fn start_sampling(app: AppHandle) {
        let docker_app = app.clone();
        std::thread::spawn(move || loop {
            let service = docker_app.state::<Center>();
            let _ = service.refresh_docker();
            Self::wait_for_sample(&docker_app);
        });
        std::thread::spawn(move || loop {
            let service = app.state::<Center>();
            if let Ok(_guard) = service.serial.try_lock() {
                if service.poll(&app.state::<Workspace>()).is_ok() && Self::has_readers(&app) {
                    Self::changed(&app);
                }
            }
            Self::wait_for_sample(&app);
        });
    }
}
