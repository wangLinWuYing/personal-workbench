use super::{Source, Store};
use crate::workspace::model::{id, now};
use crate::{error, Answer};
use rusqlite::{params, Connection};
use std::{
    collections::HashMap,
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
pub(in crate::workspace) fn identity(meta: &fs::Metadata, path: &str) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.ino() != 0 {
            return format!(
                "{}:{}:{}",
                meta.dev(),
                meta.ino(),
                timestamp(meta.created())
            );
        }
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
        // A periodic refresh should not rewrite unchanged files or their links.
        {
            let incoming: HashMap<_, _> = files.iter().map(|f| (f.path.as_str(), f)).collect();
            let mut stmt = tx
                .prepare("SELECT path,identity,bytes,modified FROM media_paths WHERE source=?1")
                .map_err(error)?;
            let mut rows = stmt.query([&source.id]).map_err(error)?;
            let mut matched = 0;
            let mut unchanged = true;
            while let Some(row) = rows.next().map_err(error)? {
                let path = row.get::<_, String>(0).map_err(error)?;
                if let Some(f) = incoming.get(path.as_str()) {
                    if f.identity == row.get::<_, String>(1).map_err(error)?
                        && f.bytes == row.get::<_, u64>(2).map_err(error)?
                        && f.modified == row.get::<_, u64>(3).map_err(error)?
                    {
                        matched += 1;
                        continue;
                    }
                }
                unchanged = false;
                break;
            }
            drop(rows);
            drop(stmt);
            if unchanged && matched == files.len() {
                scanner.check()?;
                return tx.commit().map_err(error);
            }
        }
        let mut by_path = HashMap::new();
        let mut by_file = HashMap::new();
        {
            let mut stmt = tx
                .prepare("SELECT path,identity,asset FROM media_paths")
                .map_err(error)?;
            let mut rows = stmt.query([]).map_err(error)?;
            while let Some(row) = rows.next().map_err(error)? {
                let uid = row.get::<_, String>(2).map_err(error)?;
                by_file.insert(row.get::<_, String>(1).map_err(error)?, uid.clone());
                by_path.insert(row.get::<_, String>(0).map_err(error)?, uid);
            }
        }
        // Prefer filesystem identity for moves and hard links. Use the original path for
        // atomic saves and remounts where the filesystem device number has changed.
        let claimed = files
            .iter()
            .filter_map(|f| by_file.get(&f.identity).cloned())
            .collect::<std::collections::HashSet<_>>();
        tx.execute("DELETE FROM media_paths WHERE source=?1", [&source.id])
            .map_err(error)?;
        {
            let mut new_asset = tx
                .prepare("INSERT OR IGNORE INTO media(id) VALUES(?1)")
                .map_err(error)?;
            let mut save=tx.prepare("INSERT INTO media_paths(source,path,identity,asset,bytes,modified) VALUES(?1,?2,?3,?4,?5,?6)").map_err(error)?;
            let mut seen = claimed;
            for file in files {
                scanner.check()?;
                let uid = by_file.entry(file.identity.clone()).or_insert_with(|| {
                    let uid = by_path
                        .get(&file.path)
                        .filter(|old| !seen.contains(*old))
                        .cloned()
                        .unwrap_or_else(id);
                    seen.insert(uid.clone());
                    uid
                });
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
        }
        cleanup(&tx)?;
        scanner.check()?;
        tx.commit().map_err(error)
    }
}
