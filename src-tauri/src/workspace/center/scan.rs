use super::*;
use platform::Process;
use std::{collections::BTreeMap, process::Command};

pub(super) fn listeners() -> Option<BTreeMap<i32, BTreeSet<u16>>> {
    // -Fpn omits command lines. Per-process ownership is checked by libproc as well.
    static UID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let uid = match UID.get() {
        Some(uid) => uid,
        None => {
            let out = Command::new("/usr/bin/id").arg("-u").output().ok()?;
            if !out.status.success() {
                return None;
            }
            let id = std::str::from_utf8(&out.stdout)
                .ok()?
                .trim()
                .parse::<u32>()
                .ok()?;
            UID.get_or_init(|| id.to_string())
        }
    };
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-u", uid, "-iTCP", "-sTCP:LISTEN", "-Fpn"])
        .output()
        .ok()?;
    if !output.status.success() && !(output.status.code() == Some(1) && output.stderr.is_empty()) {
        return None;
    }
    let mut entries = BTreeMap::<i32, BTreeSet<u16>>::new();
    let mut pid = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse::<i32>().ok();
        }
        if let (Some(pid), Some(addr)) = (pid, line.strip_prefix('n')) {
            if let Some(port) = addr.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) {
                entries.entry(pid).or_default().insert(port);
            }
        }
    }
    Some(entries)
}

fn category(name: &str) -> Kind {
    let lower = name.to_ascii_lowercase();
    let base = lower.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    match base {
        "llama-server" | "lm studio" | "llama-box" | "lms" | "mlx_lm.server" => Kind::Ai,
        "postgres" | "postmaster" | "mysqld" | "mariadbd" | "redis-server" | "valkey-server"
        | "mongod" | "clickhouse" => Kind::Database,
        "node" | "nodejs" | "deno" | "bun" | "python" | "ruby" | "php" | "uvicorn" | "vite"
        | "java" | "go" | "httpd" | "nginx" => Kind::Dev,
        _ => Kind::Custom,
    }
}
fn listener(pid: i32, p: Process, ports: &BTreeSet<u16>) -> Item {
    let name = paths::leaf(&p.exe);
    let kind = category(&name);
    let cwd = p.cwd.as_deref().unwrap_or("");
    let digest = p.digest.as_deref().unwrap_or("");
    let identity = format!("{}\0{}\0{}\0{}\0{:?}", p.exe, p.stamp, cwd, digest, ports);
    let stable = !digest.is_empty() && !p.stamp.is_empty() && cwd.starts_with('/');
    let id = if stable {
        identity
    } else {
        format!("{}\0{}", identity, p.token)
    };
    let mut row = Item::new(
        kind,
        &name,
        p.exe.clone(),
        &id,
        p.token,
        Target::Process(pid),
    );
    row.ports = ports.iter().copied().collect();
    row.cwd = p.cwd;
    row.bytes = p.rss;
    row.ns = p.ns.map(|n| n as f64);
    row.can_control = stable
        && !p.exe.starts_with("/System/Library/")
        && !p.exe.starts_with("/usr/libexec/")
        && (!p.exe.contains(".app/Contents/") || kind == Kind::Dev)
        && !name.starts_with("com.docker.")
        && (!p.exe.starts_with("/usr/")
            || p.exe.starts_with("/usr/local/")
            || kind != Kind::Custom);
    row
}
pub(super) fn check(pid: i32, item: &Item) -> Answer<()> {
    let p = platform::process(pid, true).ok_or("无法核实进程")?;
    let ports = listeners()
        .and_then(|mut set| set.remove(&pid))
        .ok_or("未找到对应的监听服务")?;
    let fresh = listener(pid, p, &ports);
    if fresh.can_control && item.id == fresh.id && item.token == fresh.token {
        Ok(())
    } else {
        Err("服务身份已更改，请重新授权".into())
    }
}
fn app_info(path: &str, name: String, pid: Option<i32>, p: Option<&Process>) -> Application {
    Application {
        id: hash(path),
        path: path.into(),
        name,
        pid,
        token: p.map(|p| p.token.clone()),
        favorite: false,
        bytes: p.and_then(|p| p.rss),
    }
}
fn valid_app(path: &Path) -> Option<String> {
    if path.extension()?.to_str()?.to_lowercase() != "app" {
        return None;
    }
    let pick = paths::pick(path).ok()?;
    (pick.kind == model::Kind::App).then_some(pick.path)
}
pub(super) fn catalog(extra: &[(String, bool)]) -> Vec<String> {
    let mut paths = BTreeSet::new();
    let mut roots = vec![
        "/Applications".into(),
        "/System/Applications".into(),
        "/System/Applications/Utilities".into(),
        "/Applications/Utilities".into(),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(std::path::PathBuf::from(home).join("Applications"));
    }
    for root in roots {
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if let Some(app) = valid_app(&entry.path()) {
                paths.insert(app);
            }
        }
    }
    for (path, _) in extra {
        paths.insert(path.clone());
    }
    paths.into_iter().collect()
}

pub(super) struct Batch {
    pub items: Vec<Item>,
    pub apps: Vec<Application>,
    pub host: platform::Host,
    pub docker: bool,
    pub ports: bool,
    pub running: bool,
}
pub(super) fn collect(paths: &[String], custom: &HashSet<String>) -> Batch {
    let mut rows = vec![];
    let mut apps = BTreeMap::new();
    let mut pids = HashSet::new();
    let running = platform::running();
    let ports = listeners();
    for app in running.iter().flatten() {
        let Some(p) = platform::process(app.pid, false) else {
            continue;
        };
        let path = app.path.as_str();
        if p.exe.contains(".app/Contents/") && !Path::new(&p.exe).starts_with(path) {
            continue;
        }
        pids.insert(app.pid);
        apps.insert(
            path.to_string(),
            app_info(path, app.name.clone(), Some(app.pid), Some(&p)),
        );
        let ai = category(&app.name) == Kind::Ai;
        if app.resident || ai || custom.contains(path) {
            let kind = if ai {
                Kind::Ai
            } else if app.resident {
                Kind::Resident
            } else {
                Kind::Custom
            };
            let mut item = Item::new(
                kind,
                &app.name,
                path.into(),
                &format!("{path}\0{}\0{}", p.exe, p.stamp),
                p.token,
                Target::App(app.pid),
            );
            item.ns = p.ns.map(|n| n as f64);
            item.bytes = p.rss;
            item.can_control = !p.stamp.is_empty() && !path.starts_with("/System/Library/");
            item.ports = ports
                .as_ref()
                .and_then(|m| m.get(&app.pid))
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default();
            rows.push(item);
        }
    }
    for path in paths {
        apps.entry(path.clone())
            .or_insert_with(|| app_info(path, paths::leaf(path), None, None));
    }
    for (&pid, ports) in ports.iter().flatten() {
        if pids.contains(&pid) {
            continue;
        }
        if let Some(p) = platform::process(pid, true) {
            if p.exe.contains(".app/Contents/") && category(&paths::leaf(&p.exe)) == Kind::Custom {
                continue;
            }
            rows.push(listener(pid, p, ports));
        }
    }
    Batch {
        items: rows,
        apps: apps.into_values().collect(),
        host: platform::host(),
        docker: false,
        ports: ports.is_some(),
        running: running.is_some(),
    }
}
