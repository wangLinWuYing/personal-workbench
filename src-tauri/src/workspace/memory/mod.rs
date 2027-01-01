pub mod drafts;
pub mod focus;
pub mod planner;
mod scan;
#[cfg(test)]
mod tests;
mod worker;
pub use worker::*;

use super::{
    model::{id, now, Record, Status},
    store::Store,
    Workspace,
};
use crate::{error, permit, Answer};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const KEEP: u64 = 90 * 86400;
pub(super) fn init(db: &Connection) -> Answer<()> {
    db.execute_batch("
        CREATE TABLE IF NOT EXISTS focus_session(
           singleton INTEGER PRIMARY KEY CHECK(singleton=1),
           token TEXT NOT NULL,project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
           task TEXT NOT NULL,remaining INTEGER NOT NULL CHECK(remaining BETWEEN 1 AND 1500),since INTEGER
        );
        CREATE TABLE IF NOT EXISTS local_drafts(
           project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
           ticket INTEGER NOT NULL,title TEXT NOT NULL,detail TEXT NOT NULL,
           pins TEXT NOT NULL DEFAULT '[]',PRIMARY KEY(project,ticket)
        );
        CREATE TABLE IF NOT EXISTS memory_entries(
            id TEXT PRIMARY KEY, project TEXT REFERENCES projects(id) ON DELETE SET NULL,
            archived TEXT, kind TEXT NOT NULL, source TEXT NOT NULL,
            title TEXT NOT NULL, detail TEXT NOT NULL,
            observed INTEGER NOT NULL, occurred INTEGER, since INTEGER,
            revision INTEGER NOT NULL DEFAULT 1, edited INTEGER, done INTEGER NOT NULL DEFAULT 0
        );
        -- Reverse scans of an ascending index also yield rowid DESC on ties.
        DROP INDEX IF EXISTS memory_time;
        CREATE TABLE IF NOT EXISTS ticket_pins(
           note TEXT NOT NULL REFERENCES memory_entries(id) ON DELETE CASCADE,
           project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
           key TEXT NOT NULL,identity TEXT NOT NULL,modified TEXT NOT NULL,PRIMARY KEY(note,key)
        );
        CREATE INDEX IF NOT EXISTS memory_chronological ON memory_entries(observed);
        CREATE INDEX IF NOT EXISTS memory_project ON memory_entries(project,observed DESC);
        CREATE INDEX IF NOT EXISTS memory_todos ON memory_entries(done,project,observed DESC)
            WHERE kind='note' AND title='待办' AND project IS NOT NULL;
        CREATE TABLE IF NOT EXISTS memory_state(
            project TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
            checked INTEGER, snapshot BLOB, issue TEXT, watching INTEGER NOT NULL DEFAULT 0
        );
        CREATE TRIGGER IF NOT EXISTS memory_archive BEFORE DELETE ON projects
        BEGIN
            DELETE FROM memory_entries WHERE project=OLD.id AND kind!='note';
            UPDATE memory_entries SET archived=json_extract(OLD.document,'$.config.name') WHERE project=OLD.id;
        END;
        -- Old v7 databases already have memory_archive. Invalidate edits made
        -- from their pre-deletion project view without rewriting the archive.
        CREATE TRIGGER IF NOT EXISTS memory_archive_revision AFTER UPDATE OF archived ON memory_entries
        WHEN OLD.archived IS NULL AND NEW.archived IS NOT NULL
        BEGIN
            UPDATE memory_entries SET revision=revision+1 WHERE id=NEW.id;
        END;
        CREATE TRIGGER IF NOT EXISTS memory_reset AFTER UPDATE OF root ON projects
        WHEN NEW.root<>OLD.root BEGIN DELETE FROM memory_state WHERE project=OLD.id; END;
    ").map_err(error)?;
    if !db
        .prepare("SELECT 1 FROM pragma_table_info('local_drafts') WHERE name='pins'")
        .map_err(error)?
        .exists([])
        .map_err(error)?
    {
        db.execute_batch("ALTER TABLE local_drafts ADD COLUMN pins TEXT NOT NULL DEFAULT '[]'")
            .map_err(error)?;
    }
    planner::init(db)?;
    expire(db, now())?;
    Ok(())
}

// The cutoff applies to recorded observations, not the unknown time of a deletion.
// References in later reports can use the entry ID without copying this row.
fn expire(db: &Connection, at: u64) -> Answer<usize> {
    let cutoff = at.saturating_sub(KEEP);
    let removed = db
        .execute(
            "DELETE FROM memory_entries WHERE kind!='note' AND observed<?1",
            [cutoff],
        )
        .map_err(error)?;
    db.execute("DELETE FROM memory_state WHERE checked<?1", [cutoff])
        .map_err(error)?;
    Ok(removed)
}

struct Entry<'a> {
    kind: &'a str,
    source: &'a str,
    title: &'a str,
    detail: &'a str,
    observed: u64,
    occurred: Option<u64>,
    since: Option<u64>,
}
impl Entry<'_> {
    fn insert(&self, db: &Connection, project: &str) -> Answer<()> {
        db.prepare_cached(
            "INSERT INTO memory_entries(id,project,kind,source,title,detail,observed,occurred,since)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)").map_err(error)?
            .execute(params![id(),project,self.kind,self.source,self.title,self.detail,self.observed,self.occurred,self.since,
            ])
            .map_err(error)?;
        Ok(())
    }
}

