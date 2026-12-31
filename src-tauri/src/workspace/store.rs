use super::{
    model::*,
    paths::{self, Choices},
};
use crate::{error, Answer};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Serialize)]
pub struct Overview {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) focus: Option<super::memory::focus::Session>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) previous: Option<String>,
    pub active: Option<String>,
    pub projects: Vec<Summary>,
}

pub struct Store {
    pub(super) db: Connection,
    pub(super) projects: Vec<Record>,
    active: Option<String>,
    pub choices: Choices,
    recent: HashMap<String, Instant>,
}

#[derive(Debug)]
pub struct Job {
    pub project: String,
    pub run: String,
    pub force: bool,
}

pub struct Task {
    pub index: usize,
    pub target: Target,
    pub previous: Option<String>,
}

#[derive(Debug)]
pub enum Start {
    Work(Job),
    Joined,
    Updated(&'static str),
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub status: Status,
    pub message: String,
    pub instance: Option<String>,
    pub can_confirm: bool,
}

impl Outcome {
    pub fn failed(message: String) -> Self {
        Self {
            status: Status::Failed,
            message,
            instance: None,
            can_confirm: false,
        }
    }
}

enum Write {
    Settings,
    Start,
    Progress,
}

// Store the pair atomically, including when a launch or save selects a project.
// Progress on an older launch must never select that project again.
const SELECT_PROJECT: &str = "UPDATE current_project SET previous=project, project=?1
    WHERE singleton=1 AND project IS NOT ?1";

impl Store {
    pub fn new(db: Connection) -> Answer<Self> {
        super::backups::version(&db)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;")
            .map_err(error)?;
        let migration = db.unchecked_transaction().map_err(error)?;
        db.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS pending_restore(singleton INTEGER PRIMARY KEY CHECK(singleton=1), backup TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS center_apps(path TEXT PRIMARY KEY, favorite INTEGER NOT NULL, custom INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS center_grants(id TEXT PRIMARY KEY,name TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS projects(
                id TEXT PRIMARY KEY, root TEXT NOT NULL UNIQUE, document TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS current_project(
                singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
                project TEXT REFERENCES projects(id) ON DELETE SET NULL
            );
            INSERT OR IGNORE INTO current_project(singleton) VALUES (1);
        ",
        )
        .map_err(error)?;
        if !db
            .column_exists(None, "current_project", "previous")
            .map_err(error)?
        {
            db.execute_batch("ALTER TABLE current_project ADD COLUMN previous TEXT REFERENCES projects(id) ON DELETE SET NULL").map_err(error)?;
        }
        super::library::init(&db)?;
        super::memory::init(&db)?;
        super::reports::init(&db)?;
        super::layout::init(&db)?;
        super::placement::init(&db)?;
        let active: Option<String> = db
            .query_row(
                "SELECT project FROM current_project WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(error)?
            .flatten();
        let mut projects = Vec::new();
        let mut interrupted = Vec::new();
        {
            let mut query = db
                .prepare("SELECT id,root,document FROM projects ORDER BY rowid DESC")
                .map_err(error)?;
            let mut rows = query.query([]).map_err(error)?;
            while let Some(row) = rows.next().map_err(error)? {
                let mut record: Record =
                    serde_json::from_str(&row.get::<_, String>(2).map_err(error)?)
                        .map_err(|_| "项目数据无法读取，已保留原始数据库")?;
                if record.id != row.get::<_, String>(0).map_err(error)?
                    || record.config.root != row.get::<_, String>(1).map_err(error)?
                {
                    return Err("项目索引与记录不符".into());
                }
                if record.run.as_mut().is_some_and(Run::repair_interrupted) {
                    interrupted.push(projects.len());
                }
                projects.push(record);
            }
        }
        // Do not rewrite the table while walking a live SQLite cursor.
        for index in interrupted {
            let record = &projects[index];
            db.execute(
                "UPDATE projects SET document=?1 WHERE id=?2",
                params![serde_json::to_string(record).map_err(error)?, record.id],
            )
            .map_err(error)?;
        }
        db.pragma_update(None, "user_version", super::backups::VERSION)
            .map_err(error)?;
        migration.commit().map_err(error)?;
        Ok(Self {
            db,
            projects,
            active,
            choices: Choices::default(),
            recent: HashMap::new(),
        })
    }

    pub(super) fn previous(&self) -> Answer<Option<String>> {
        self.db
            .query_row(
                "SELECT previous FROM current_project WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .map_err(error)
    }

    pub fn overview(&self, full: bool) -> Answer<Overview> {
        Ok(Overview {
            focus: if full { self.focus()? } else { None },
            previous: if full { self.previous()? } else { None },
            active: self.active.clone(),
            projects: self
                .projects
                .iter()
                .map(|p| p.summary(full))
                .collect::<Answer<Vec<_>>>()?,
        })
    }

    pub fn get(&self, id: &str) -> Answer<&Record> {
        self.projects
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| "项目已移除，请刷新".into())
    }

    fn commit(&mut self, record: Record, write: Write) -> Answer<()> {
        let tx = self.db.transaction().map_err(error)?;
        let doc = serde_json::to_string(&record).map_err(error)?;
        tx.execute(
            "INSERT INTO projects(id,root,document) VALUES(?1,?2,?3)
            ON CONFLICT(id) DO UPDATE SET root=excluded.root,document=excluded.document",
            params![record.id, record.config.root, doc],
        )
        .map_err(error)?;
        let old = self.projects.iter().find(|p| p.id == record.id);
        match write {
            Write::Settings => super::memory::settings(&tx, old, &record)?,
            Write::Progress => super::memory::launch(&tx, old, &record)?,
            Write::Start => (),
        }
        let select = !matches!(write, Write::Progress);
        if select {
            tx.execute(SELECT_PROJECT, [&record.id]).map_err(error)?;
        }
        tx.commit().map_err(error)?;
        if select {
            self.active = Some(record.id.clone());
        }
        if let Some(p) = self.projects.iter_mut().find(|p| p.id == record.id) {
            *p = record;
        } else {
            self.projects.insert(0, record);
        }
        Ok(())
    }

    pub fn save(
        &mut self,
        key: Option<String>,
        revision: u64,
        mut config: Config,
        forget: bool,
    ) -> Answer<String> {
        let old = key.as_deref().map(|k| self.get(k)).transpose()?;
        if old.is_some_and(Record::busy) {
            return Err("项目正在启动，请完成后再保存".into());
        }
        if revision != old.map_or(0, |p| p.revision) {
            return Err("项目已更新，请关闭后重新编辑".into());
        }
        self.choices.with_saved(old).validate(&mut config)?;
        if self
            .projects
            .iter()
            .any(|p| Some(&p.id) != key.as_ref() && p.config.root == config.root)
        {
            return Err("这个主文件夹已添加，请在左侧切换项目".into());
        }
        let changed_root = old.is_some_and(|o| o.config.root != config.root);
        let keep = old.filter(|_| !changed_root);
        let last = keep.filter(|_| !forget).and_then(|p| p.last.clone());
        // Target indices in an older result must never dispatch a removed/edited target.
        let run = keep
            .filter(|o| {
                o.config.plans == config.plans
                    && o.config.resources == config.resources
                    && o.config.next == config.next
                    && !forget
            })
            .and_then(|p| p.run.clone());
        let mut receipts = keep.map(|o| o.receipts.clone()).unwrap_or_default();
        let valid = config
            .targets()
            .chain(last.iter().map(|l| &l.target))
            .chain(std::iter::once(&Target::root()))
            .map(|t| paths::fingerprint(&t.resolved(&config.root)))
            .collect::<std::collections::HashSet<_>>();
        receipts.retain(|k, _| valid.contains(k));
        let id = key.unwrap_or_else(id);
        let record = Record {
            id: id.clone(),
            config,
            revision: revision + 1,
            last,
            run,
            receipts,
        };
        self.commit(record, Write::Settings)?;
        self.recent.remove(&id);
        Ok(id)
    }

    pub fn current_only(&self) -> Answer<Overview> {
        let projects = if let Some(key) = &self.active {
            let mut summary = self.get(key)?.summary(false)?;
            summary.plans.clear();
            summary.applications.clear();
            vec![summary]
        } else {
            vec![]
        };
        Ok(Overview {
            focus: None,
            previous: None,
            active: self.active.clone(),
            projects,
        })
    }

    pub fn ensure_current(&self, label: &str, key: &str, require_current: bool) -> Answer<()> {
        if (label == "project" || require_current) && self.active.as_deref() != Some(key) {
            return Err("当前项目已切换，请重试".into());
        }
        Ok(())
    }

    pub fn select(&mut self, key: &str) -> Answer<()> {
        self.get(key)?;
        if self.active.as_deref() == Some(key) {
            return Ok(());
        }
        self.db.execute(SELECT_PROJECT, [key]).map_err(error)?;
        self.active = Some(key.to_string());
        Ok(())
    }

    pub fn remove(&mut self, key: &str, revision: u64) -> Answer<()> {
        let p = self.get(key)?;
        if p.busy() || revision != p.revision {
            return Err("项目正在启动或已经变更，请刷新后再试".into());
        }
        let next = if self.active.as_deref() == Some(key) {
            self.previous()?.or_else(|| {
                self.projects
                    .iter()
                    .find(|p| p.id != key)
                    .map(|p| p.id.clone())
            })
        } else {
            self.active.clone()
        };
        let tx = self.db.transaction().map_err(error)?;
        tx.execute("DELETE FROM projects WHERE id=?1", [key])
            .map_err(error)?;
        tx.execute(SELECT_PROJECT, [&next]).map_err(error)?;
        tx.commit().map_err(error)?;
        self.projects.retain(|p| p.id != key);
        self.active = next;
        self.recent.remove(key);
        Ok(())
    }

    fn action_targets(&self, p: &Record, a: &Action) -> Answer<(String, Vec<Target>, bool)> {
        match a {
            Action::Continue {} => p.resume().map(|(s, t)| (s, t, true)),
            Action::Plan { id } => {
                let plan = p.config.plan(id)?;
                Ok((plan.name.clone(), plan.targets.clone(), true))
            }
            Action::Application { index } => {
                let path = p
                    .applications()
                    .get(*index)
                    .ok_or("找不到项目应用")?
                    .to_string();
                Ok((
                    "启动应用".into(),
                    vec![Target {
                        kind: Kind::App,
                        path,
                        app: None,
                    }],
                    false,
                ))
            }
            Action::Resource { index } => {
                let resource = p.config.resources.get(*index).ok_or("找不到关联资源")?;
                Ok((resource.name.clone(), vec![resource.target.clone()], false))
            }
            Action::Reveal {} => Ok(("查看主目录".into(), vec![Target::root()], false)),
            Action::Temporary { target } => {
                let mut t = target.clone();
                self.choices.with_saved(Some(p)).target(&mut t)?;
                if !t.remembers_method() {
                    return Err("请选择打开工程或主目录的应用".into());
                }
                Ok(("临时打开".into(), vec![t], true))
            }
            _ => Err("无效操作".into()),
        }
    }

    pub fn begin(
        &mut self,
        key: &str,
        revision: u64,
        source: &str,
        action: Action,
    ) -> Answer<Start> {
        if !action.allowed(source) {
            return Err("当前窗口没有这项权限".into());
        }
        self.ensure_current(source, key, false)?;
        let mut p = self.get(key)?.clone();
        if let Action::Cancel { run } = &action {
            let r = p
                .run
                .as_mut()
                .filter(|r| r.id == *run && r.busy())
                .ok_or("任务已结束")?;
            r.cancel_requested = true;
            for item in &mut r.items {
                if item.status == Status::Queued {
                    item.status = Status::Cancelled;
                    item.message = "已取消，未打开".into();
                }
            }
            self.commit(p, Write::Progress)?;
            return Ok(Start::Updated("已取消尚未启动的目标"));
        }
        if revision != p.revision {
            return Err("项目已更新，请刷新后重试".into());
        }
        if p.busy() && !matches!(action, Action::Continue {} | Action::Plan { .. }) {
            return Err("已有任务正在启动，请稍候".into());
        }
        let mut force = false;
        let mut run = match &action {
            Action::Retry { run, index }
            | Action::Manual { run, index }
            | Action::Confirm { run, index } => {
                let mut r = p
                    .run
                    .take()
                    .filter(|r| r.id == *run)
                    .ok_or("结果已过期，请刷新")?;
                let item = r.items.get_mut(*index).ok_or("找不到该目标")?;
                match &action {
                    Action::Confirm { .. }
                        if item.status == Status::Unknown && item.can_confirm =>
                    {
                        item.status = Status::Opened;
                        item.message = "已由你确认打开".into();
                        item.can_confirm = false;
                        p.run = Some(r);
                        p.remember_success();
                        self.commit(p, Write::Progress)?;
                        return Ok(Start::Updated("已确认打开"));
                    }
                    Action::Manual { .. } if item.status == Status::Unknown => force = true,
                    Action::Retry { .. }
                        if matches!(item.status, Status::Failed | Status::Cancelled) => {}
                    _ => return Err("当前结果不支持这个操作".into()),
                }
                *item = Item::queued(item.target.clone());
                r
            }
            _ => {
                let (title, targets, remember) = self.action_targets(&p, &action)?;
                let same_targets = p
                    .run
                    .as_ref()
                    .is_some_and(|r| r.items.iter().map(|item| &item.target).eq(targets.iter()));
                if same_targets
                    && (p.busy()
                        || self
                            .recent
                            .get(key)
                            .is_some_and(|at| at.elapsed() < Duration::from_millis(1200)))
                {
                    return Ok(Start::Joined);
                }
                if p.busy() {
                    return Err("另一套方案正在启动，请稍后再试".into());
                }
                let method = if remember {
                    targets.iter().find(|t| t.remembers_method()).cloned()
                } else {
                    None
                };
                Run {
                    title,
                    remember: method,
                    consume_next: matches!(action, Action::Continue {})
                        && p.config.mode == Mode::Follow
                        && p.config.next.is_some(),
                    items: targets.into_iter().map(Item::queued).collect(),
                    source: String::new(),
                    started: 0,
                    id: String::new(),
                    cancel_requested: false,
                }
            }
        };
        run.id = id();
        run.source = source.into();
        run.started = now();
        run.cancel_requested = false;
        let job = Job {
            project: key.to_string(),
            run: run.id.clone(),
            force,
        };
        p.run = Some(run);
        self.commit(p, Write::Start)?;
        self.recent.insert(key.to_string(), Instant::now());
        Ok(Start::Work(job))
    }

    pub fn next(&mut self, job: &Job) -> Answer<Option<Task>> {
        let mut p = self.get(&job.project)?.clone();
        let Some(r) = p
            .run
            .as_mut()
            .filter(|r| r.id == job.run && !r.cancel_requested)
        else {
            return Ok(None);
        };
        if r.items.iter().any(|item| item.status == Status::Opening) {
            return Ok(None);
        }
        let Some((index, item)) = r
            .items
            .iter_mut()
            .enumerate()
            .find(|(_, i)| i.status == Status::Queued)
        else {
            return Ok(None);
        };
        item.status = Status::Opening;
        let target = item.target.resolved(&p.config.root);
        let key = paths::fingerprint(&target);
        let previous = self
            .projects
            .iter()
            .filter_map(|record| record.receipts.get(&key))
            .max_by_key(|receipt| receipt.at)
            .map(|receipt| receipt.instance.clone());
        self.commit(p, Write::Progress)?;
        Ok(Some(Task {
            index,
            target,
            previous,
        }))
    }

    pub fn finish(&mut self, job: &Job, task: &Task, outcome: Outcome) -> Answer<bool> {
        let mut p = self.get(&job.project)?.clone();
        let r = p
            .run
            .as_mut()
            .filter(|r| r.id == job.run)
            .ok_or("任务已变更")?;
        let item = r
            .items
            .get_mut(task.index)
            .filter(|i| i.status == Status::Opening)
            .ok_or("目标状态已变更")?;
        item.status = outcome.status;
        item.message = outcome.message;
        item.can_confirm = outcome.can_confirm;
        if let Some(instance) = outcome.instance {
            p.receipts.insert(
                paths::fingerprint(&task.target),
                Receipt {
                    instance,
                    at: now(),
                },
            );
        }
        let done = !r.busy();
        if done {
            p.remember_success();
        }
        self.commit(p, Write::Progress)?;
        Ok(done)
    }
}
