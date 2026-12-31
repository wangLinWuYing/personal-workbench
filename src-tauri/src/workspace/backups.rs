use super::{
    model::{id, now},
    store::Store,
    Workspace,
};
use crate::{error, permit, Answer};
use rusqlite::{
    backup::{Backup, StepResult},
    Connection, OpenFlags, OptionalExtension,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager, WebviewWindow};

pub(super) const VERSION: u32 = 7;
const DAY: u64 = 86400;
const LIFETIME: u64 = 7 * DAY;

pub(super) fn version(db: &Connection) -> Answer<u32> {
    let v: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(error)?;
    if v > VERSION {
        return Err("项目库来自更高版本，请使用新版工作台打开".into());
    }
    Ok(v)
}

fn check(db: &Connection) -> Answer<()> {
    version(db)?;
    let ok: String = db
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(error)?;
    if ok != "ok"
        || db
            .prepare("PRAGMA foreign_key_check")
            .map_err(error)?
            .exists([])
            .map_err(error)?
    {
        return Err("项目库完整性检查未通过".into());
    }
    db.prepare("SELECT id,root,document FROM projects")
        .map_err(error)?;
    Ok(())
}

// One SQLite backup step copies a consistent snapshot, including committed WAL
// changes. A failed or interrupted write rolls back the destination transaction.
fn copy(from: &Connection, to: &mut Connection) -> Answer<()> {
    let backup = Backup::new(from, to).map_err(error)?;
    if !matches!(backup.step(-1).map_err(error)?, StepResult::Done) {
        return Err("项目库正忙，未能完成复制".into());
    }
    Ok(())
}

fn digest(path: &Path) -> Answer<String> {
    let mut f = File::open(path).map_err(error)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(error)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Serialize, Debug)]
struct Item {
    id: String,
    kind: String,
    at: u64,
    bytes: u64,
}
impl Item {
    fn parse(name: String, bytes: u64) -> Option<Self> {
        let mut fields = name.strip_suffix(".sqlite3")?.split('.');
        let kind = fields.next()?.to_owned();
        let at = fields.next()?.parse().ok()?;
        uuid::Uuid::parse_str(fields.next()?).ok()?;
        let hash = fields.next()?;
        if !matches!(kind.as_str(), "manual" | "upgrade" | "rollback")
            || fields.next().is_some()
            || hash.len() != 64
            || !hash.bytes().all(|v| v.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self {
            id: name,
            kind,
            at,
            bytes,
        })
    }
}