pub(super) fn action(
    db: &Connection,
    project: &str,
    source: &str,
    title: &str,
    detail: &str,
) -> Answer<()> {
    let at = now();
    Entry {
        kind: "action",
        source,
        title,
        detail,
        observed: at,
        occurred: Some(at),
        since: None,
    }
    .insert(db, project)
}

// In the same transaction as the project write. Merely selecting a project
// or joining an existing launch is not another piece of work.
pub(super) fn settings(db: &Connection, old: Option<&Record>, record: &Record) -> Answer<()> {
    if let Some(prior) = old.filter(|p| p.revision != record.revision && p.config != record.config)
    {
        let a = &prior.config;
        let b = &record.config;
        let fields = [
            (a.name != b.name, "项目名称"),
            (a.root != b.root, "主文件夹"),
            (a.resources != b.resources, "关联资源"),
            (a.plans != b.plans, "启动方案"),
            (
                a.mode != b.mode || a.pinned != b.pinned || a.next != b.next,
                "继续工作方式",
            ),
        ];
        let changes = fields
            .into_iter()
            .filter_map(|(changed, field)| changed.then_some(field))
            .collect::<Vec<_>>();
        return action(db, &record.id, "main", "更新项目设置", &changes.join("、"));
    }
    Ok(())
}

