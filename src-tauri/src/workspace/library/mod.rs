pub mod references;
pub(super) mod scan;
#[cfg(test)]
pub(super) mod tests;
use super::{
    model::{id, Kind, Target},
    native, paths,
    store::Store,
    Workspace,
};
use crate::{error, permit, present, Answer};
use rusqlite::{params, Connection};
pub use scan::Scanner;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

pub(super) fn init(db: &Connection) -> Answer<()> {
    db.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS media_roots(
            id TEXT PRIMARY KEY,path TEXT NOT NULL UNIQUE,checked INTEGER,problem TEXT);
        CREATE TABLE IF NOT EXISTS media(id TEXT PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS media_paths(
            source TEXT NOT NULL REFERENCES media_roots(id) ON DELETE CASCADE,
            path TEXT NOT NULL,identity TEXT NOT NULL,
            asset TEXT NOT NULL REFERENCES media(id) ON DELETE CASCADE,
            bytes INTEGER NOT NULL,modified INTEGER NOT NULL,PRIMARY KEY(source,path));
        CREATE INDEX IF NOT EXISTS media_by_asset ON media_paths(asset);
        CREATE INDEX IF NOT EXISTS media_recent ON media_paths(modified DESC,path);
        CREATE TABLE IF NOT EXISTS media_links(
            asset TEXT NOT NULL REFERENCES media(id) ON DELETE CASCADE,
            project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            PRIMARY KEY(asset,project));
        CREATE TABLE IF NOT EXISTS media_decisions(
            asset TEXT NOT NULL, project TEXT NOT NULL,
            note TEXT NOT NULL REFERENCES memory_entries(id) ON DELETE CASCADE,
            PRIMARY KEY(asset,project,note),
            FOREIGN KEY(asset,project) REFERENCES media_links(asset,project) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS media_views(name TEXT PRIMARY KEY, project TEXT REFERENCES projects(id) ON DELETE CASCADE, query TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS media_by_project ON media_links(project);
    ",
    )
    .map_err(error)
}
#[derive(Serialize, Clone, Debug)]
struct Source {
    id: String,
    path: String,
    checked: Option<u64>,
    problem: Option<String>,
    count: u64,
}
#[derive(Serialize, Debug, Clone)]
pub struct Asset {
    id: String,
    source: String,
    path: String,
    name: String,
    kind: String,
    bytes: u64,
    modified: u64,
    offline: bool,
    projects: Vec<String>,
}
#[derive(Serialize, Debug, Default)]
struct Stats {
    count: usize,
    bytes: u64,
    offline: usize,
}
impl Stats {
    fn add(&mut self, a: &Asset) {
        self.count += 1;
        self.bytes = self.bytes.saturating_add(a.bytes);
        self.offline += usize::from(a.offline);
    }
}
#[derive(Serialize, Debug)]
struct Group {
    key: String,
    name: String,
    #[serde(flatten)]
    stats: Stats,
}
#[derive(Serialize, Debug)]
pub struct View {
    sources: Vec<Source>,
    totals: Stats,
    groups: Vec<Group>,
    matches: usize,
    items: Vec<Asset>,
    busy: bool,
}
#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum By {
    #[default]
    Location,
    Project,
    Kind,
}
#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
enum Smart {
    #[default]
    All,
    Week,
    Orphan,
    Offline,
    Shared,
}
#[derive(Deserialize, Serialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    smart: Smart,
    recent: bool,
    project: Option<String>,
    by: By,
    group: Option<String>,
    search: String,
    offset: usize,
    limit: Option<usize>,
}

