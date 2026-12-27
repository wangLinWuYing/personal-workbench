use super::*;

fn row(kind: Kind, id: &str, token: &str) -> Item {
    let mut row = Item::new(
        kind,
        "test",
        "local".into(),
        id,
        token.into(),
        Target::Process(99),
    );
    row.ports = vec![8000];
    row
}
fn batch(items: Vec<Item>) -> scan::Batch {
    scan::Batch {
        items,
        apps: vec![],
        host: platform::Host::default(),
        ports: true,
        docker: true,
        running: true,
    }
}
#[test]
fn changed_port_owner_or_instance_never_inherits_a_session() {
    let mut m = Monitor::default();
    let item = row(Kind::Dev, "a", "first");
    let id = item.id.clone();
    m.temporary.insert(id.clone(), item.token.clone());
    m.ingest(batch(vec![item.clone()]), 5, &HashSet::new());
    assert_eq!(m.view.items[0].grant, Some("once"));
    let next = row(Kind::Dev, "a", "second");
    m.ingest(batch(vec![next.clone()]), 10, &HashSet::new());
    assert!(m.view.items[0].grant.is_none());
    assert!(m.check(&id, &item.revision).is_err());
    let saved = HashSet::from([id.clone()]);
    m.ingest(batch(vec![next.clone()]), 15, &saved);
    assert_eq!(m.view.items[0].grant, Some("always"));
    let replacement = row(Kind::Dev, "b", "third");
    for now in [20, 25] {
        m.ingest(batch(vec![replacement.clone()]), now, &saved);
        assert!(m
            .view
            .items
            .iter()
            .find(|r| r.live)
            .unwrap()
            .grant
            .is_none());
        assert_eq!(m.view.items[0].alerts, vec!["服务意外退出", "端口已被占用"]);
    }
    m.ingest(batch(vec![next, replacement]), 30, &saved);
    assert!(m.view.items.iter().all(|i| i.alerts.is_empty()));
}
#[test]
fn unavailable_sources_and_user_stops_do_not_raise_exit_alerts() {
    let mut m = Monitor::default();
    let item = row(Kind::Ai, "a", "instance");
    let empty = HashSet::new();
    m.ingest(batch(vec![item.clone()]), 5, &empty);
    let mut failed = batch(vec![]);
    failed.ports = false;
    m.ingest(failed, 10, &empty);
    assert_eq!(m.view.items[0].alerts, vec!["状态不可用"]);
    assert!(m.check(&item.id, &item.revision).is_err());
    m.ingest(batch(vec![]), 15, &empty);
    assert_eq!(m.view.items[0].alerts, vec!["本地 AI 不可用"]);
    m.ingest(batch(vec![item.clone()]), 20, &empty);
    m.intentional.insert(item.id, (item.token, 21));
    m.ingest(batch(vec![]), 25, &empty);
    assert!(m.view.items.is_empty());
}
#[test]
fn shared_listeners_are_read_only_and_unknown_ipc_fields_rejected() {
    let a = row(Kind::Dev, "a", "one");
    let b = row(Kind::Dev, "a", "two");
    let mut m = Monitor::default();
    m.ingest(batch(vec![a.clone(), b]), 1, &HashSet::from([a.id]));
    assert!(m
        .view
        .items
        .iter()
        .all(|x| !x.can_control && x.grant.is_none()));
    assert!(serde_json::from_str::<Change>(
        r#"{"type":"operate","action":"stop","pid":123,"id":"a","revision":"1"}"#
    )
    .is_err());
}
#[test]
fn all_service_classes_require_grants() {
    for kind in [
        Kind::Ai,
        Kind::Dev,
        Kind::Database,
        Kind::Custom,
        Kind::Docker,
        Kind::Resident,
    ] {
        let mut m = Monitor::default();
        let item = row(kind, "a", "one");
        m.ingest(batch(vec![item.clone()]), 3, &HashSet::new());
        assert!(m
            .control(&item.id, &item.revision, Operation::Stop, 5)
            .is_err());
    }
}
#[cfg(target_os = "macos")]
#[test]
fn real_listener_can_be_granted_revoked_and_stopped_without_touching_other_instances() {
    use std::process::{Child, Command, Stdio};
    struct Worker(Child);
    impl Drop for Worker {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let ws = Workspace::new(None).unwrap();
    let center = Center::new(&ws).unwrap();
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    drop(socket);
    let tmp = crate::workspace::tests::Temp::new();
    let launch = || {
        let mut child = Worker(
            Command::new("/usr/bin/python3")
                .args([
                    "-m",
                    "http.server",
                    &port.to_string(),
                    "--bind",
                    "127.0.0.1",
                ])
                .current_dir(&tmp.0)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        for _ in 0..60 {
            assert!(child.0.try_wait().unwrap().is_none());
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        child
    };
    let find = |center: &Center, pid: u32| {
        center.poll(&ws).unwrap();
        center
            .monitor
            .lock()
            .unwrap()
            .view
            .items
            .iter()
            .find(|r| {
                matches!(r.target,Target::Process(p) if p==pid as i32)
                    && r.ports.contains(&port)
                    && r.live
            })
            .unwrap()
            .clone()
    };
    let mut worker = launch();
    let item = find(&center, worker.0.id());
    assert_eq!(item.kind, Kind::Dev);
    let grant = |i: &Item, always: bool| Change::Grant {
        id: i.id.clone(),
        revision: i.revision.clone(),
        always,
    };
    let stop = |i: &Item| Change::Operate {
        id: i.id.clone(),
        revision: i.revision.clone(),
        action: Operation::Stop,
    };
    center.change(&ws, grant(&item, false)).unwrap();
    drop(worker);
    worker = launch();
    let item = find(&center, worker.0.id());
    assert_eq!(item.grant, None);
    center.change(&ws, grant(&item, true)).unwrap();
    drop(worker);
    worker = launch();
    let center = Center::new(&ws).unwrap();
    let next = find(&center, worker.0.id());
    assert_eq!(next.grant, Some("always"));
    assert!(center.change(&ws, stop(&item)).is_err());
    center
        .change(
            &ws,
            Change::Revoke {
                id: next.id.clone(),
            },
        )
        .unwrap();
    assert!(center.change(&ws, stop(&next)).is_err());
    assert!(worker.0.try_wait().unwrap().is_none());
    center.change(&ws, grant(&next, false)).unwrap();
    center.change(&ws, stop(&next)).unwrap();
    for _ in 0..40 {
        if worker.0.try_wait().unwrap().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("test server still running");
}
#[test]
fn favorites_and_unavailable_grants_reopen_and_can_be_removed() {
    let dir = crate::workspace::tests::Temp::new();
    let bundle = dir.0.join("M3.app");
    std::fs::create_dir_all(bundle.join("Contents")).unwrap();
    std::fs::write(bundle.join("Contents/Info.plist"), b"fixture").unwrap();
    let pick = paths::pick(&bundle).unwrap();
    let id = hash(&pick.path);
    {
        let ws = Workspace::new(Some(&dir.0)).unwrap();
        let center = Center::new(&ws).unwrap();
        let add = || Change::Add {
            path: pick.path.clone(),
            custom: true,
        };
        assert!(center.change(&ws, add()).is_err());
        ws.store().unwrap().choices.register(&pick);
        center.change(&ws, add()).unwrap();
        ws.store()
            .unwrap()
            .db
            .execute(
                "INSERT INTO center_grants(id,name) VALUES('offline','fixture')",
                [],
            )
            .unwrap();
    }
    let ws = Workspace::new(Some(&dir.0)).unwrap();
    let center = Center::new(&ws).unwrap();
    center.poll(&ws).unwrap();
    assert!(center
        .monitor
        .lock()
        .unwrap()
        .apps
        .iter()
        .any(|app| app.id == id && app.favorite));
    center
        .change(
            &ws,
            Change::Revoke {
                id: "offline".into(),
            },
        )
        .unwrap();
    center
        .change(
            &ws,
            Change::Favorite {
                id: id.clone(),
                on: false,
            },
        )
        .unwrap();
    center.change(&ws, Change::RemoveCustom { id }).unwrap();
    for table in ["center_grants", "center_apps"] {
        let n: i64 = ws
            .store()
            .unwrap()
            .db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}

#[test]
fn dashboard_folds_memory_alerts_and_clears_on_recovery() {
    let mut m = Monitor::default();
    let mut item = row(Kind::Database, "db", "instance");
    for t in (0..=80).step_by(5) {
        item.bytes = Some(if t < 80 { 3 << 30 } else { 10 });
        let mut update = batch(vec![item.clone()]);
        update.host.capacity = Some(8 << 30);
        update.host.used = Some(if t < 80 { 8 << 30 } else { 10 });
        m.ingest(update, t, &HashSet::new());
        let high = (60..80).contains(&t);
        assert_eq!(m.view.pressure, high);
        assert_eq!(m.view.items[0].alerts.len(), usize::from(high));
    }
}

#[test]
fn older_docker_scan_cannot_overwrite_newer_observation() {
    let mut cache = docker::Cache::default();
    let old = std::time::Instant::now() - std::time::Duration::from_secs(1);
    cache.replace(
        std::time::Instant::now(),
        Some(vec![row(Kind::Docker, "container", "new")]),
    );
    cache.replace(old, None);
    assert_eq!(cache.current().unwrap()[0].token, "new");
}