pub(super) struct Vault {
    dir: PathBuf,
    message: Option<String>,
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Workspace {
    pub fn backup_notice(&self) -> Option<String> {
        self.backups.as_ref().and_then(|v| v.message.clone())
    }
}

impl Vault {
    fn new(root: &Path) -> Answer<Self> {
        let dir = root.join("backups");
        if dir.is_symlink() {
            return Err("备份目录不能使用符号链接".into());
        }
        fs::create_dir_all(&dir).map_err(error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(error)?;
        }
        Ok(Self { dir, message: None })
    }
    fn check_dir(&self) -> Answer<()> {
        if !fs::symlink_metadata(&self.dir).map_err(error)?.is_dir() {
            return Err("备份目录已变更，请检查后重试".into());
        }
        Ok(())
    }
    fn items(&self) -> Answer<Vec<Item>> {
        self.check_dir()?;
        let mut result = vec![];
        for item in fs::read_dir(&self.dir).map_err(error)? {
            let entry = item.map_err(error)?;
            if !entry.file_type().map_err(error)?.is_file() {
                continue;
            }
            if let Some(row) = Item::parse(
                entry.file_name().to_string_lossy().into(),
                entry.metadata().map_err(error)?.len(),
            ) {
                result.push(row)
            }
        }
        result.sort_by_key(|x| std::cmp::Reverse(x.at));
        Ok(result)
    }
    pub(super) fn prune(&self, at: u64) -> Answer<()> {
        for file in self.items()? {
            if at.saturating_sub(file.at) >= LIFETIME {
                fs::remove_file(self.dir.join(file.id)).map_err(error)?;
            }
        }
        Ok(())
    }
    fn locate(&self, key: &str) -> Answer<PathBuf> {
        if !self.items()?.iter().any(|x| x.id == key) {
            return Err("找不到本机备份".into());
        }
        Ok(self.dir.join(key))
    }
    fn snapshot(&self, db: &Connection, kind: &str) -> Answer<String> {
        self.check_dir()?;
        check(db)?;
        let at = now();
        let nonce = id();
        let tmp = Scratch(self.dir.join(format!(".{nonce}.partial")));
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&tmp.0).map_err(error)?;
        {
            let mut dest = Connection::open(&tmp.0).map_err(error)?;
            copy(db, &mut dest)?;
            dest.execute_batch("PRAGMA secure_delete=ON;")
                .map_err(error)?;
            // Don't re-enable old permissions or keep the short-lived events beyond
            // 90 days, even on the last day of a backup's lifetime.
            for table in [
                "report_grants",
                "center_grants",
                "pending_restore",
                "local_drafts",
            ] {
                if dest.table_exists(None, table).map_err(error)? {
                    dest.execute(&format!("DELETE FROM {table}"), [])
                        .map_err(error)?;
                }
            }
            let cutoff = at.saturating_sub(90 * DAY - LIFETIME);
            if dest.table_exists(None, "memory_entries").map_err(error)? {
                dest.execute(
                    "DELETE FROM memory_entries WHERE kind!='note' AND observed<?1",
                    [cutoff],
                )
                .map_err(error)?;
            }
            if dest.table_exists(None, "memory_state").map_err(error)? {
                dest.execute("DELETE FROM memory_state WHERE checked<?1", [cutoff])
                    .map_err(error)?;
            }
            dest.execute_batch("PRAGMA journal_mode=DELETE; VACUUM;")
                .map_err(error)?;
            check(&dest)?;
        }
        File::open(&tmp.0)
            .and_then(|f| f.sync_all())
            .map_err(error)?;
        let key = format!("{kind}.{at}.{nonce}.{}.sqlite3", digest(&tmp.0)?);
        fs::rename(&tmp.0, self.dir.join(&key)).map_err(error)?;
        Ok(key)
    }
    fn verified(&self, key: &str) -> Answer<Connection> {
        let path = self.locate(key)?;
        let item = Item::parse(key.to_owned(), 0).ok_or("无效备份")?;
        if now().saturating_sub(item.at) >= LIFETIME {
            return Err("备份已过期".into());
        }
        if !key.ends_with(&format!(".{}.sqlite3", digest(&path)?)) {
            return Err("备份内容已变化，校验未通过".into());
        }
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(error)?;
        check(&db)?;
        Ok(db)
    }
    fn schedule(&self, store: &Store, key: &str) -> Answer<()> {
        if store.projects.iter().any(|p| p.busy()) {
            return Err("请等待项目启动结束".into());
        }
        self.verified(key)?;
        store
            .db
            .execute(
                "INSERT INTO pending_restore(singleton,backup) VALUES(1,?1)",
                [key],
            )
            .map_err(error)?;
        Ok(())
    }
    fn restore(&self, db: &mut Connection, key: &str) -> Answer<()> {
        let saved = self.verified(key)?;
        let mut candidate = Connection::open_in_memory().map_err(error)?;
        copy(&saved, &mut candidate)?;
        let store = Store::new(candidate)?;
        store.db.execute_batch("DELETE FROM center_grants; DELETE FROM report_grants; DELETE FROM pending_restore; DELETE FROM local_drafts;").map_err(error)?;
        check(&store.db)?;
        super::reports::validate_history(&store.db)?;
        self.snapshot(db, "rollback")?;
        copy(&store.db, db)
    }
}