pub(super) fn launch(db: &Connection, old: Option<&Record>, record: &Record) -> Answer<()> {
    let Some(run) = record.run.as_ref().filter(|r| !r.busy()) else {
        return Ok(());
    };
    let Some(prior) = old.and_then(|p| p.run.as_ref()).filter(|r| r.id == run.id) else {
        return Ok(());
    };
    let finished = prior.busy();
    let confirmed = prior
        .items
        .iter()
        .zip(&run.items)
        .any(|(a, b)| a.status == Status::Unknown && b.status.success());
    if !finished && !confirmed {
        return Ok(());
    }
    let done = run.items.iter().filter(|i| i.status.success()).count();
    let unknown = run
        .items
        .iter()
        .filter(|i| i.status == Status::Unknown)
        .count();
    let failed = run.items.len() - done - unknown;
    let labels = run
        .items
        .iter()
        .map(|i| i.target.label())
        .collect::<Vec<_>>()
        .join("、");
    let title = if finished {
        format!("启动 · {}", run.title)
    } else {
        format!("确认打开 · {}", run.title)
    };
    let detail = format!("{labels}\n完成 {done} 项 · 未确认 {unknown} 项 · 未完成 {failed} 项");
    let source = if confirmed { "main" } else { &run.source };
    action(db, &record.id, source, &title, &detail)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    todo_done: Option<bool>,
    project: Option<String>,
    kind: Option<String>,
    source: Option<String>,
    search: Option<String>,
    from: Option<u64>,
    until: Option<u64>,
    limit: Option<usize>,
    offset: Option<usize>,
}
#[derive(Serialize, Debug)]
struct Row {
    id: String,
    project: Option<String>,
    archived: Option<String>,
    kind: String,
    source: String,
    title: String,
    detail: String,
    observed: u64,
    occurred: Option<u64>,
    since: Option<u64>,
    revision: u64,
    edited: Option<u64>,
    done: bool,
}
#[derive(Serialize)]
struct Checkpoint {
    project: String,
    checked: Option<u64>,
    issue: Option<String>,
    watching: bool,
}
#[derive(Serialize)]
pub struct View {
    pending: u64,
    items: Vec<Row>,
    total: u64,
    states: Vec<Checkpoint>,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Edit {
    Note {
        #[serde(default)]
        ticket: bool,
        project: String,
        title: String,
        detail: String,
    },
    Update {
        id: String,
        revision: u64,
        title: String,
        detail: String,
    },
    Toggle {
        id: String,
        revision: u64,
    },
    Delete {
        id: String,
        revision: u64,
    },
}

fn validate(title: &str, detail: &str, note: bool) -> Answer<()> {
    if title.is_empty()
        || title.chars().count() > 250
        || title.contains(['\n', '\r', '\0'])
        || detail.is_empty()
        || detail.chars().count() > 12000
        || detail.contains('\0')
    {
        return Err("标题需为 1 至 250 字，内容需为 1 至 12000 字".into());
    }
    if note && !matches!(title, "笔记" | "决定" | "验证" | "待办") {
        return Err("不支持的笔记类型".into());
    }
    Ok(())
}
const COLUMNS: &str =
    "id,project,archived,kind,source,title,detail,observed,occurred,since,revision,edited,done";
const TODO: &str = "kind='note' AND title='待办' AND project IS NOT NULL";
fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        project: r.get(1)?,
        archived: r.get(2)?,
        kind: r.get(3)?,
        source: r.get(4)?,
        title: r.get(5)?,
        detail: r.get(6)?,
        observed: r.get(7)?,
        occurred: r.get(8)?,
        since: r.get(9)?,
        revision: r.get(10)?,
        edited: r.get(11)?,
        done: r.get(12)?,
    })
}

#[derive(Serialize)]
pub struct Card {
    pending: u64,
    items: Vec<Row>,
}

impl Store {
    // Home cards need neither the entire timeline count nor watcher details.
    // Prefer a direct project predicate so SQLite can seek memory_project.
    fn card(&self, project: Option<&str>, tasks: bool) -> Answer<Card> {
        if let Some(id) = project {
            self.get(id)?;
        }
        let scope = if project.is_some() {
            "project=?1"
        } else {
            "?1 IS NULL"
        };
        let todo = format!("{scope} AND {TODO} AND done=0");
        let pending: u64 = self
            .db
            .query_row(
                &format!("SELECT count(*) FROM memory_entries WHERE {todo}"),
                [project],
                |r| r.get(0),
            )
            .map_err(error)?;
        let rows = |filter: &str, limit: usize| -> Answer<Vec<Row>> {
            let sql = format!(
                "SELECT {COLUMNS} FROM memory_entries WHERE {filter}
                ORDER BY observed DESC,rowid DESC LIMIT {limit}"
            );
            let mut stmt = self.db.prepare(&sql).map_err(error)?;
            let result = stmt.query_map([project], read_row).map_err(error)?;
            result.collect::<Result<Vec<_>, _>>().map_err(error)
        };
        let items = if tasks {
            rows(&todo, 3)?
        } else {
            let cutoff = now().saturating_sub(KEEP);
            let mut latest = rows(
                &format!("{scope} AND (observed>={cutoff} OR kind='note')"),
                3,
            )?;
            if project.is_some() && pending > 0 {
                if let Some(next) = rows(&todo, 1)?.pop() {
                    latest.retain(|r| r.id != next.id);
                    latest.insert(0, next);
                    latest.truncate(3);
                }
            }
            latest
        };
        Ok(Card { pending, items })
    }

