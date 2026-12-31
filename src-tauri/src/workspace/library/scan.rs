use super::{Source, Store};
use crate::workspace::model::{id, now};
use crate::{error, Answer};
use rusqlite::{params, Connection};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU8, Ordering},
    time::UNIX_EPOCH,
};

#[derive(Default)]
pub struct Scanner(AtomicU8);

impl Scanner {
    pub(super) fn begin(&self) -> Answer<Guard<'_>> {
        self.0
            .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
            .map_err(|_| "正在更新素材，请稍后重试")?;
        Ok(Guard(self))
    }
    pub(super) fn cancel(&self) {
        let _ = self
            .0
            .compare_exchange(1, 2, Ordering::SeqCst, Ordering::SeqCst);
    }
    pub(super) fn busy(&self) -> bool {
        self.0.load(Ordering::SeqCst) != 0
    }
    fn check(&self) -> Answer<()> {
        if self.0.load(Ordering::SeqCst) == 2 {
            return Err("已取消扫描，保留上次完整索引".into());
        }
        Ok(())
    }
}
pub(super) struct Guard<'a>(&'a Scanner);
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0 .0.store(0, Ordering::SeqCst);
    }
}

#[derive(Debug)]
pub(super) struct File {
    path: String,
    identity: String,
    bytes: u64,
    modified: u64,
}

fn timestamp(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}
#[cfg(not(unix))]
pub(in crate::workspace) fn identity(_: &fs::Metadata, path: &str) -> String {
    path.into()
}

#[cfg(unix)]
pub(in crate::workspace) fn identity(meta: &fs::Metadata, path: &str) -> String {
    use std::os::unix::fs::MetadataExt;
    if meta.ino() != 0 {
        return format!(
            "{}:{}:{}",
            meta.dev(),
            meta.ino(),
            timestamp(meta.created())
        );
    }
    path.into()
}

pub(in crate::workspace) fn ignored(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "node_modules" | "__pycache__" | "DerivedData" | "target" | "Pods"
        )
        || matches!(
            name.rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "app" | "framework" | "bundle" | "photoslibrary" | "xcodeproj" | "xcworkspace" | "git"
        )
}

impl Scanner {
    // A missing root or an incomplete walk must never look like a successful empty scan.
    pub(super) fn walk(&self, root: &str) -> Answer<Result<Vec<File>, String>> {
        let start = PathBuf::from(root);
        let mut files = Vec::new();
        let mut dirs = vec![start.clone()];
        let unavailable = || Ok(Err("目录离线或无权访问，已保留上次索引".into()));
        if !valid_dir(&start) {
            return unavailable();
        }
        while let Some(dir) = dirs.pop() {
            self.check()?;
            if !valid_dir(&dir) {
                return unavailable();
            }
            let Ok(iter) = fs::read_dir(&dir) else {
                return unavailable();
            };
            for entry in iter {
                self.check()?;
                let Ok(entry) = entry else {
                    return unavailable();
                };
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                if ignored(&name) || name.chars().any(char::is_control) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    return unavailable();
                };
                if meta.is_dir() {
                    dirs.push(entry.path());
                    continue;
                }
                if !meta.is_file() {
                    continue;
                }
                let Some(path) = entry.path().to_str().map(str::to_owned) else {
                    continue;
                };
                files.push(File {
                    identity: identity(&meta, &path),
                    path,
                    bytes: meta.len(),
                    modified: timestamp(meta.modified()),
                });
            }
        }
        if !valid_dir(&start) {
            return unavailable();
        }
        Ok(Ok(files))
    }
}
fn valid_dir(path: &Path) -> bool {
    path.is_dir() && fs::canonicalize(path).is_ok_and(|p| p == path)
}

