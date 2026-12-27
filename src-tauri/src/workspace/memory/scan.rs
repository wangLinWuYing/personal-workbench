use super::super::library::scan::{identity, ignored};
use super::*;
use rusqlite::OptionalExtension;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::UNIX_EPOCH,
};

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct Stamp {
    identity: String,
    bytes: u64,
    modified: u64,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Default)]
struct Snapshot {
    files: BTreeMap<String, Stamp>,
    head: Option<String>,
}
struct Commit {
    hash: String,
    title: String,
    time: u64,
}
pub(super) fn relevant(path: &Path) -> bool {
    if path.starts_with(".git/logs/HEAD") {
        return true;
    }
    !path.iter().any(|s| {
        s.to_str()
            .is_none_or(|s| ignored(s) || s.chars().any(char::is_control))
    })
}

// Read a bounded tail of the local HEAD reflog. No Git commands, hooks, remotes,
// author names, diffs or file bodies. A missing cursor never replays old history.
fn commits(root: &Path, last: Option<&str>) -> std::io::Result<(Option<String>, Vec<Commit>)> {
    let path = root.join(".git/logs/HEAD");
    let skip = || (last.map(str::to_string), vec![]);
    let Ok(canonical) = path.canonicalize() else {
        return Ok(skip());
    };
    if canonical != path || !path.is_file() {
        return Ok(skip());
    }
    let mut file = fs::File::open(&path)?;
    let length = file.metadata()?.len();
    let start = length.saturating_sub(2 * 1024 * 1024);
    file.seek(SeekFrom::Start(start))?;
    let mut text = vec![];
    file.take(length - start).read_to_end(&mut text)?;
    if !text.ends_with(b"\n") {
        return Ok(skip());
    }
    let data = String::from_utf8_lossy(&text);
    let mut head = None;
    let mut new = vec![];
    let mut found = last.is_none() && start == 0;
    for line in data.lines().skip(usize::from(start > 0)) {
        let Some((prefix, msg)) = line.split_once('\t') else {
            continue;
        };
        let mut fields = prefix.split_whitespace();
        let Some(hash) = fields.nth(1) else { continue };
        if !matches!(hash.len(), 40 | 64) || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let Some(time) = fields.rev().nth(1).and_then(|s| s.parse().ok()) else {
            continue;
        };
        // Store only a cursor, never the author's identity or the raw log.
        let cursor = format!("{hash}:{time}");
        if Some(cursor.as_str()) == last {
            found = true;
            new.clear();
        } else if found {
            if let Some((action, subject)) = msg.split_once(": ") {
                if matches!(
                    action,
                    "commit"
                        | "commit (initial)"
                        | "commit (amend)"
                        | "commit (merge)"
                        | "cherry-pick"
                        | "merge"
                ) {
                    new.push(Commit {
                        hash: hash.into(),
                        title: subject.chars().take(512).collect(),
                        time,
                    });
                }
            }
        }
        head = Some(cursor);
    }
    Ok((head.or_else(|| last.map(str::to_string)), new))
}
fn read(
    root: &Path,
    excluded: Option<&Path>,
    last: Option<&str>,
) -> std::io::Result<(Snapshot, Vec<Commit>)> {
    let valid = |p: &Path| -> std::io::Result<()> {
        if p.parent().is_none()
            || p.canonicalize()? != p
            || !p.is_dir()
            || excluded.is_some_and(|x| p.starts_with(x))
        {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    };
    valid(root)?;
    let mut dirs = vec![root.to_owned()];
    let mut files = BTreeMap::new();
    while let Some(dir) = dirs.pop() {
        valid(&dir)?;
        for item in fs::read_dir(&dir)? {
            let item = item?;
            let path = item.path();
            let relative = path.strip_prefix(root).expect("child of project root");
            if !relevant(relative) || excluded == Some(path.as_path()) {
                continue;
            }
            let meta = item.metadata()?;
            if meta.is_dir() {
                dirs.push(path);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(name) = relative.to_str() else {
                continue;
            };
            let modified = meta
                .modified()?
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            files.insert(
                name.into(),
                Stamp {
                    identity: identity(&meta, name),
                    bytes: meta.len(),
                    modified,
                },
            );
        }
    }
    let (head, log) = commits(root, last)?;
    valid(root)?;
    Ok((Snapshot { files, head }, log))
}
struct Change {
    title: &'static str,
    detail: String,
    occurred: Option<u64>,
}
fn diff(old: &Snapshot, new: &Snapshot, since: u64, at: u64) -> Vec<Change> {
    let mut changes = vec![];
    let mut gone = HashMap::new();
    let mut added = HashMap::new();
    for (path, stamp) in &old.files {
        if !new.files.contains_key(path) {
            gone.entry(&stamp.identity)
                .or_insert_with(Vec::new)
                .push(path);
        }
    }
    for (path, stamp) in &new.files {
        if let Some(before) = old.files.get(path) {
            if stamp != before {
                let modified = stamp.modified / 1_000_000_000;
                let occurred = (stamp.modified != before.modified
                    && (since..=at).contains(&modified))
                .then_some(modified);
                changes.push(Change {
                    title: "修改文件",
                    detail: path.clone(),
                    occurred,
                });
            }
        } else {
            added
                .entry(&stamp.identity)
                .or_insert_with(Vec::new)
                .push(path);
        }
    }
    for (identity, paths) in added {
        if paths.len() == 1 && gone.get(identity).is_some_and(|v| v.len() == 1) {
            let before = gone.remove(identity).unwrap()[0];
            changes.push(Change {
                title: "移动或重命名",
                detail: format!("{before} → {}", paths[0]),
                occurred: None,
            });
        } else {
            for path in paths {
                changes.push(Change {
                    title: "新增文件",
                    detail: path.clone(),
                    occurred: None,
                });
            }
        }
    }
    for path in gone.into_values().flatten() {
        changes.push(Change {
            title: "删除文件",
            detail: path.clone(),
            occurred: None,
        });
    }
    changes.sort_unstable_by(|a, b| a.detail.cmp(&b.detail));
    changes
}

pub(super) fn reconcile(
    ws: &Workspace,
    project: &str,
    root: &Path,
    excluded: Option<&Path>,
    catchup: bool,
    watching: bool,
) -> Answer<usize> {
    let previous = ws.store()?.db.query_row(
        "SELECT checked,snapshot,issue FROM memory_state WHERE project=?1 AND checked IS NOT NULL",
        [project],
        |r| Ok((
            r.get::<_, u64>(0)?,
            r.get::<_, Vec<u8>>(1)?,
            r.get::<_, Option<String>>(2)?,
        )),
    ).optional().map_err(error)?;
    let since = previous.as_ref().map(|v| v.0);
    let recovering = previous.as_ref().is_some_and(|v| v.2.is_some());
    let old: Snapshot = match previous {
        Some((_, blob, _)) => serde_json::from_slice(&blob).map_err(error)?,
        None => Snapshot::default(),
    };
    // One worker serializes scans. Walk and compare outside the shared project lock.
    let result = read(root, excluded, old.head.as_deref());
    let at = now();
    let (new, log) = match result {
        Ok(v) => v,
        Err(_) => {
            let store = ws.store()?;
            if store.get(project)?.config.root != root.to_string_lossy() {
                return Ok(0);
            }
            store
                .db
                .execute(
                    "INSERT INTO memory_state(project,issue,watching) VALUES(?1,?2,0)
                ON CONFLICT(project) DO UPDATE SET issue=excluded.issue,watching=0",
                    params![
                        project,
                        "目录离线或读取不完整，已保留上次检查结果。请确认访问权限后补查。"
                    ],
                )
                .map_err(error)?;
            return Err("项目目录不可用，已保留上次检查结果".into());
        }
    };
    let changes = since
        .map(|time| diff(&old, &new, time, at))
        .unwrap_or_default();
    let bytes = if since.is_none() || old != new {
        Some(serde_json::to_vec(&new).map_err(error)?)
    } else {
        None
    };
    let mut store = ws.store()?;
    if store.get(project)?.config.root != root.to_string_lossy() {
        return Ok(0);
    }
    let tx = store.db.transaction().map_err(error)?;
    let source = if catchup || recovering || since.is_some_and(|s| at.saturating_sub(s) > 180) {
        "catchup"
    } else {
        "live"
    };
    let mut n = 0;
    for change in changes {
        Entry {
            kind: "file",
            source,
            title: change.title,
            detail: &change.detail,
            observed: at,
            occurred: change.occurred,
            since,
        }
        .insert(&tx, project)?;
        n += 1;
    }
    if let Some(start) = since {
        for c in log.into_iter().filter(|c| {
            c.time >= at.saturating_sub(KEEP)
                && c.time <= at
                && (old.head.is_some() || c.time >= start)
        }) {
            Entry {
                kind: "git",
                source,
                title: "Git 提交",
                detail: &format!("{} · {}", &c.hash[..8], c.title),
                observed: at,
                occurred: Some(c.time),
                since,
            }
            .insert(&tx, project)?;
            n += 1;
        }
    }
    tx.execute("INSERT INTO memory_state(project,checked,snapshot,watching) VALUES(?1,?2,?3,?4)
        ON CONFLICT(project) DO UPDATE SET checked=excluded.checked,snapshot=coalesce(excluded.snapshot,memory_state.snapshot),
        issue=NULL,watching=excluded.watching",params![project,at,bytes,watching]).map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(n)
}