    // Local calendar boundaries come from the webview (including DST).
    // Keep both queries index-only. Never transfer titles or paths for the chart.
    fn week(&self, project: Option<&str>, edges: &[u64]) -> Answer<Vec<u64>> {
        if edges.len() != 7 * 12 + 1
            || edges[0] < now().saturating_sub(KEEP)
            || edges
                .windows(2)
                .any(|t| t[1] < t[0] || t[1] - t[0] > 6 * 3600)
            || edges[84] - edges[0] > 8 * 86400
        {
            return Err("无效的足迹时间范围".into());
        }
        let sql = if let Some(id) = project {
            self.get(id)?;
            "SELECT count(*) FROM memory_entries WHERE observed>=?1 AND observed<?2 AND project=?3"
        } else {
            "SELECT count(*) FROM memory_entries WHERE observed>=?1 AND observed<?2"
        };
        let mut count = self.db.prepare_cached(sql).map_err(error)?;
        edges
            .windows(2)
            .map(|t| {
                let read = |r: &rusqlite::Row<'_>| r.get(0);
                if let Some(id) = project {
                    count.query_row(params![t[0], t[1], id], read)
                } else {
                    count.query_row(params![t[0], t[1]], read)
                }
                .map_err(error)
            })
            .collect()
    }

    fn timeline(&self, q: Query) -> Answer<View> {
        if let Some(p) = q.project.as_deref() {
            self.get(p)?;
        }
        let cutoff = now().saturating_sub(KEEP);
        // The badge is scoped to live projects and independent of pagination,
        // free text and dates. Archived notes remain in the full timeline.
        let pending = self.db.query_row(
            &format!("SELECT count(*) FROM memory_entries WHERE {TODO} AND done=0 AND (?1 IS NULL OR project=?1)"),
            [&q.project], |r| r.get(0)
        ).map_err(error)?;
        let mut filter = String::from(
            "FROM memory_entries WHERE (observed>=?1 OR kind='note')
            AND (?2 IS NULL OR project=?2) AND (?3 IS NULL OR kind=?3)
            AND (?4 IS NULL OR source=?4) AND (?5 IS NULL OR observed>=?5)
            AND (?6 IS NULL OR observed<?6)
            AND (?7='' OR instr(lower(title||char(10)||detail),lower(?7))>0)",
        );
        if let Some(done) = q.todo_done {
            filter.push_str(&format!(" AND {TODO} AND done={}", u8::from(done)));
        }
        let term = q.search.as_deref().unwrap_or("").trim();
        let args = params![cutoff, q.project, q.kind, q.source, q.from, q.until, term];
        let total = self
            .db
            .query_row(&format!("SELECT count(*) {filter}"), args, |r| r.get(0))
            .map_err(error)?;
        let sql = format!(
            "SELECT {COLUMNS}
            {filter} ORDER BY observed DESC,rowid DESC LIMIT ?8 OFFSET ?9"
        );
        let mut stmt = self.db.prepare(&sql).map_err(error)?;
        let limit = q.limit.unwrap_or(40).clamp(1, 100);
        let items = stmt
            .query_map(
                params![
                    cutoff,
                    q.project,
                    q.kind,
                    q.source,
                    q.from,
                    q.until,
                    term,
                    limit,
                    q.offset.unwrap_or(0)
                ],
                read_row,
            )
            .map_err(error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        let mut stmt = self
            .db
            .prepare(
                "SELECT p.id,s.checked,s.issue,coalesce(s.watching,0) FROM projects p
             LEFT JOIN memory_state s ON p.id=s.project WHERE ?1 IS NULL OR p.id=?1",
            )
            .map_err(error)?;
        let states = stmt
            .query_map([q.project], |r| {
                Ok(Checkpoint {
                    project: r.get(0)?,
                    checked: r.get(1)?,
                    issue: r.get(2)?,
                    watching: r.get(3)?,
                })
            })
            .map_err(error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        Ok(View {
            pending,
            items,
            total,
            states,
        })
    }
    pub(super) fn edit_with_reports(
        &self,
        edit: Edit,
        sync: Option<super::reports::SyncChoice>,
    ) -> Answer<()> {
        let key = match &edit {
            Edit::Note { .. } => return self.edit_memory(edit),
            Edit::Toggle { id, .. } | Edit::Delete { id, .. } | Edit::Update { id, .. } => {
                id.clone()
            }
        };
        let tx = self.db.unchecked_transaction().map_err(error)?;
        self.edit_memory(edit)?;
        super::reports::synchronize(&tx, &key, sync)?;
        tx.commit().map_err(error)
    }
    fn edit_memory(&self, edit: Edit) -> Answer<()> {
        let at = now();
        let n = match edit {
            Edit::Note {
                ticket,
                project,
                title,
                detail,
            } => {
                self.get(&project)?;
                validate(&title, detail.trim(), true)?;
                let tx=self.db.unchecked_transaction().map_err(error)?;
                Entry {
                    kind: "note",
                    source: "manual",
                    title: &title,
                    detail: detail.trim(),
                    observed: at,
                    occurred: Some(at),
                    since: None,
                }
                .insert(&tx, &project)?;
                tx.execute("DELETE FROM local_drafts WHERE project=? AND ticket=? AND title=? AND trim(detail)=trim(?)",params![project,ticket,title,detail]).map_err(error)?;
                return tx.commit().map_err(error);
            }
            Edit::Update {
                id,
                revision,
                title,
                detail,
            } => {
                let note: bool = self
                    .db
                    .query_row(
                        "SELECT kind='note' FROM memory_entries WHERE id=?1",
                        [&id],
                        |r| r.get(0),
                    )
                    .map_err(|_| "找不到这条记录")?;
                validate(title.trim(), detail.trim(), note)?;
                self.db.execute(
                    "UPDATE memory_entries SET title=?3,detail=?4,edited=?5,revision=revision+1,
                    done=CASE WHEN ?3='待办' THEN done ELSE 0 END WHERE id=?1 AND revision=?2",
                    params![id, revision, title.trim(), detail.trim(), at],
                )
            }
            Edit::Toggle { id, revision } => self.db.execute(
                "UPDATE memory_entries SET done=1-done,revision=revision+1,edited=?3
                WHERE id=?1 AND revision=?2 AND kind='note' AND title='待办'",
                params![id, revision, at],
            ),
            Edit::Delete { id, revision } => self.db.execute(
                "DELETE FROM memory_entries WHERE id=?1 AND revision=?2",
                params![id, revision],
            ),
        }
        .map_err(error)?;
        if n != 1 {
            return Err("记录已变更或已移除，请刷新后再试".into());
        }
        Ok(())
    }
}
pub(super) fn changed(app: &AppHandle) {
    let _ = app.emit_to("main", "memory-changed", ());
}
#[tauri::command]
pub async fn memory_card(
    window: WebviewWindow,
    app: AppHandle,
    project: Option<String>,
    tasks: bool,
) -> Answer<Card> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Workspace>()
            .store()?
            .card(project.as_deref(), tasks)
    })
    .await
    .map_err(error)?
}
#[tauri::command]
pub async fn memory_week(
    window: WebviewWindow,
    app: AppHandle,
    project: Option<String>,
    edges: Vec<u64>,
) -> Answer<Vec<u64>> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Workspace>()
            .store()?
            .week(project.as_deref(), &edges)
    })
    .await
    .map_err(error)?
}
#[tauri::command]
pub async fn memory_view(window: WebviewWindow, app: AppHandle, query: Query) -> Answer<View> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Workspace>().store()?.timeline(query))
        .await
        .map_err(error)?
}
#[tauri::command]
pub async fn memory_edit(
    window: WebviewWindow,
    app: AppHandle,
    edit: Edit,
    sync: Option<super::reports::SyncChoice>,
) -> Answer<()> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Workspace>()
            .store()?
            .edit_with_reports(edit, sync)?;
        changed(&app);
        Ok(())
    })
    .await
    .map_err(error)?
}