pub(super) fn cleanup(db: &Connection) -> Answer<()> {
    db.execute_batch("
        DELETE FROM media WHERE NOT EXISTS(SELECT 1 FROM media_paths WHERE media_paths.asset=media.id);
    ").map_err(error)
}

impl Store {
    pub(super) fn apply_scan(
        &mut self,
        source: &Source,
        scanned: Result<Vec<File>, String>,
        scanner: &Scanner,
    ) -> Answer<()> {
        scanner.check()?;
        let tx = self.db.transaction().map_err(error)?;
        let time = now();
        let files = match scanned {
            Err(problem) => {
                tx.execute(
                    "UPDATE media_roots SET problem=?2 WHERE id=?1",
                    params![source.id, problem],
                )
                .map_err(error)?;
                scanner.check()?;
                return tx.commit().map_err(error);
            }
            Ok(files) => files,
        };
        if tx
            .execute(
                "UPDATE media_roots SET problem=NULL,checked=?2 WHERE id=?1",
                params![source.id, time],
            )
            .map_err(error)?
            == 0
        {
            return Ok(());
        }
        // Match by path first. Keep stable rows in place even when one
        // file changes. Rowids are used only within this transaction.
        let mut incoming: HashMap<_, _> = files.iter().map(|f| (f.path.as_str(), f)).collect();
        let mut obsolete = Vec::new();
        let mut edits = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT rowid,path,identity,bytes,modified,asset FROM media_paths WHERE source=?1",
            ).map_err(error)?;
            let mut rows = stmt.query([&source.id]).map_err(error)?;
            while let Some(row) = rows.next().map_err(error)? {
                scanner.check()?;
                let rowid: i64 = row.get(0).map_err(error)?;
                let path = row.get_ref(1).map_err(error)?.as_str().map_err(error)?;
                if let Some(file) = incoming.remove(path) {
                    if file.identity == row.get_ref(2).map_err(error)?.as_str().map_err(error)? {
                        if file.bytes != row.get::<_, u64>(3).map_err(error)?
                            || file.modified != row.get::<_, u64>(4).map_err(error)?
                        {
                            edits.push((rowid, file));
                        }
                        continue;
                    }
                    incoming.insert(&file.path, file);
                }
                obsolete.push((
                    rowid,
                    row.get::<_, String>(5).map_err(error)?,
                    !incoming.contains_key(path),
                ));
            }
        }
        if !edits.is_empty() {
            let mut update = tx
                .prepare("UPDATE media_paths SET bytes=?2,modified=?3 WHERE rowid=?1")
                .map_err(error)?;
            for (rowid, file) in edits {
                scanner.check()?;
                update
                    .execute(params![rowid, file.bytes, file.modified])
                    .map_err(error)?;
            }
        }
        // Moves and atomic saves need the old identities until their new
        // destinations have been assigned. Pure edits skip this work entirely.
        if !incoming.is_empty() {
            write_incoming(&tx, scanner, source, &files, &incoming)?;
        }
        if !obsolete.is_empty() {
            let mut remove = tx
                .prepare("DELETE FROM media_paths WHERE rowid=?1")
                .map_err(error)?;
            let mut prune = tx.prepare(
                "DELETE FROM media WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM media_paths WHERE asset=?1)",
            ).map_err(error)?;
            for (rowid, old, gone) in obsolete {
                scanner.check()?;
                if gone {
                    remove.execute([rowid]).map_err(error)?;
                }
                prune.execute([old]).map_err(error)?;
            }
        }
        scanner.check()?;
        tx.commit().map_err(error)
    }
}

