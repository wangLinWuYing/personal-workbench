use super::paths::leaf;
use crate::Answer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Root,
    Project,
    App,
    Folder,
    File,
    Web,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub kind: Kind,
    pub path: String,
    pub app: Option<String>,
}

impl Target {
    pub fn root() -> Self {
        Self {
            kind: Kind::Root,
            path: String::new(),
            app: None,
        }
    }

    pub fn resolved(&self, root: &str) -> Self {
        if self.kind == Kind::Root {
            Self {
                kind: Kind::Folder,
                path: root.to_owned(),
                app: self.app.clone(),
            }
        } else {
            self.clone()
        }
    }

    pub fn remembers_method(&self) -> bool {
        matches!(self.kind, Kind::Root | Kind::Project) && self.app.is_some()
    }

    pub fn label(&self) -> String {
        if let Some(app) = &self.app {
            return leaf(app);
        }
        match self.kind {
            Kind::Root => "访达".into(),
            Kind::Web => url::Url::parse(&self.path)
                .ok()
                .filter(|u| u.has_host())
                .map(|u| u[url::Position::BeforeHost..url::Position::AfterPort].to_string())
                .unwrap_or_else(|| "网页".into()),
            _ => leaf(&self.path),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub name: String,
    pub target: Target,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub targets: Vec<Target>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Follow,
    Fixed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub name: String,
    pub root: String,
    pub resources: Vec<Resource>,
    pub plans: Vec<Plan>,
    pub mode: Mode,
    pub pinned: Option<String>,
    pub next: Option<Target>,
}

impl Config {
    pub fn targets(&self) -> impl Iterator<Item = &Target> {
        self.resources
            .iter()
            .map(|r| &r.target)
            .chain(self.plans.iter().flat_map(|p| &p.targets))
            .chain(self.next.iter())
    }

    pub fn plan(&self, id: &str) -> Answer<&Plan> {
        self.plans
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| "方案不存在，请刷新".into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Last {
    pub target: Target,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Queued,
    Opening,
    Opened,
    Reused,
    Unknown,
    Failed,
    Cancelled,
}

impl Status {
    pub fn success(self) -> bool {
        matches!(self, Self::Opened | Self::Reused)
    }
    pub fn pending(self) -> bool {
        matches!(self, Self::Queued | Self::Opening)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub target: Target,
    pub status: Status,
    pub message: String,
    pub can_confirm: bool,
}

impl Item {
    pub fn queued(target: Target) -> Self {
        Self {
            target,
            status: Status::Queued,
            message: String::new(),
            can_confirm: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub title: String,
    pub source: String,
    pub started: u64,
    pub items: Vec<Item>,
    pub remember: Option<Target>,
    #[serde(default)]
    pub consume_next: bool,
    pub cancel_requested: bool,
}

impl Run {
    pub fn busy(&self) -> bool {
        self.items.iter().any(|item| item.status.pending())
    }

    pub fn repair_interrupted(&mut self) -> bool {
        let mut repaired = false;
        for item in &mut self.items {
            if item.status.pending() {
                if item.status == Status::Opening {
                    item.status = Status::Unknown;
                    item.message = "上次中断，请先确认目标是否已打开".into();
                } else {
                    item.status = Status::Cancelled;
                    item.message = "上次退出时尚未启动".into();
                }
                repaired = true;
            }
        }
        repaired
    }
}

// Only a receipt for dispatch, never evidence that a particular document is open.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub instance: String,
    pub at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub revision: u64,
    pub config: Config,
    pub last: Option<Last>,
    pub run: Option<Run>,
    pub receipts: BTreeMap<String, Receipt>,
}

impl Record {
    pub fn busy(&self) -> bool {
        self.run.as_ref().is_some_and(Run::busy)
    }
    pub fn follow(&self) -> Target {
        self.config
            .next
            .clone()
            .or_else(|| self.last.as_ref().map(|l| l.target.clone()))
            .unwrap_or_else(Target::root)
    }
    pub fn resume(&self) -> Answer<(String, Vec<Target>)> {
        if self.config.mode == Mode::Fixed {
            let plan = self
                .config
                .plan(self.config.pinned.as_deref().unwrap_or_default())?;
            return Ok((plan.name.clone(), plan.targets.clone()));
        }
        let target = self.follow();
        let title = if self.config.next.is_some() {
            "下次指定"
        } else if self.last.is_some() {
            "上次使用"
        } else {
            "主文件夹"
        };
        Ok((title.to_string(), vec![target]))
    }
    pub fn remember_success(&mut self) {
        let Some(run) = &self.run else { return };
        if !run.items.iter().all(|i| i.status.success()) {
            return;
        }
        if let Some(method) = &run.remember {
            if run.consume_next && self.config.next.as_ref() == Some(method) {
                self.config.next = None;
            }
            self.last = Some(Last {
                target: method.clone(),
                at: now(),
            });
            self.revision += 1;
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Continue {},
    Plan { id: String },
    Resource { index: usize },
    Application { index: usize },
    Reveal {},
    Temporary { target: Target },
    Retry { run: String, index: usize },
    Manual { run: String, index: usize },
    Confirm { run: String, index: usize },
    Cancel { run: String },
}

impl Action {
    pub fn allowed(&self, label: &str) -> bool {
        match label {
            "main" => true,
            "quick" => matches!(
                self,
                Self::Continue {} | Self::Plan { .. } | Self::Application { .. }
            ),
            "project" => matches!(self, Self::Continue {}),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub title: String,
    pub labels: Vec<String>,
    pub plans: Vec<PlanSummary>,
    pub busy: bool,
    pub done: usize,
    pub total: usize,
    pub failed: usize,
    pub unknown: usize,
    pub at: Option<u64>,
    pub run_title: Option<String>,
    pub applications: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Details>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanSummary {
    pub id: String,
    pub name: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Details {
    pub config: Config,
    pub last: Option<Last>,
    pub run: Option<Run>,
}

impl Record {
    pub fn applications(&self) -> Vec<&str> {
        let mut seen = std::collections::HashSet::new();
        self.config
            .targets()
            .chain(self.last.iter().map(|l| &l.target))
            .filter_map(|t| {
                if t.kind == Kind::App {
                    Some(t.path.as_str())
                } else {
                    t.app.as_deref()
                }
            })
            .filter(|p| seen.insert(*p))
            .collect()
    }
    pub fn summary(&self, full: bool) -> Answer<Summary> {
        let (title, targets) = self.resume()?;
        let items = self.run.as_ref().map_or(&[][..], |r| r.items.as_slice());
        Ok(Summary {
            id: self.id.clone(),
            revision: self.revision,
            name: self.config.name.clone(),
            title,
            applications: self.applications().into_iter().map(leaf).collect(),
            labels: targets.iter().map(Target::label).collect(),
            plans: self
                .config
                .plans
                .iter()
                .map(|p| PlanSummary {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    labels: p.targets.iter().map(Target::label).collect(),
                })
                .collect(),
            busy: self.busy(),
            done: items.iter().filter(|i| i.status.success()).count(),
            total: items.len(),
            failed: items
                .iter()
                .filter(|i| matches!(i.status, Status::Failed | Status::Cancelled))
                .count(),
            unknown: items.iter().filter(|i| i.status == Status::Unknown).count(),
            at: self.run.as_ref().map(|r| r.started),
            run_title: self.run.as_ref().map(|r| r.title.clone()),
            details: full.then(|| Details {
                config: self.config.clone(),
                last: self.last.clone(),
                run: self.run.clone(),
            }),
        })
    }
}
