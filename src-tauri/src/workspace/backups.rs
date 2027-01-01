use super::{
    backup_preview::Counts,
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
impl Scratch {
    fn create(path: PathBuf) -> Answer<(Self, File)> {
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // Arm cleanup only after create_new succeeds: never delete an existing file.
        let writer = options.open(&path).map_err(error)?;
        Ok((Self(path), writer))
    }
}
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
        self.snapshot_with_sync(db, kind, File::sync_all)
    }
    fn snapshot_with_sync(
        &self,
        db: &Connection,
        kind: &str,
        sync: impl FnOnce(&File) -> std::io::Result<()>,
    ) -> Answer<String> {
        self.check_dir()?;
        check(db)?;
        let at = now();
        let nonce = id();
        let path = self.dir.join(format!(".{nonce}.partial"));
        let (tmp, initial) = Scratch::create(path)?;
        drop(initial);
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
                "focus_session",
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
        // Windows FlushFileBuffers needs write access, and SQLite must not share
        // an open writable handle during VACUUM; reopen after SQLite closes.
        let writer = File::options().write(true).open(&tmp.0).map_err(error)?;
        sync(&writer).map_err(|e| format!("备份写入磁盘失败，未生成新备份。{e}"))?;
        drop(writer);
        let key = format!("{kind}.{at}.{nonce}.{}.sqlite3", digest(&tmp.0)?);
        let target = self.dir.join(&key);
        #[cfg(windows)]
        {
            let mut last = None;
            for attempt in 0..15 {
                match fs::rename(&tmp.0, &target) {
                    Ok(()) => {
                        last = None;
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && attempt < 14 => {
                        last = Some(e);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                    }
                    Err(e) => return Err(error(e)),
                }
            }
            if let Some(e) = last {
                return Err(error(e));
            }
        }
        #[cfg(not(windows))]
        fs::rename(&tmp.0, &target).map_err(error)?;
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
    pub(super) fn candidate(&self, key: &str) -> Answer<Store> {
        let saved = self.verified(key)?;
        let mut candidate = Connection::open_in_memory().map_err(error)?;
        copy(&saved, &mut candidate)?;
        let store = Store::new(candidate)?;
        store.db.execute_batch("DELETE FROM center_grants; DELETE FROM report_grants; DELETE FROM pending_restore; DELETE FROM local_drafts; DELETE FROM focus_session;").map_err(error)?;
        check(&store.db)?;
        super::reports::validate_history(&store.db)?;
        Ok(store)
    }
    fn restore(&self, db: &mut Connection, key: &str) -> Answer<()> {
        let store = self.candidate(key)?;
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
    Restore { id: String, expected: Counts },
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
            Command::Restore { id, expected } => {
                expected.recheck(&store)?;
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
        store
            .db
            .execute(
                "INSERT INTO focus_session VALUES(1,'test',?1,'保密任务',600,NULL)",
                [&p],
            )
            .unwrap();
        (store, vault)
    }

    #[test]
    fn restore_v7_before_and_after_planning_and_recheck_pending_counts() {
        let dir = Temp::new();
        let (store, vault) = sample(&dir.0);
        store
            .db
            .execute_batch(
                "DROP TRIGGER day_completed; DROP TRIGGER day_archived; DROP TABLE day_plan;",
            )
            .unwrap();
        let legacy = vault.snapshot(&store.db, "manual").unwrap();
        drop(store);
        let (store, vault) = open(&dir.0).unwrap();
        let before = Counts::read(&store).unwrap();
        assert_eq!((before.pending, before.scheduled), (1, 0));
        store
            .db
            .execute(
                "INSERT INTO day_plan(note,position,planned) VALUES('n',-1,55)",
                [],
            )
            .unwrap();
        assert!(before.recheck(&store).is_err());
        let planned = vault.snapshot(&store.db, "manual").unwrap();
        assert_eq!(
            Counts::read(&vault.candidate(&planned).unwrap())
                .unwrap()
                .scheduled,
            1
        );
        vault.schedule(&store, &legacy).unwrap();
        drop(store);
        let (store, vault) = open(&dir.0).unwrap();
        assert_eq!(Counts::read(&store).unwrap().scheduled, 0);
        assert_eq!(count(&store.db, "day_plan"), 0);
        vault.schedule(&store, &planned).unwrap();
        drop(store);
        let (store, _) = open(&dir.0).unwrap();
        let counts = Counts::read(&store).unwrap();
        assert_eq!(
            (
                counts.pending,
                counts.scheduled,
                counts.drafts,
                counts.focus
            ),
            (1, 1, 0, false)
        );
        store
            .db
            .execute(
                "UPDATE memory_entries SET done=1, edited=88 WHERE id='n'",
                [],
            )
            .unwrap();
        assert_eq!(Counts::read(&store).unwrap().scheduled, 0);
        let restored: (i64, i64, i64) = store
            .db
            .query_row(
                "SELECT position,planned,completed FROM day_plan WHERE note='n'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(restored, (-1, 55, 88));
        check(&store.db).unwrap();
    }

    #[test]
    fn comparison_checks_real_restore_without_mutating_or_exposing_drafts() {
        use crate::workspace::backup_preview::Comparison;
        let dir = Temp::new();
        let (store, vault) = sample(&dir.0);
        let key = vault.snapshot(&store.db, "manual").unwrap();
        let saved = vault.candidate(&key).unwrap();
        let view = Comparison::compare(&store, &saved).unwrap();
        assert!(view.current.focus && !view.saved.focus);
        assert_eq!((view.current.drafts, view.saved.drafts), (1, 0));
        assert_eq!((view.current.pending, view.saved.notes), (1, 1));
        let json = serde_json::to_string(&view).unwrap();
        assert!(
            !json.contains("保密任务") && !json.contains("私密草稿") && !json.contains("保留笔记")
        );
        view.current.recheck(&store).unwrap();
        store.db.execute("DELETE FROM local_drafts", []).unwrap();
        assert!(view.current.recheck(&store).is_err());
        let none = Store::new(Connection::open_in_memory().unwrap()).unwrap();
        let removed = Comparison::compare(&store, &none).unwrap();
        assert_eq!(
            (removed.removed, removed.added, removed.examples.len()),
            (1, 0, 1)
        );
        assert_eq!(Comparison::compare(&none, &saved).unwrap().added, 1);
        assert_eq!(count(&store.db, "pending_restore"), 0);
        assert_eq!(vault.items().unwrap().len(), 1);
    }

    #[test]
    fn scratch_creation_collision_never_removes_someone_elses_file() {
        let dir = Temp::new();
        let path = dir.0.join(".existing.partial");
        fs::write(&path, b"keep").unwrap();
        assert!(Scratch::create(path.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"keep");
    }

    #[test]
    fn snapshot_sync_has_write_access_and_preserves_the_finished_database() {
        let dir = Temp::new();
        let (store, vault) = sample(&dir.0);
        let mut flushed = None;
        let key = vault
            .snapshot_with_sync(&store.db, "manual", |file| {
                // macOS permits sync_all on a read-only descriptor. Setting the
                // existing length also checks write access without changing bytes.
                let len = file.metadata()?.len();
                assert!(len > 0);
                file.set_len(len)?;
                file.sync_all()?;
                flushed = Some(len);
                Ok(())
            })
            .unwrap();
        let item = vault.items().unwrap().pop().unwrap();
        assert_eq!(Some(item.bytes), flushed);
        let saved = vault.verified(&key).unwrap();
        assert_eq!(count(&saved, "memory_entries"), 1);
        assert_eq!(count(&saved, "focus_session"), 0);
        assert_eq!(count(&store.db, "focus_session"), 1);
        assert_eq!(count(&saved, "local_drafts"), 0);
        assert_eq!(count(&store.db, "local_drafts"), 1);
    }

    #[test]
    fn snapshot_sync_failure_keeps_previous_backup_and_cleans_partial() {
        let dir = Temp::new();
        let (store, vault) = sample(&dir.0);
        let previous = vault.snapshot(&store.db, "manual").unwrap();
        let failure = vault
            .snapshot_with_sync(&store.db, "rollback", |_| {
                Err(std::io::Error::other("fixture flush failure"))
            })
            .unwrap_err();
        assert!(failure.contains("fixture flush failure"));
        assert_eq!(fs::read_dir(&vault.dir).unwrap().count(), 1);
        vault.verified(&previous).unwrap();
        assert_eq!(count(&store.db, "local_drafts"), 1);
        assert_eq!(count(&store.db, "center_grants"), 1);
        check(&store.db).unwrap();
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
            "focus_session",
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