fn write_incoming(
    db: &Connection,
    scanner: &Scanner,
    source: &Source,
    files: &[File],
    incoming: &HashMap<&str, &File>,
) -> Answer<()> {
    let wanted: HashSet<_> = incoming.values().map(|f| f.identity.as_str()).collect();
    let mut by_file = HashMap::new();
    let mut by_path = HashMap::new();
    {
        // Keep only matches for new/replaced paths, not a second
        // in-memory copy of every source in the global library.
        let mut stmt = db
            .prepare("SELECT path,identity,asset FROM media_paths")
            .map_err(error)?;
        let mut rows = stmt.query([]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            scanner.check()?;
            let identity = row.get_ref(1).map_err(error)?.as_str().map_err(error)?;
            if wanted.contains(identity) {
                by_file.insert(identity.to_owned(), row.get::<_, String>(2).map_err(error)?);
            }
            let path = row.get_ref(0).map_err(error)?.as_str().map_err(error)?;
            if incoming.contains_key(path) {
                by_path.insert(path.to_owned(), row.get::<_, String>(2).map_err(error)?);
            }
        }
    }
    // Reserve identities before path fallback. On an atomic save a
    // different hard link can still own the old ID in another root.
    if !by_path.is_empty() {
        let mut assigned: HashSet<_> = by_file.values().cloned().collect();
        let present: HashSet<_> = files.iter().map(|f| f.identity.as_str()).collect();
        let mut aliases = db
            .prepare("SELECT source,path,identity FROM media_paths WHERE asset=?1")
            .map_err(error)?;
        for file in files.iter().filter(|f| by_path.contains_key(&f.path)) {
            scanner.check()?;
            if by_file.contains_key(&file.identity) {
                continue;
            }
            let old = &by_path[&file.path];
            let mut rows = aliases.query([old]).map_err(error)?;
            let mut reserved = false;
            while let Some(row) = rows.next().map_err(error)? {
                let other_root =
                    row.get_ref(0).map_err(error)?.as_str().map_err(error)? != source.id;
                let other_path =
                    row.get_ref(1).map_err(error)?.as_str().map_err(error)? != file.path;
                let identity = row.get_ref(2).map_err(error)?.as_str().map_err(error)?;
                if present.contains(identity) || (other_root && other_path) {
                    reserved = true;
                    break;
                }
            }
            if !reserved && assigned.insert(old.clone()) {
                by_file.insert(file.identity.clone(), old.clone());
            }
        }
    }
    let mut new_asset = db
        .prepare("INSERT OR IGNORE INTO media(id) VALUES(?1)")
        .map_err(error)?;
    let mut save = db
        .prepare(
            "INSERT INTO media_paths(source,path,identity,asset,bytes,modified)
                VALUES(?1,?2,?3,?4,?5,?6)
                ON CONFLICT(source,path) DO UPDATE SET identity=excluded.identity,
                asset=excluded.asset,bytes=excluded.bytes,modified=excluded.modified",
        )
        .map_err(error)?;
    for file in files
        .iter()
        .filter(|f| incoming.contains_key(f.path.as_str()))
    {
        scanner.check()?;
        let uid = by_file.entry(file.identity.clone()).or_insert_with(id);
        new_asset.execute([&*uid]).map_err(error)?;
        save.execute(params![
            source.id,
            file.path,
            file.identity,
            *uid,
            file.bytes,
            file.modified
        ])
        .map_err(error)?;
    }
    Ok(())
}

#[test]
fn sparse_changes_in_large_source_preserve_ids_and_bound_writes() {
    use crate::workspace::tests::{draft, store};
    let mut s = store();
    let project = s.save(None, 0, draft(), false).unwrap();
    s.db.execute_batch("INSERT INTO media_roots(id,path) VALUES('source','/synthetic')")
        .unwrap();
    let source = s.sources(false).unwrap().pop().unwrap();
    let scanner = Scanner::default();
    let batch = |step: usize| {
        (0..10_000)
            .filter(|n| step < 2 || *n != 234)
            .map(|n| File {
                path: if step >= 2 && n == 99 {
                    "/synthetic/moved.jpg".into()
                } else {
                    format!("/synthetic/{n}.jpg")
                },
                identity: format!("f{n}"),
                bytes: if step >= 1 && n == 10 { 512 } else { 128 },
                modified: if step >= 1 && n == 10 { 2 } else { 1 },
            })
            .collect::<Vec<_>>()
    };
    s.apply_scan(&source, Ok(batch(0)), &scanner).unwrap();
    let asset = |s: &Store, key: &str| {
        s.db.query_row(
            "SELECT asset FROM media_paths WHERE identity=?1",
            [key],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    };
    let retained = asset(&s, "f99");
    let edited = asset(&s, "f10");
    let removed = asset(&s, "f234");
    s.link_assets(
        &[retained.clone(), edited.clone(), removed.clone()],
        &project,
        true,
    )
    .unwrap();
    let mut writes = vec![];
    for step in 0..=2 {
        let files = batch(step);
        let before = s.db.total_changes();
        let start = std::time::Instant::now();
        s.apply_scan(&source, Ok(files), &scanner).unwrap();
        let changes = s.db.total_changes() - before;
        eprintln!("10k step {step}: {:?} changes={changes}", start.elapsed());
        writes.push(changes);
    }
    assert_eq!(s.asset(&retained).unwrap().path, "/synthetic/moved.jpg");
    assert_eq!(s.asset(&retained).unwrap().projects, vec![project.clone()]);
    assert_eq!(s.asset(&edited).unwrap().bytes, 512);
    assert_eq!(s.asset(&edited).unwrap().projects, vec![project]);
    assert!(s.asset(&removed).is_err());
    assert!(
        writes[0] <= 1 && writes[1] <= 2 && writes[2] <= 8,
        "{writes:?}"
    );
}
