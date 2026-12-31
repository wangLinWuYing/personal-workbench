mod bridge;
mod engine;
mod history;
mod portfolio;
#[cfg(test)]
mod tests;

use super::{
    model::{id, now},
    store::Store,
    Workspace,
};
use crate::{error, permit, Answer};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, sync::Mutex};
use tauri::{AppHandle, Manager, WebviewWindow};

pub(super) fn init(db: &Connection) -> Answer<()> {
    db.execute_batch("
 CREATE TABLE IF NOT EXISTS report_grants(project TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE, stamp TEXT NOT NULL, grant TEXT NOT NULL);
 CREATE TRIGGER IF NOT EXISTS report_root AFTER UPDATE OF root ON projects WHEN OLD.root<>NEW.root
 BEGIN DELETE FROM report_grants WHERE project=OLD.id; END;
 CREATE TABLE IF NOT EXISTS reports(id TEXT PRIMARY KEY, document TEXT NOT NULL);
 ").map_err(error)
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum Service {
    Local,
    Deepseek,
    Codex,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Grant {
    project: String,
    service: Service,
    model: String,
    fields: Vec<String>,
    local_only: bool,
}
const BASIC: [&str; 4] = ["action", "file", "git", "note"];
const SENSITIVE: [&str; 4] = ["document", "code", "chat", "image"];
impl Grant {
    fn validate(&self) -> Answer<()> {
        if self.local_only && !matches!(self.service, Service::Local) {
            return Err("此项目仅允许本机处理".into());
        }
        let ok = match self.service {
            Service::Local => self.model.is_empty(),
            Service::Deepseek => {
                matches!(self.model.as_str(), "deepseek-flash" | "deepseek-v4-pro")
            }
            Service::Codex => false,
        };
        if !ok {
            return Err("模型不可用或未通过隔离验证".into());
        }
        if self.fields.is_empty()
            || self.fields.len() > 8
            || self.fields.iter().any(|f| {
                !(BASIC.contains(&f.as_str()) || SENSITIVE.contains(&f.as_str()))
                    || (f == "image" && self.model != "deepseek-flash")
            })
        {
            return Err("请选择有效的资料范围，图片仅支持 DeepSeek Flash".into());
        }
        Ok(())
    }
}
fn grant(db: &Connection, project: &str) -> Answer<Option<(Grant, String)>> {
    db.query_row(
        "SELECT grant,stamp FROM report_grants WHERE project=?1",
        [project],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .optional()
    .map_err(error)?
    .map(|(text, stamp)| Ok((serde_json::from_str(&text).map_err(error)?, stamp)))
    .transpose()
}
fn save_grant(store: &Store, g: &Grant) -> Answer<()> {
    store.get(&g.project)?;
    g.validate()?;
    store
        .db
        .execute(
            "INSERT OR REPLACE INTO report_grants(project,stamp,grant) VALUES(?1,?2,?3)",
            params![g.project, id(), serde_json::to_string(g).map_err(error)?],
        )
        .map_err(error)?;
    Ok(())
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Period {
    kind: String,
    from: u64,
    until: u64,
}
impl Period {
    fn validate(&self) -> Answer<()> {
        if !matches!(
            self.kind.as_str(),
            "项目摘要" | "日报" | "周报" | "月报" | "交接文档"
        ) || self.from >= self.until
            || self.until - self.from > 366 * 86400
            || self.until > 4102444800
        {
            return Err("请选择一年以内的有效报告日期".into());
        }
        Ok(())
    }
}

#[derive(Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
struct Extra {
    kind: String,
    body: String,
}
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    project: String,
    extras: Vec<Extra>,
    #[serde(default)]
    only: Option<Vec<String>>,
}
#[derive(Serialize, Clone, Deserialize, Debug)]
struct Source {
    id: String,
    revision: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    status: String,
}
#[derive(Serialize, Debug)]
struct Fact {
    kind: String,
    title: String,
    detail: String,
    observed: u64,
    occurred: Option<u64>,
    done: bool,
}
#[derive(Serialize, Debug)]
struct Input {
    project: String,
    service: Service,
    model: String,
    facts: Vec<Fact>,
    total: usize,
    #[serde(skip)]
    refs: Vec<Source>,
    #[serde(skip)]
    image: Option<String>,
    ticket: String,
}
fn fingerprint(value: &impl Serialize) -> Answer<String> {
    Ok(Sha256::digest(serde_json::to_vec(value).map_err(error)?)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn prepare(store: &Store, period: &Period, sel: &Selection) -> Answer<Input> {
    period.validate()?;
    store.get(&sel.project)?;
    let (g, stamp) = grant(&store.db, &sel.project)?.ok_or("尚未授权或已撤销，请先设置项目授权")?;
    if g.project != sel.project {
        return Err("授权项目不匹配".into());
    }
    g.validate()?;
    if sel
        .only
        .as_ref()
        .is_some_and(|ids| ids.is_empty() || ids.len() > 120 || !sel.extras.is_empty())
    {
        return Err("请选择 1 至 120 条本项目记录".into());
    }
    let ids = sel
        .only
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(error)?;
    let fields = serde_json::to_string(&g.fields).map_err(error)?;
    let mut stmt=store.db.prepare("SELECT id,revision,kind,title,detail,observed,occurred,done,count(*) OVER()
 FROM memory_entries WHERE project=?1 AND observed>=?2 AND observed<?3 AND (kind='note' OR observed>=?4)
 AND kind IN (SELECT value FROM json_each(?5)) AND (?6 IS NULL OR id IN (SELECT value FROM json_each(?6)))
 ORDER BY kind='note' DESC,kind='git' DESC,observed DESC,rowid DESC LIMIT 120").map_err(error)?;
    let rows = stmt
        .query_map(
            params![
                sel.project,
                period.from,
                period.until,
                now().saturating_sub(90 * 86400),
                fields,
                ids
            ],
            |r| {
                Ok((
                    Source {
                        id: r.get(0)?,
                        revision: r.get(1)?,
                        status: String::new(),
                    },
                    Fact {
                        kind: r.get(2)?,
                        title: r.get(3)?,
                        detail: r.get(4)?,
                        observed: r.get(5)?,
                        occurred: r.get(6)?,
                        done: r.get(7)?,
                    },
                    r.get::<_, usize>(8)?,
                ))
            },
        )
        .map_err(error)?;
    let mut facts = vec![];
    let mut refs = vec![];
    let mut image = None;
    let mut total = 0;
    let mut budget = 12000;
    let mut seen = HashSet::new();
    for extra in &sel.extras {
        if !SENSITIVE.contains(&extra.kind.as_str())
            || !g.fields.contains(&extra.kind)
            || !seen.insert(&extra.kind)
            || extra.body.trim().is_empty()
        {
            return Err("临时资料未获授权或重复".into());
        }
        let mut detail = extra.body.clone();
        if extra.kind == "image" {
            if detail.len() > 2_800_000
                || !(detail.starts_with("iVBORw0KGgo") || detail.starts_with("/9j/"))
                || !detail
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))
            {
                return Err("请选择 2 MB 以内的 PNG 或 JPEG".into());
            }
            image = Some(detail);
            detail = "本次选中的图片".into();
        }
        if detail.chars().count() > 3000 {
            return Err("每项临时文字最多 3000 字".into());
        }
        budget -= detail.chars().count();
        facts.push(Fact {
            kind: extra.kind.clone(),
            title: "本次补充".into(),
            detail,
            observed: 0,
            occurred: None,
            done: false,
        });
    }
    for row in rows {
        let (reference, mut fact, n) = row.map_err(error)?;
        total = n;
        if budget < 40 {
            break;
        }
        let cap = budget.min(800);
        if fact.detail.chars().count() > cap {
            fact.detail = fact.detail.chars().take(cap - 1).chain(['…']).collect();
        }
        budget -= fact.detail.chars().count();
        refs.push(reference);
        facts.push(fact);
    }
    if sel.only.as_ref().is_some_and(|ids| ids.len() != refs.len()) {
        return Err("请检查所选记录的时段和项目授权，或减少勾选数量".into());
    }
    if facts.is_empty() {
        return Err("该时段没有获准资料".into());
    }
    facts.rotate_left(sel.extras.len());
    let ticket = fingerprint(&(&stamp, period, &facts, &refs, &image))?;
    Ok(Input {
        project: sel.project.clone(),
        service: g.service,
        model: g.model,
        facts,
        total,
        refs,
        image,
        ticket,
    })
}

#[derive(Clone, Serialize, Deserialize, Debug)]
struct Part {
    project: String,
    name: String,
    service: Option<Service>,
    model: String,
    body: String,
    issue: String,
    refs: Vec<Source>,
    #[serde(default)]
    supplemental: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
struct Report {
    id: String,
    created: u64,
    period: Period,
    parts: Vec<Part>,
}
impl Report {
    fn new(store: &Store, period: Period, projects: Vec<String>) -> Answer<Self> {
        period.validate()?;
        if projects.is_empty()
            || projects.len() > 64
            || projects.iter().collect::<HashSet<_>>().len() != projects.len()
        {
            return Err("请选择 1 至 64 个不同项目".into());
        }
        let mut parts = vec![];
        for project in projects {
            let name = store.get(&project)?.config.name.clone();
            parts.push(Part {
                project,
                name,
                service: None,
                model: String::new(),
                body: String::new(),
                issue: "尚未生成".into(),
                refs: vec![],
                supplemental: false,
            })
        }
        Ok(Self {
            id: id(),
            created: now(),
            period,
            parts,
        })
    }
    fn pending(&self, key: &str) -> Answer<usize> {
        self.parts
            .iter()
            .position(|p| p.project == key && p.body.is_empty())
            .ok_or("此项目无需补充".into())
    }
    fn save(&self, db: &Connection) -> Answer<()> {
        db.execute(
            "INSERT OR REPLACE INTO reports(id,document) VALUES(?1,?2)",
            params![self.id, serde_json::to_string(self).map_err(error)?],
        )
        .map_err(error)?;
        Ok(())
    }
    fn load(db: &Connection, id: &str) -> Answer<Self> {
        let text: String = db
            .query_row("SELECT document FROM reports WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .map_err(|_| "报告已移除")?;
        serde_json::from_str(&text).map_err(error)
    }
}
pub(super) use history::synchronize;
pub use history::SyncChoice;

#[derive(Default)]
pub struct Jobs(Mutex<std::collections::HashMap<String, tokio::sync::watch::Sender<bool>>>);
impl Jobs {
    fn cancel(&self, key: &str) -> Answer<()> {
        if let Some(sender) = self.0.lock().map_err(error)?.get(key) {
            let _ = sender.send(true);
        }
        Ok(())
    }
}

fn checked(store: &Store, r: &Report, s: &Selection, ticket: &str) -> Answer<Input> {
    r.pending(&s.project)?;
    let input = prepare(store, &r.period, s)?;
    if input.ticket != ticket {
        return Err("授权或资料已变化，请重新预览".into());
    }
    Ok(input)
}
async fn controlled<T>(
    cancel: &mut tokio::sync::watch::Receiver<bool>,
    task: impl std::future::Future<Output = Answer<T>>,
    limit: std::time::Duration,
) -> Answer<T> {
    tokio::select! {
        biased;
        _=cancel.changed()=>Err("本次生成已取消".into()),
        result=tokio::time::timeout(limit,task)=>result.unwrap_or_else(|_|Err("生成超时，请稍后补充".into()))
    }
}

async fn generate(
    ws: &Workspace,
    jobs: &Jobs,
    report: String,
    selection: Selection,
    ticket: String,
) -> Answer<()> {
    let project = &selection.project;
    let (tx, mut cancel) = tokio::sync::watch::channel(false);
    {
        let mut running = jobs.0.lock().map_err(error)?;
        if running.contains_key(project) {
            return Err("该项目正在生成报告".into());
        }
        running.insert(project.clone(), tx);
    }
    let attempt = async {
        let (r, input) = {
            let store = ws.store()?;
            let r = Report::load(&store.db, &report)?;
            let input = checked(&store, &r, &selection, &ticket)?;
            (r, input)
        };
        let ready = engine::preflight(input.service).await?;
        {
            let store = ws.store()?;
            checked(
                &store,
                &Report::load(&store.db, &report)?,
                &selection,
                &ticket,
            )?;
        }
        engine::run(ready, &input, &r.period).await
    };
    let answer = controlled(&mut cancel, attempt, std::time::Duration::from_secs(100)).await;
    let result = (|| {
        let store = ws.store()?;
        let mut r = Report::load(&store.db, &report)?;
        let index = r.pending(project)?;
        let result = answer.and_then(|body| {
            if *cancel.borrow() {
                return Err("本次生成已取消".into());
            }
            let input = checked(&store, &r, &selection, &ticket)?;
            Ok((body, input))
        });
        let p = &mut r.parts[index];
        match result {
            Ok((body, input)) => {
                p.issue.clear();
                p.body = body;
                p.service = Some(input.service);
                p.model = input.model;
                p.refs = input.refs;
                p.supplemental = !selection.extras.is_empty();
            }
            Err(reason) => p.issue = reason,
        }
        store
            .db
            .execute(
                "UPDATE reports SET document=?1 WHERE id=?2",
                params![serde_json::to_string(&r).map_err(error)?, report],
            )
            .map_err(error)?;
        Ok(())
    })();
    jobs.0.lock().map_err(error)?.remove(project);
    result
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    Catalog {},
    Grant {
        grant: Grant,
    },
    Revoke {
        project: String,
    },
    Preview {
        period: Period,
        selection: Selection,
    },
    Create {
        period: Period,
        projects: Vec<String>,
    },
    Read {
        id: String,
    },
    Delete {
        id: String,
    },
    Evidence {
        id: String,
        project: String,
    },
    Impact {
        id: String,
    },
    Generate {
        id: String,
        selection: Selection,
        ticket: String,
    },
    Cancel {
        project: String,
    },
    PortfolioHtml {
        range: String,
        pages: Vec<portfolio::Page>,
    },
    Portfolio {
        body: String,
    },
    Export {
        id: String,
    },
    Key {
        remove: bool,
    },
}
use serde_json::{json, Value};

#[tauri::command]
pub async fn reports(window: WebviewWindow, app: AppHandle, command: Command) -> Answer<Value> {
    permit(window.label(), "reports")?;
    let ws = app.state::<Workspace>();
    let jobs = app.state::<Jobs>();
    match command {
        Command::Generate {
            id,
            selection,
            ticket,
        } => {
            generate(&ws, &jobs, id, selection, ticket).await?;
            return Ok(Value::Null);
        }
        Command::Cancel { project } => {
            jobs.cancel(&project)?;
            return Ok(Value::Null);
        }
        Command::PortfolioHtml { .. }
        | Command::Portfolio { .. }
        | Command::Key { .. }
        | Command::Export { .. } => {
            let html = matches!(command, Command::PortfolioHtml { .. });
            let (body, remove) = match command {
                Command::PortfolioHtml { range, pages } => {
                    let doc = portfolio::render(&range, &pages)?;
                    // WebView2 retains its download flow until a native picker is available.
                    #[cfg(not(target_os = "macos"))]
                    return Ok(Value::String(doc));
                    #[cfg(target_os = "macos")]
                    (Some(doc), false)
                }
                Command::Portfolio { body } => {
                    if body.len() > 1024 * 1024
                        || !body.starts_with("# 七日作品集")
                        || body.contains('\0')
                    {
                        return Err("请检查作品集内容，最多 1 MB".into());
                    }
                    (Some(body), false)
                }
                Command::Export { id } => {
                    let store = ws.store()?;
                    (
                        Some(Report::load(&store.db, &id)?.markdown(&store.db)?),
                        false,
                    )
                }
                Command::Key { remove } => (None, remove),
                _ => unreachable!(),
            };
            let key_edit = body.is_none();
            let (tx, rx) = tokio::sync::oneshot::channel();
            app.run_on_main_thread(move || {
                let _ = tx.send(bridge::dialog(body, remove, html));
            })
            .map_err(error)?;
            let done = rx.await.map_err(error)??;
            if key_edit && done {
                let store = ws.store()?;
                for p in &store.projects {
                    if grant(&store.db, &p.id)?.is_some_and(|(g, _)| g.service == Service::Deepseek)
                    {
                        jobs.cancel(&p.id)?;
                    }
                }
                store.db.execute("DELETE FROM report_grants WHERE json_extract(grant,'$.service')='deepseek'",[]).map_err(error)?;
            }
            return Ok(json!(done));
        }
        _ => (),
    }
    let store = ws.store()?;
    let db = &store.db;
    match command {
        Command::Catalog {} => history::catalog(&store),
        Command::Preview { period, selection } => Ok(json!(prepare(&store, &period, &selection)?)),
        Command::Grant { grant: g } => {
            save_grant(&store, &g)?;
            jobs.cancel(&g.project)?;
            Ok(Value::Null)
        }
        Command::Revoke { project } => {
            db.execute("DELETE FROM report_grants WHERE project=?1", [&project])
                .map_err(error)?;
            jobs.cancel(&project)?;
            Ok(Value::Null)
        }
        Command::Create { period, projects } => {
            let r = Report::new(&store, period, projects)?;
            r.save(db)?;
            Ok(json!(r.id))
        }
        Command::Read { id } => {
            let mut r = Report::load(db, &id)?;
            r.mark(db)?;
            Ok(json!(r))
        }
        Command::Delete { id } => {
            db.execute("DELETE FROM reports WHERE id=?1", [id])
                .map_err(error)?;
            Ok(Value::Null)
        }
        Command::Evidence { id, project } => history::evidence(db, &id, &project),
        Command::Impact { id } => Ok(json!(history::affected(db, &id)?)),
        _ => unreachable!(),
    }
}
pub(super) fn validate_history(db: &Connection) -> Answer<()> {
    let mut stmt = db
        .prepare("SELECT id,document FROM reports")
        .map_err(error)?;
    let mut rows = stmt.query([]).map_err(error)?;
    while let Some(row) = rows.next().map_err(error)? {
        let report: Report = serde_json::from_str(&row.get::<_, String>(1).map_err(error)?)
            .map_err(|_| "报告格式无法读取")?;
        if report.id != row.get::<_, String>(0).map_err(error)? {
            return Err("报告索引与内容不匹配".into());
        }
    }
    Ok(())
}