pub(super) fn open(root: &Path) -> Answer<(Store, Vault)> {
    let path = root.join("workspace.sqlite3");
    if path.is_symlink() {
        return Err("项目库不能使用符号链接".into());
    }
    let mut db = Connection::open(path).map_err(error)?;
    let v = version(&db)?;
    let mut vault = Vault::new(root)?;
    vault.prune(now())?;
    if v < VERSION && db.table_exists(None, "projects").map_err(error)? {
        vault.snapshot(&db, "upgrade")?;
        vault.message = Some("旧版项目库已备份，升级完成".into());
    }
    if db.table_exists(None, "pending_restore").map_err(error)? {
        let pending: Option<String> = db
            .query_row(
                "SELECT backup FROM pending_restore WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(error)?;
        if let Some(key) = pending {
            // Consume once before applying it. A crash must not repeat a restore.
            db.execute("DELETE FROM pending_restore", [])
                .map_err(error)?;
            vault.message = Some(match vault.restore(&mut db, &key) {
                Ok(()) => "恢复完成。已保存恢复前的备份，请重新确认 AI 和服务接管授权。".into(),
                Err(e) => format!("恢复未完成，仍使用原有项目库。{e}"),
            });
        }
    }
    Ok((Store::new(db)?, vault))
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    List {},
    Create {},
    Verify { id: String },
    Delete { id: String },
    Restore { id: String },
}
#[derive(Serialize)]
pub struct Overview {
    items: Vec<Item>,
    message: Option<String>,
    version: u32,
}
#[tauri::command]
pub async fn backups(window: WebviewWindow, app: AppHandle, command: Command) -> Answer<Overview> {
    permit(window.label(), "backups")?;
    let exit = matches!(command, Command::Restore { .. });
    let handle = app.clone();
    let view = tauri::async_runtime::spawn_blocking(move || {
        let ws = handle.state::<Workspace>();
        let vault = ws.backups.as_ref().ok_or("临时会话不支持备份")?;
        let store = ws.store()?;
        vault.prune(now())?;
        match command {
            Command::List {} => {}
            Command::Create {} => {
                vault.snapshot(&store.db, "manual")?;
            }
            Command::Verify { id } => {
                vault.verified(&id)?;
            }
            Command::Delete { id } => {
                fs::remove_file(vault.locate(&id)?).map_err(error)?;
            }
            Command::Restore { id } => {
                // Once queued, do not let a later listing failure prevent exit.
                let view = Overview {
                    items: vault.items()?,
                    message: vault.message.clone(),
                    version: version(&store.db)?,
                };
                vault.schedule(&store, &id)?;
                return Ok(view);
            }
        }
        Ok::<_, String>(Overview {
            items: vault.items()?,
            message: vault.message.clone(),
            version: version(&store.db)?,
        })
    })
    .await
    .map_err(error)??;
    if exit {
        app.exit(0)
    }
    Ok(view)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{draft, selected, Temp};

    fn count(db: &Connection, table: &str) -> usize {
        db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    }
    fn sample(root: &Path) -> (Store, Vault) {
        let (mut store, vault) = open(root).unwrap();
        selected(&mut store);
        let p = store.save(None, 0, draft(), false).unwrap();
        store
            .db
            .execute(
                "INSERT INTO center_grants(id,name) VALUES('demo','fixture')",
                [],
            )
            .unwrap();
        store
            .db
            .execute(
                "INSERT INTO report_grants(project,stamp,grant) VALUES(?1,'test','{}')",
                [&p],
            )
            .unwrap();
        store.db.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed) VALUES('n',?1,'note','manual','待办','保留笔记',1)",[&p]).unwrap();
        store.db.execute("INSERT INTO local_drafts(project,ticket,title,detail) VALUES(?1,0,'笔记','私密草稿')",[&p]).unwrap();
        (store, vault)
    }
    #[test]
    fn v6_to_v7_restore_and_rollback_keep_resume_history_and_tasks_by_id() {
        use crate::workspace::{
            memory::Edit,
            model::{Config, Mode, Target},
        };
        let start = std::time::Instant::now();
        let dir = Temp::new();
        let (mut s, _) = open(&dir.0).unwrap();
        selected(&mut s);
        let next = Target {
            app: Some("/Applications/Second.app".into()),
            ..Target::root()
        };
        let a = s
            .save(
                None,
                0,
                Config {
                    mode: Mode::Follow,
                    next: Some(next.clone()),
                    ..draft()
                },
                false,
            )
            .unwrap();
        let b = s
            .save(
                None,
                0,
                Config {
                    name: "乙".into(),
                    root: "/example/other".into(),
                    ..draft()
                },
                false,
            )
            .unwrap();
        for (project, detail) in [(&a, "甲的任务"), (&b, "乙的任务")] {
            s.edit_with_reports(
                Edit::Note {
                    ticket: false,
                    project: project.clone(),
                    title: "待办".into(),
                    detail: detail.into(),
                },
                None,
            )
            .unwrap();
        }
        // Use the old selection schema and the old archive trigger.
        s.db.execute_batch("DROP TRIGGER memory_archive_revision; ALTER TABLE current_project DROP COLUMN previous; PRAGMA user_version=6;").unwrap();
        drop(s);
        let (mut s, vault) = open(&dir.0).unwrap();
        assert_eq!(version(&s.db).unwrap(), 7);
        assert_eq!(s.current_only().unwrap().active.as_ref(), Some(&b));
        assert!(s.previous().unwrap().is_none());
        let items = vault.items().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(version(&vault.verified(&items[0].id).unwrap()).unwrap(), 6);
        let mut config = s.get(&a).unwrap().config.clone();
        config.name = "更名后".into();
        s.save(Some(a.clone()), 1, config.clone(), false).unwrap();
        let verify = |s: &Store| {
            assert_eq!(s.current_only().unwrap().active.as_ref(), Some(&a));
            assert_eq!(s.previous().unwrap().as_ref(), Some(&b));
            let record = s.get(&a).unwrap();
            assert_eq!(record.config.name, "更名后");
            assert_eq!(record.resume().unwrap().1, vec![next.clone()]);
            assert_eq!(
                s.get(&b).unwrap().resume().unwrap().1,
                draft().plans[0].targets
            );
            for (project, task, actions) in [(&a, "甲的任务", 1), (&b, "乙的任务", 0)] {
                let result: (String, i64) = s.db.query_row(
                    "SELECT max(CASE WHEN kind='note' AND done=0 THEN detail END),sum(kind='action') FROM memory_entries WHERE project=?1",
                    [project], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
                assert_eq!(result, (task.into(), actions));
            }
            check(&s.db).unwrap();
        };
        verify(&s);
        let snapshot = vault.snapshot(&s.db, "manual").unwrap();
        s.remove(&a, 2).unwrap();
        assert_eq!(s.current_only().unwrap().active.as_ref(), Some(&b));
        assert!(s.previous().unwrap().is_none());
        selected(&mut s);
        config.next = None;
        let fresh = s.save(None, 0, config, false).unwrap();
        assert_ne!(fresh, a);
        let verify_recreated = |s: &Store| {
            assert!(s.get(&a).is_err());
            assert_eq!(
                s.get(&fresh).unwrap().resume().unwrap().1,
                vec![Target::root()]
            );
            assert_eq!(s.current_only().unwrap().active.as_ref(), Some(&fresh));
            assert_eq!(s.previous().unwrap().as_ref(), Some(&b));
            assert_eq!(count(&s.db, "memory_entries"), 2);
            let archived: (String, u64) = s.db.query_row(
                "SELECT archived,revision FROM memory_entries WHERE project IS NULL AND detail='甲的任务'", [],
                |r| Ok((r.get(0)?,r.get(1)?))).unwrap();
            assert_eq!(archived, ("更名后".into(), 2));
            let surviving: String =
                s.db.query_row(
                    "SELECT project FROM memory_entries WHERE detail='乙的任务'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(surviving, b);
            check(&s.db).unwrap();
        };
        verify_recreated(&s);
        vault.schedule(&s, &snapshot).unwrap();
        drop(s);
        let (s, vault) = open(&dir.0).unwrap();
        verify(&s);
        assert!(s.get(&fresh).is_err());
        let rollback = vault
            .items()
            .unwrap()
            .into_iter()
            .find(|v| v.kind == "rollback")
            .unwrap();
        vault.schedule(&s, &rollback.id).unwrap();
        drop(s);
        let (s, vault) = open(&dir.0).unwrap();
        verify_recreated(&s);
        assert_eq!(
            vault
                .items()
                .unwrap()
                .iter()
                .filter(|v| v.kind == "upgrade")
                .count(),
            1
        );
        eprintln!(
            "v6 migration, snapshot, restore and rollback {:?}",
            start.elapsed()
        );
    }
    #[test]
    fn upgrade_once_and_restore_with_rollback_without_grants() {
        let dir = Temp::new();
        let (store, _) = sample(&dir.0);
        store
            .db
            .execute_batch("PRAGMA user_version=0;DROP TABLE pending_restore;")
            .unwrap();
        drop(store);
        let (store, vault) = open(&dir.0).unwrap();
        let items = vault.items().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, "upgrade");
        assert_eq!(count(&store.db, "center_grants"), 1);
        assert_eq!(count(&store.db, "report_grants"), 1);
        store.db.execute("DELETE FROM memory_entries", []).unwrap();
        vault.schedule(&store, &items[0].id).unwrap();
        drop(store);
        let (store, vault) = open(&dir.0).unwrap();
        assert_eq!(store.projects.len(), 1);
        assert_eq!(count(&store.db, "memory_entries"), 1);
        for t in [
            "report_grants",
            "center_grants",
            "pending_restore",
            "local_drafts",
        ] {
            assert_eq!(count(&store.db, t), 0);
        }
        let rollback = vault
            .items()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == "rollback")
            .unwrap();
        assert_eq!(
            count(&vault.verified(&rollback.id).unwrap(), "memory_entries"),
            0
        );
        drop(store);
        let (_, vault) = open(&dir.0).unwrap();
        assert_eq!(vault.items().unwrap().len(), 2);
        assert!(vault.message.is_none());
    }
    #[test]
    fn corrupted_after_confirmation_is_not_applied_or_retried() {
        let dir = Temp::new();
        let (store, vault) = sample(&dir.0);
        let key = vault.snapshot(&store.db, "manual").unwrap();
        assert!(vault.schedule(&store, "../workspace.sqlite3").is_err());
        store.db.execute("DELETE FROM memory_entries", []).unwrap();
        vault.schedule(&store, &key).unwrap();
        drop(store);
        fs::write(vault.dir.join(&key), "broken").unwrap();
        let (store, vault) = open(&dir.0).unwrap();
        assert!(vault.message.unwrap().contains("恢复未完成"));
        assert_eq!(count(&store.db, "memory_entries"), 0);
        assert_eq!(count(&store.db, "center_grants"), 1);
        assert_eq!(count(&store.db, "pending_restore"), 0);
    }
    #[test]
    fn schema_downgrade_and_invalid_project_fail_without_mutation() {
        let dir = Temp::new();
        let (store, _) = sample(&dir.0);
        store.db.execute_batch("PRAGMA user_version=99").unwrap();
        drop(store);
        assert!(open(&dir.0).is_err());
        let db = Connection::open(dir.0.join("workspace.sqlite3")).unwrap();
        assert_eq!(
            db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            99
        );
        db.execute_batch(
            "PRAGMA user_version=0;DROP TABLE pending_restore; UPDATE projects SET document='bad'",
        )
        .unwrap();
        drop(db);
        assert!(open(&dir.0).is_err());
        let db = Connection::open(dir.0.join("workspace.sqlite3")).unwrap();
        assert_eq!(version(&db).unwrap(), 0);
        assert!(!db.table_exists(None, "pending_restore").unwrap());
        assert_eq!(count(&db, "memory_entries"), 1);
    }
    #[test]
    fn expiry_is_bounded_and_does_not_prune_unrelated_files() {
        let dir = Temp::new();
        let (store, vault) = sample(&dir.0);
        store.db.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed) SELECT 'raw',id,'file','live','file','entry',?1 FROM projects",[now()-85*DAY]).unwrap();
        let key = vault.snapshot(&store.db, "manual").unwrap();
        let db = vault.verified(&key).unwrap();
        assert_eq!(count(&db, "memory_entries"), 1);
        assert_eq!(count(&store.db, "memory_entries"), 2);
        drop(db);
        let unrelated = vault.dir.join("notes.sqlite3");
        fs::write(&unrelated, "keep").unwrap();
        vault.prune(now() + LIFETIME).unwrap();
        assert!(vault.items().unwrap().is_empty() && unrelated.exists());
    }
    #[cfg(unix)]
    #[test]
    fn redirected_backup_folder_is_rejected() {
        let dir = Temp::new();
        let other = Temp::new();
        let (store, vault) = open(&dir.0).unwrap();
        fs::remove_dir(&vault.dir).unwrap();
        std::os::unix::fs::symlink(&other.0, &vault.dir).unwrap();
        assert!(vault.items().is_err());
        assert!(vault.snapshot(&store.db, "manual").is_err());
        assert!(open(&dir.0).is_err());
        assert!(fs::read_dir(&other.0).unwrap().next().is_none());
    }
}
