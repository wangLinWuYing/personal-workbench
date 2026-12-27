// Only a local Unix socket. Never inherit the user's remote Docker context.
use super::*;
use serde_json::Value;
use std::{process::Command, time::Instant};

#[derive(Default)]
pub(super) struct Cache {
    started: Option<Instant>,
    items: Option<Vec<Item>>,
}
impl Cache {
    pub(super) fn replace(&mut self, started: Instant, items: Option<Vec<Item>>) {
        if self.started.is_none_or(|t| t <= started) {
            self.started = Some(started);
            self.items = items;
        }
    }
    pub(super) fn current(&self) -> Option<&[Item]> {
        if self.started?.elapsed().as_secs() > 20 {
            return None;
        }
        self.items.as_deref()
    }
}
fn socket() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    [
        home.join(".docker/run/docker.sock"),
        "/var/run/docker.sock".into(),
    ]
    .into_iter()
    .find(|p| p.exists())
}
fn call(method: &str, route: &str) -> Answer<Vec<u8>> {
    let socket = socket().ok_or("未连接本机 Docker")?;
    let out = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-sf",
            "--noproxy",
            "*",
            "--max-time",
            if method == "GET" { "3" } else { "16" },
            "--max-filesize",
            "16777216",
            "--unix-socket",
        ])
        .arg(socket)
        .args(["-X", method])
        .arg(format!("http://localhost{route}"))
        .output()
        .map_err(error)?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err("本机 Docker 无响应或拒绝请求，请核对容器状态".into())
    }
}
fn get(route: &str) -> Option<Value> {
    serde_json::from_slice(&call("GET", route).ok()?).ok()
}
fn valid(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
fn inspect(id: &str) -> Option<(String, bool)> {
    if !valid(id) {
        return None;
    }
    let info = get(&format!("/containers/{id}/json"))?;
    if info["Id"].as_str()? != id {
        return None;
    }
    let state = &info["State"];
    let status = state["Status"].as_str()?;
    if !matches!(status, "running" | "exited" | "created") {
        return None;
    }
    Some((
        format!("{}:{}", state["StartedAt"].as_str()?, status),
        status == "running",
    ))
}
fn usage(id: &str) -> (Option<f64>, Option<u64>) {
    let Some(v) = get(&format!(
        "/containers/{id}/stats?stream=false&one-shot=true"
    )) else {
        return (None, None);
    };
    let time = v["cpu_stats"]["cpu_usage"]["total_usage"]
        .as_u64()
        .map(|n| n as f64);
    (time, v["memory_stats"]["usage"].as_u64())
}
pub(super) fn list() -> Option<Vec<Item>> {
    let json = get("/containers/json?all=1")?;
    let mut rows = vec![];
    for c in json.as_array()? {
        let id = c["Id"].as_str()?;
        if !valid(id) {
            continue;
        }
        let state = c["State"].as_str()?;
        let (token, live) = if matches!(state, "running" | "exited" | "created") {
            inspect(id)?
        } else {
            (state.into(), false)
        };
        let ports = c["Ports"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| u16::try_from(p["PublicPort"].as_u64()?).ok())
            .collect::<BTreeSet<_>>();
        let name = c["Names"][0]
            .as_str()
            .unwrap_or(&id[..12])
            .trim_start_matches('/');
        let mut item = Item::new(
            Kind::Docker,
            name,
            format!("{} · {}", &id[..12], state),
            id,
            token,
            Target::Docker(id.into()),
        );
        item.ports = ports.into_iter().collect();
        item.live = live;
        item.can_control = matches!(state, "running" | "exited" | "created");
        if live {
            let (ns, bytes) = usage(id);
            item.ns = ns;
            item.bytes = bytes;
        }
        rows.push(item);
    }
    Some(rows)
}
pub(super) fn control(id: &str, token: &str, start: bool) -> Answer<()> {
    let (actual, live) = inspect(id).ok_or("容器不可用")?;
    if actual != token || live == start {
        return Err("容器状态已变更，请重新确认".into());
    }
    let action = if start { "start" } else { "stop?t=10" };
    call("POST", &format!("/containers/{id}/{action}")).map(|_| ())
}
