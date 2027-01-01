use super::{store::Store, Workspace};
use crate::{error, permit, Answer};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub(super) projects: usize,
    pub(super) notes: usize,
    pub(super) pending: usize,
    pub(super) scheduled: usize,
    pub(super) reports: usize,
    pub(super) drafts: usize,
    pub(super) focus: bool,
}

impl Counts {
    pub(super) fn read(store: &Store) -> Answer<Self> {
        store.db.query_row("SELECT
         (SELECT count(*) FROM memory_entries WHERE kind='note'),
         (SELECT count(*) FROM memory_entries WHERE kind='note' AND title='待办' AND done=0 AND project IS NOT NULL),
         (SELECT count(*) FROM reports),
         (SELECT count(*) FROM local_drafts),
         EXISTS(SELECT 1 FROM focus_session),
         (SELECT count(*) FROM day_plan d JOIN memory_entries e ON e.id=d.note
          WHERE e.project IS NOT NULL AND e.done=0 AND d.position IS NOT NULL)",[],|r| Ok(Self{
             projects:store.projects.len(),notes:r.get(0)?,pending:r.get(1)?,reports:r.get(2)?,drafts:r.get(3)?,focus:r.get(4)?,scheduled:r.get(5)?
         })).map_err(error)
    }
    pub(super) fn recheck(&self, store: &Store) -> Answer<()> {
        if self != &Self::read(store)? {
            return Err("项目库数量有变化，请重新查看恢复对比".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct Comparison {
    pub(super) current: Counts,
    pub(super) saved: Counts,
    pub(super) removed: usize,
    pub(super) added: usize,
    pub(super) examples: Vec<String>,
}

impl Comparison {
    pub(super) fn compare(current: &Store, saved: &Store) -> Answer<Self> {
        let ids: HashSet<_> = saved.projects.iter().map(|p| &p.id).collect();
        let missing = current.projects.iter().filter(|p| !ids.contains(&p.id));
        let removed = missing.clone().count();
        let examples = missing.take(3).map(|p| p.config.name.clone()).collect();
        Ok(Self {
            removed,
            added: ids.len() - (current.projects.len() - removed),
            examples,
            current: Counts::read(current)?,
            saved: Counts::read(saved)?,
        })
    }
}

#[tauri::command]
pub async fn compare_backup(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
) -> Answer<Comparison> {
    permit(window.label(), "backups")?;
    tauri::async_runtime::spawn_blocking(move || {
        let ws = app.state::<Workspace>();
        let vault = ws.backups.as_ref().ok_or("临时会话不支持备份")?;
        // Hash, check, migrate and validate the backup without locking live work.
        let saved = vault.candidate(&id)?;
        let live = ws.store()?;
        Comparison::compare(&live, &saved)
    })
    .await
    .map_err(error)?
}