impl Store {
    fn sources(&self, counts: bool) -> Answer<Vec<Source>> {
        // A background scan only needs the source list, not per-root statistics.
        let mut stmt = self
            .db
            .prepare(
                "SELECT id,path,checked,problem,CASE WHEN ?1 THEN
              (SELECT count(DISTINCT asset) FROM media_paths WHERE source=r.id) ELSE 0 END
              FROM media_roots r ORDER BY r.rowid",
            )
            .map_err(error)?;
        let rows = stmt
            .query_map([counts], |r| {
                Ok(Source {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    checked: r.get(2)?,
                    problem: r.get(3)?,
                    count: r.get(4)?,
                })
            })
            .map_err(error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(error)
    }
    fn scan_sources(&self, only: Option<&str>) -> Answer<Vec<Source>> {
        let mut sources = self.sources(false)?;
        if let Some(key) = only {
            sources.retain(|s| s.id == key);
            if sources.is_empty() {
                return Err("目录已移除，请刷新后再试".into());
            }
        }
        Ok(sources)
    }
    fn add_source(&self, path: &str) -> Answer<String> {
        self.choices.check(path, Kind::Folder)?;
        if Path::new(path).parent().is_none() {
            return Err("请选择具体的素材目录".into());
        }
        let key = id();
        if self
            .db
            .execute(
                "INSERT OR IGNORE INTO media_roots(id,path) VALUES(?1,?2)",
                params![key, path],
            )
            .map_err(error)?
            == 0
        {
            return Err("该目录已在素材库中".into());
        }
        Ok(key)
    }
    fn remove_source(&mut self, key: &str) -> Answer<()> {
        let tx = self.db.transaction().map_err(error)?;
        if tx
            .execute("DELETE FROM media_roots WHERE id=?1", [key])
            .map_err(error)?
            == 0
        {
            return Err("目录已移除".into());
        }
        scan::cleanup(&tx)?;
        tx.commit().map_err(error)
    }
    fn link_assets(&mut self, ids: &[String], project: &str, link: bool) -> Answer<()> {
        self.get(project)?;
        if ids.is_empty() || ids.len() > 500 {
            return Err("一次可关联 1 到 500 项素材".into());
        }
        let tx = self.db.transaction().map_err(error)?;
        let mut count = 0;
        for key in ids {
            let sql = if link {
                "INSERT OR IGNORE INTO media_links(asset,project) VALUES(?1,?2)"
            } else {
                "DELETE FROM media_links WHERE asset=?1 AND project=?2"
            };
            count += tx
                .execute(sql, params![key, project])
                .map_err(|_| "素材已变更，请刷新后重试")?;
        }
        if count > 0 {
            let title = if link {
                "关联素材"
            } else {
                "解除素材关联"
            };
            super::memory::action(&tx, project, "main", title, &format!("{count} 项素材"))?;
        }
        tx.commit().map_err(error)
    }
    fn assets(&self, only: Option<&str>, project: Option<&str>) -> Answer<Vec<Asset>> {
        let mut links: HashMap<String, Vec<String>> = HashMap::new();
        // Keep point lookups indexed when rendering many thumbnails.
        let filter = if only.is_some() {
            "asset=?1"
        } else if project.is_some() {
            "asset IN (SELECT asset FROM media_links WHERE project=?1)"
        } else {
            "?1 IS NULL"
        };
        let mut stmt = self
            .db
            .prepare(&format!(
                "SELECT asset,project FROM media_links WHERE {filter} ORDER BY project"
            ))
            .map_err(error)?;
        let mut rows = stmt.query([only.or(project)]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            links
                .entry(row.get(0).map_err(error)?)
                .or_default()
                .push(row.get(1).map_err(error)?);
        }
        // Overlapping roots and hard links have one representative. Prefer an online,
        // more specific directory, then the first path for deterministic grouping.
        let mut stmt = self
            .db
            .prepare(&format!(
                "SELECT p.asset,p.source,p.path,p.bytes,p.modified,r.problem IS NOT NULL
            FROM media_paths p JOIN media_roots r ON p.source=r.id WHERE {filter}
            ORDER BY r.problem IS NOT NULL,length(r.path) DESC,p.path"
            ))
            .map_err(error)?;
        let mut rows = stmt.query([only.or(project)]).map_err(error)?;
        let mut seen = HashSet::new();
        let mut assets = vec![];
        while let Some(r) = rows.next().map_err(error)? {
            let id: String = r.get(0).map_err(error)?;
            if !seen.insert(id.clone()) {
                continue;
            }
            let path: String = r.get(2).map_err(error)?;
            let name = Path::new(&path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let kind = file_kind(&name);
            assets.push(Asset {
                projects: links.remove(&id).unwrap_or_default(),
                id,
                path,
                name,
                kind,
                source: r.get(1).map_err(error)?,
                bytes: r.get(3).map_err(error)?,
                modified: r.get(4).map_err(error)?,
                offline: r.get(5).map_err(error)?,
            });
        }
        assets.sort_by_key(|a| std::cmp::Reverse(a.modified));
        Ok(assets)
    }
    fn asset(&self, key: &str) -> Answer<Asset> {
        self.assets(Some(key), None)?
            .pop()
            .ok_or_else(|| "素材已移除或目录已更新".into())
    }
    // The dashboard needs exact totals and at most six thumbnails. There is
    // exactly one path per asset when the counts match: scans and removals
    // prune orphaned assets in the same transaction. Otherwise use the normal
    // canonicalization for overlapping roots, offline volumes and hard links.
    fn recent(&self, project: Option<&str>) -> Answer<View> {
        let mut totals = Stats::default();
        let items = if project.is_none()
            && self
                .db
                .query_row(
                    "SELECT (SELECT count(*) FROM media)=(SELECT count(*) FROM media_paths)",
                    [],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(error)?
        {
            // Accumulate in Rust to keep saturating byte counts for sparse files.
            let mut sizes = self
                .db
                .prepare(
                    "SELECT bytes,r.problem IS NOT NULL FROM media_paths p
                JOIN media_roots r ON p.source=r.id",
                )
                .map_err(error)?;
            let mut rows = sizes.query([]).map_err(error)?;
            while let Some(row) = rows.next().map_err(error)? {
                totals.count += 1;
                totals.bytes = totals.bytes.saturating_add(row.get(0).map_err(error)?);
                totals.offline += usize::from(row.get::<_, bool>(1).map_err(error)?);
            }
            let mut stmt = self
                .db
                .prepare(
                    "SELECT p.asset FROM media_paths p JOIN media_roots r ON p.source=r.id
                 ORDER BY p.modified DESC,r.problem IS NOT NULL,length(r.path) DESC,p.path LIMIT 6",
                )
                .map_err(error)?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(error)?;
            ids.map(|id| self.asset(&id.map_err(error)?))
                .collect::<Answer<_>>()?
        } else {
            let mut assets = self.assets(None, project)?;
            for asset in &assets {
                totals.add(asset);
            }
            assets.truncate(6);
            assets
        };
        Ok(View {
            sources: vec![],
            groups: vec![],
            matches: totals.count,
            items,
            totals,
            busy: false,
        })
    }
    fn view(&self, q: Query) -> Answer<View> {
        if let Some(project) = &q.project {
            self.get(project)?;
        }
        if q.recent {
            return self.recent(q.project.as_deref());
        }
        let sources = self.sources(true)?;
        let mut groups: HashMap<String, Group> = HashMap::new();
        let mut totals = Stats::default();
        let mut matches = 0;
        let mut items = vec![];
        let search = q.search.trim().to_lowercase();
        let limit = q.limit.unwrap_or(48).clamp(1, 120);
        let cutoff = super::model::now().saturating_sub(7 * 86400) * 1000;
        for asset in self.assets(None, q.project.as_deref())? {
            let include = match q.smart {
                Smart::All => true,
                Smart::Week => asset.modified >= cutoff,
                Smart::Orphan => asset.projects.is_empty(),
                Smart::Offline => asset.offline,
                Smart::Shared => asset.projects.len() > 1,
            };
            if !include {
                continue;
            }
            totals.add(&asset);
            let mut selected = q.group.is_none();
            let mut group = |key: &str, name: &str| {
                if q.group.as_deref() == Some(key) {
                    selected = true;
                }
                groups
                    .entry(key.into())
                    .or_insert_with(|| Group {
                        key: key.into(),
                        name: name.into(),
                        stats: Stats::default(),
                    })
                    .stats
                    .add(&asset)
            };
            match q.by {
                By::Location => {
                    if let Some(s) = sources.iter().find(|s| s.id == asset.source) {
                        group(&s.id, &s.path)
                    }
                }
                By::Kind => group(&asset.kind, &asset.kind),
                By::Project if asset.projects.is_empty() => group("none", "未关联"),
                By::Project => {
                    for project in &asset.projects {
                        group(project, &self.get(project)?.config.name)
                    }
                }
            }
            if selected && (search.is_empty() || asset.path.to_lowercase().contains(&search)) {
                if matches >= q.offset && items.len() < limit {
                    items.push(asset);
                }
                matches += 1;
            }
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by(|a, b| {
            b.stats
                .count
                .cmp(&a.stats.count)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.key.cmp(&b.key))
        });
        Ok(View {
            sources,
            groups,
            totals,
            items,
            matches,
            busy: false,
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Scan {},
    ScanSource {
        id: String,
    },
    Cancel {},
    Add {
        path: String,
    },
    Remove {
        id: String,
    },
    Link {
        ids: Vec<String>,
        project: String,
        link: bool,
    },
}
fn changed(app: &AppHandle) {
    let _ = app.emit_to("main", "media-changed", ());
}

#[tauri::command]
pub async fn media_change(window: WebviewWindow, app: AppHandle, change: Change) -> Answer<()> {
    permit(window.label(), "edit")?;
    tauri::async_runtime::spawn_blocking(move || {
        let ws = app.state::<Workspace>();
        let scanner = &ws.scanner;
        let result = (|| {
            match change {
                Change::Cancel {} => {
                    scanner.cancel();
                    return Ok(());
                }
                Change::Link { ids, project, link } => {
                    ws.store()?.link_assets(&ids, &project, link)?;
                    super::memory::changed(&app);
                    return Ok(());
                }
                _ => (),
            }
            let _guard = scanner.begin()?;
            // A targeted refresh resolves only an existing source ID. A raw
            // path is accepted solely on the native-picker-authorized add path.
            let only = match change {
                Change::Remove { id } => return ws.store()?.remove_source(&id),
                Change::Add { path } => Some(ws.store()?.add_source(&path)?),
                Change::ScanSource { id } => Some(id),
                Change::Scan {} => None,
                Change::Link { .. } | Change::Cancel {} => unreachable!(),
            };
            let sources = ws.store()?.scan_sources(only.as_deref())?;
            changed(&app);
            for source in sources {
                let files = scanner.walk(&source.path)?;
                ws.store()?.apply_scan(&source, files, scanner)?;
                changed(&app);
            }
            Ok(())
        })();
        changed(&app);
        result
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub async fn media_view(window: WebviewWindow, app: AppHandle, query: Query) -> Answer<View> {
    permit(window.label(), "edit")?;
    tauri::async_runtime::spawn_blocking(move || {
        let ws = app.state::<Workspace>();
        let mut view = ws.store()?.view(query)?;
        view.busy = ws.scanner.busy();
        Ok(view)
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub fn media_item(
    window: WebviewWindow,
    workspace: State<'_, Workspace>,
    id: String,
) -> Answer<Asset> {
    permit(window.label(), "edit")?;
    workspace.store()?.asset(&id)
}

#[derive(Serialize)]
pub struct Hit {
    id: String,
    name: String,
    kind: String,
}
fn file_kind(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && s.len() <= 18)
        .unwrap_or("其他")
        .to_uppercase()
}
impl Store {
    fn quick_search(&self, text: &str) -> Answer<Vec<Hit>> {
        let query = text.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        if words.is_empty() {
            return Ok(vec![]);
        }
        // Stream newest paths; avoid loading project associations or sorting the library.
        // Only matching names need the same representative check as the full view.
        let mut scan = self
            .db
            .prepare("SELECT rowid,asset,path FROM media_paths ORDER BY modified DESC,path")
            .map_err(error)?;
        let mut preferred = self
            .db
            .prepare(
                "SELECT p.rowid FROM media_paths p JOIN media_roots r ON p.source=r.id
                 WHERE p.asset=?1
                 ORDER BY r.problem IS NOT NULL,length(r.path) DESC,p.path,p.rowid LIMIT 1",
            )
            .map_err(error)?;
        let mut rows = scan.query([]).map_err(error)?;
        let mut hits = Vec::new();
        while let Some(row) = rows.next().map_err(error)? {
            let path = row.get_ref(2).map_err(error)?.as_str().map_err(error)?;
            let Some(name) = Path::new(path).file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_lowercase();
            if !words.iter().all(|word| lower.contains(word)) {
                continue;
            }
            let id: String = row.get(1).map_err(error)?;
            let chosen: i64 = preferred.query_row([&id], |r| r.get(0)).map_err(error)?;
            if chosen != row.get::<_, i64>(0).map_err(error)? {
                continue;
            }
            hits.push(Hit {
                id,
                name: name.into(),
                kind: file_kind(name),
            });
            if hits.len() == 8 {
                break;
            }
        }
        Ok(hits)
    }
}

#[tauri::command]
pub async fn media_search(
    window: WebviewWindow,
    app: AppHandle,
    search: String,
) -> Answer<Vec<Hit>> {
    if window.label() != "quick" {
        return Err("仅快捷面板可用".into());
    }
    if search.trim().is_empty() {
        return Ok(vec![]);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ws = app.state::<Workspace>();
        let store = ws.store()?;
        store.quick_search(&search)
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub fn media_show(window: WebviewWindow, app: AppHandle, id: String) -> Answer<()> {
    if window.label() != "quick" {
        return Err("仅快捷面板可用".into());
    }
    app.state::<Workspace>().store()?.asset(&id)?;
    present(&app, "main")?;
    app.emit_to("main", "show-media", id).map_err(error)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileAction {
    Thumb,
    Preview,
    Open,
    Reveal,
}

fn checked(a: &Asset) -> Answer<Target> {
    if a.offline {
        return Err("目录离线，请重新连接后刷新".into());
    }
    let target = Target {
        kind: Kind::File,
        path: a.path.clone(),
        app: None,
    };
    paths::preflight(&target)?;
    Ok(target)
}

// Only render in the WebView's image context, never as a document or inline HTML.
fn svg_image(path: &str) -> Answer<String> {
    use base64::prelude::{Engine as _, BASE64_STANDARD};
    use std::io::Read;
    const LIMIT: u64 = 1024 * 1024;
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut buf))
        .map_err(error)?;
    if buf.len() as u64 > LIMIT
        || !std::str::from_utf8(&buf).is_ok_and(|s| {
            s.contains("<svg") && !s.contains("<!ENTITY") && !s.contains("<!DOCTYPE")
        })
    {
        return Err("该 SVG 不支持预览，请使用系统应用查看".into());
    }
    Ok(format!(
        "data:image/svg+xml;base64,{}",
        BASE64_STANDARD.encode(buf)
    ))
}

#[tauri::command]
pub async fn media_file(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
    action: FileAction,
) -> Answer<String> {
    permit(window.label(), "edit")?;
    tauri::async_runtime::spawn_blocking(move || {
        let ws = app.state::<Workspace>();
        let asset = ws.store()?.asset(&id)?;
        let target = checked(&asset)?;
        match action {
            FileAction::Open => {
                let _guard = ws.launcher.lock().map_err(error)?;
                let outcome = native::launch(&target, None, true);
                if outcome.status == super::model::Status::Failed {
                    return Err(outcome.message);
                }
                Ok(outcome.message)
            }
            FileAction::Reveal => native::reveal(&target.path),
            FileAction::Thumb | FileAction::Preview => {
                let small = matches!(action, FileAction::Thumb);
                match asset.kind.as_str() {
                    "PNG" | "JPEG" | "JPG" | "HEIC" | "HEIF" | "GIF" | "WEBP" | "TIFF" | "TIF"
                    | "BMP" | "AVIF" | "ICO" | "PDF" | "PSD" => {
                        native::thumbnail(&target.path, if small { 320 } else { 1400 })
                    }
                    "SVG" => svg_image(&target.path),
                    "TXT" | "MD" | "CSV" | "JSON" | "LOG" | "YAML" | "TOML" if !small => {
                        use std::io::Read;
                        let mut buf = vec![];
                        std::fs::File::open(&target.path)
                            .and_then(|f| f.take(24576).read_to_end(&mut buf))
                            .map_err(error)?;
                        Ok(format!("text:{}", String::from_utf8_lossy(&buf)))
                    }
                    _ => Err("此类型可在系统应用中查看".into()),
                }
            }
        }
    })
    .await
    .map_err(error)?
}
#[tauri::command]
pub async fn app_icon(
    window: WebviewWindow,
    app: AppHandle,
    project: String,
    index: usize,
) -> Answer<String> {
    permit(window.label(), "edit")?;
    tauri::async_runtime::spawn_blocking(move || {
        let path = app
            .state::<Workspace>()
            .store()?
            .get(&project)?
            .applications()
            .get(index)
            .ok_or("应用已更改")?
            .to_string();
        paths::preflight(&Target {
            kind: Kind::App,
            path: path.clone(),
            app: None,
        })?;
        native::thumbnail(&path, 0)
    })
    .await
    .map_err(error)?
}
