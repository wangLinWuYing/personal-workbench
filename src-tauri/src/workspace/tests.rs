use super::{
    model::*,
    paths::{self, Pick},
    store::{Job, Outcome, Start, Store},
    Workspace,
};
use rusqlite::Connection;
use std::{fs, path::PathBuf};

pub(super) struct Temp(pub(super) PathBuf);
impl Temp {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("workbench-test-{}", id()));
        fs::create_dir(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ROOT: &str = "/example/根目录";
const EDITOR: &str = "/Applications/Example.app";
const OTHER: &str = "/Applications/Second.app";
const WEBSITE: &str = "https://example.invalid/task?q=1#item";

pub(super) fn selected(store: &mut Store) {
    for (kind, path) in [
        (Kind::Folder, ROOT),
        (Kind::App, EDITOR),
        (Kind::App, OTHER),
        (Kind::Folder, "/example/other"),
        (Kind::File, "/example/file.txt"),
    ] {
        store.choices.register(&Pick {
            kind,
            path: path.into(),
            name: "test".into(),
        });
    }
}
pub(super) fn store() -> Store {
    let mut s = Store::new(Connection::open_in_memory().unwrap()).unwrap();
    selected(&mut s);
    s
}
fn open(app: &str) -> Target {
    Target {
        app: Some(app.into()),
        ..Target::root()
    }
}
fn web(path: &str) -> Target {
    Target {
        kind: Kind::Web,
        path: path.into(),
        app: None,
    }
}
pub(super) fn draft() -> Config {
    Config {
        name: "开发".into(),
        root: ROOT.into(),
        resources: vec![Resource {
            name: "任务".into(),
            target: web(WEBSITE),
        }],
        plans: vec![
            Plan {
                id: "day".into(),
                name: "日常".into(),
                targets: vec![open(EDITOR), web(WEBSITE)],
            },
            Plan {
                id: "test".into(),
                name: "调试".into(),
                targets: vec![open(OTHER)],
            },
        ],
        pinned: Some("day".into()),
        mode: Mode::Fixed,
        next: None,
    }
}
fn start(s: &mut Store, key: &str, action: Action) -> Job {
    let rev = s.get(key).unwrap().revision;
    match s.begin(key, rev, "main", action).unwrap() {
        Start::Work(job) => job,
        other => panic!("new job expected, got {other:?}"),
    }
}
fn outcome(status: Status) -> Outcome {
    Outcome {
        status,
        message: "checked".into(),
        instance: if status == Status::Failed {
            None
        } else {
            Some("pid-birth".into())
        },
        can_confirm: status == Status::Unknown,
    }
}
fn complete(s: &mut Store, job: &Job, status: Status) -> usize {
    let t = s.next(job).unwrap().expect("expected one queued task");
    s.finish(job, &t, outcome(status)).unwrap();
    t.index
}

#[test]
fn project_round_trip_and_scoped_snapshots() {
    let tmp = Temp::new();
    let file = tmp.0.join("test.sqlite3");
    let mut s = Store::new(Connection::open(&file).unwrap()).unwrap();
    selected(&mut s);
    let key = s.save(None, 0, draft(), false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    complete(&mut s, &job, Status::Opened);
    complete(&mut s, &job, Status::Reused);
    drop(s);
    let mut s = Store::new(Connection::open(file).unwrap()).unwrap();
    assert_eq!(
        s.overview(false).unwrap().active.as_deref(),
        Some(key.as_str())
    );
    let r = s.get(&key).unwrap();
    assert_eq!(r.config, draft());
    assert_eq!(r.last.as_ref().unwrap().target, open(EDITOR));
    let json = serde_json::to_string(&r.summary(false).unwrap()).unwrap();
    for private in [ROOT, EDITOR, WEBSITE, "pid-birth", "checked"] {
        assert!(!json.contains(private));
    }
    assert!(json.contains("Example"));
    let mut config = r.config.clone();
    config.name = "改名".into();
    s.save(Some(key.clone()), r.revision, config, false)
        .unwrap();
    assert!(s.save(Some(key), 1, draft(), false).is_err());
}

#[test]
fn simultaneous_entries_join_and_never_dispatch_twice() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    for label in ["quick", "project", "main"] {
        assert!(matches!(
            s.begin(&key, 1, label, Action::Continue {}).unwrap(),
            Start::Joined
        ));
    }
    assert!(s.remove(&key, 1).is_err());
    assert!(s.save(Some(key.clone()), 1, draft(), false).is_err());
    let task = s.next(&job).unwrap().unwrap();
    assert_eq!(task.target.path, ROOT);
    assert_eq!(task.target.kind, Kind::Folder);
    assert!(!s.finish(&job, &task, outcome(Status::Opened)).unwrap());
    assert!(s.finish(&job, &task, outcome(Status::Opened)).is_err());
    assert_eq!(complete(&mut s, &job, Status::Reused), 1);
    assert!(s.next(&job).unwrap().is_none());
    assert!(matches!(
        s.begin(&key, 2, "project", Action::Continue {}).unwrap(),
        Start::Joined
    ));
}

#[test]
fn partial_failure_keeps_method_and_retry_only_reruns_failed_index() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let one = start(
        &mut s,
        &key,
        Action::Temporary {
            target: open(OTHER),
        },
    );
    complete(&mut s, &one, Status::Opened);
    assert_eq!(s.get(&key).unwrap().resume().unwrap().0, "日常");
    let plan = start(&mut s, &key, Action::Continue {});
    complete(&mut s, &plan, Status::Reused);
    complete(&mut s, &plan, Status::Failed);
    assert_eq!(s.get(&key).unwrap().follow(), open(OTHER));
    assert!(s
        .begin(
            &key,
            2,
            "main",
            Action::Retry {
                run: plan.run.clone(),
                index: 0
            }
        )
        .is_err());
    let retry = Action::Retry {
        run: plan.run,
        index: 1,
    };
    let job = start(&mut s, &key, retry.clone());
    assert_eq!(complete(&mut s, &job, Status::Opened), 1);
    assert!(s.next(&job).unwrap().is_none());
    let p = s.get(&key).unwrap();
    assert_eq!(p.follow(), open(EDITOR));
    assert_eq!(p.run.as_ref().unwrap().items[0].status, Status::Reused);
    assert!(s.begin(&key, p.revision, "main", retry).is_err());
}

#[test]
fn explicit_next_is_consumed_only_on_success_and_escapes_no_project() {
    let mut s = store();
    let mut config = draft();
    config.mode = Mode::Follow;
    config.next = Some(open(OTHER));
    let key = s.save(None, 0, config, false).unwrap();
    let mut second = draft();
    second.root = "/example/other".into();
    let other = s.save(None, 0, second, false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    complete(&mut s, &job, Status::Unknown);
    assert!(s.get(&key).unwrap().last.is_none());
    assert_eq!(
        s.get(&key).unwrap().config.next.as_ref(),
        Some(&open(OTHER))
    );
    let confirm = Action::Confirm {
        run: job.run,
        index: 0,
    };
    assert!(s.begin(&key, 1, "project", confirm.clone()).is_err());
    s.begin(&key, 1, "main", confirm).unwrap();
    let p = s.get(&key).unwrap();
    assert!(p.config.next.is_none());
    assert_eq!(p.follow(), open(OTHER));
    assert_eq!(p.config.pinned.as_deref(), Some("day"));
    assert!(s.get(&other).unwrap().last.is_none());
    for action in [Action::Reveal {}, Action::Resource { index: 0 }] {
        let job = start(&mut s, &key, action);
        complete(&mut s, &job, Status::Opened);
        assert_eq!(s.get(&key).unwrap().follow(), open(OTHER));
    }
}

#[test]
fn unknown_requires_explicit_manual_action_and_delivered_receipt_is_not_confirmation() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let job = start(&mut s, &key, Action::Resource { index: 0 });
    complete(&mut s, &job, Status::Unknown);
    assert!(s
        .begin(
            &key,
            1,
            "main",
            Action::Retry {
                run: job.run.clone(),
                index: 0
            }
        )
        .is_err());
    let manual = start(
        &mut s,
        &key,
        Action::Manual {
            run: job.run,
            index: 0,
        },
    );
    let task = s.next(&manual).unwrap().unwrap();
    assert_eq!(task.previous.as_deref(), Some("pid-birth"));
    assert!(manual.force);
    let mut not_delivered = outcome(Status::Unknown);
    not_delivered.can_confirm = false;
    s.finish(&manual, &task, not_delivered).unwrap();
    assert!(s
        .begin(
            &key,
            1,
            "main",
            Action::Confirm {
                run: manual.run,
                index: 0
            }
        )
        .is_err());
    assert!(s.get(&key).unwrap().last.is_none());
}

#[test]
fn cancel_leaves_inflight_and_finished_targets_alone() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    let t = s.next(&job).unwrap().unwrap();
    s.begin(
        &key,
        1,
        "main",
        Action::Cancel {
            run: job.run.clone(),
        },
    )
    .unwrap();
    assert!(s.finish(&job, &t, outcome(Status::Opened)).unwrap());
    assert!(s.next(&job).unwrap().is_none());
    let p = s.get(&key).unwrap();
    assert!(p.last.is_none());
    assert_eq!(p.run.as_ref().unwrap().items[1].status, Status::Cancelled);
    let retry = start(
        &mut s,
        &key,
        Action::Retry {
            run: job.run,
            index: 1,
        },
    );
    assert_eq!(complete(&mut s, &retry, Status::Opened), 1);
}

#[test]
fn interrupted_run_never_replays_after_restart() {
    let tmp = Temp::new();
    let file = tmp.0.join("test.sqlite3");
    let mut s = Store::new(Connection::open(&file).unwrap()).unwrap();
    selected(&mut s);
    let key = s.save(None, 0, draft(), false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    s.next(&job).unwrap().unwrap();
    drop(s);
    let s = Store::new(Connection::open(&file).unwrap()).unwrap();
    let p = s.get(&key).unwrap();
    let items = &p.run.as_ref().unwrap().items;
    assert_eq!(items[0].status, Status::Unknown);
    assert_eq!(items[1].status, Status::Cancelled);
    assert!(!p.busy());
    assert!(p.last.is_none());
}

#[test]
fn invalid_edits_are_atomic_and_ungranted_paths_never_launch() {
    let mut s = store();
    assert!(s
        .save(
            None,
            0,
            Config {
                root: "/unselected".into(),
                ..draft()
            },
            false
        )
        .is_err());
    let key = s.save(None, 0, draft(), false).unwrap();
    assert!(s.save(None, 0, draft(), false).is_err());
    for bad in [
        "javascript:alert(1)",
        "file:///target",
        "https://user:pass@host/path",
        "http://",
        "custom://app",
        "https://host/\nunsafe",
    ] {
        let mut config = draft();
        config.plans[1].targets.push(web(bad));
        assert!(s.save(Some(key.clone()), 1, config, false).is_err());
    }
    let mut repeated = draft();
    repeated.plans[0].targets.push(Target {
        kind: Kind::Folder,
        path: ROOT.into(),
        app: Some(EDITOR.into()),
    });
    assert!(s.save(Some(key.clone()), 1, repeated, false).is_err());
    assert!(s
        .begin(
            &key,
            1,
            "main",
            Action::Temporary {
                target: open("/private/bad.app")
            }
        )
        .is_err());
    assert!(s.begin(&key, 1, "service", Action::Continue {}).is_err());
    assert!(s
        .begin(&key, 1, "quick", Action::Resource { index: 0 })
        .is_err());
    assert_eq!(s.get(&key).unwrap().config, draft());
    assert!(s.get(&key).unwrap().run.is_none());
}

#[test]
fn removing_a_project_never_touches_a_source_and_reselects_another_project() {
    let dir = Temp::new();
    let original = dir.0.join("活动记录.txt");
    fs::write(&original, "source").unwrap();
    let picked = paths::pick(&dir.0).unwrap();
    let mut s = store();
    s.choices.register(&picked);
    let first = s.save(None, 0, draft(), false).unwrap();
    let key = s
        .save(
            None,
            0,
            Config {
                root: picked.path,
                ..draft()
            },
            false,
        )
        .unwrap();
    s.remove(&key, 1).unwrap();
    assert_eq!(
        s.overview(false).unwrap().active.as_deref(),
        Some(first.as_str())
    );
    assert_eq!(fs::read_to_string(original).unwrap(), "source");
    s.remove(&first, 1).unwrap();
    assert!(s.overview(false).unwrap().active.is_none());
}

#[test]
fn offline_and_replaced_targets_are_detected_before_dispatch() {
    let dir = Temp::new();
    let original = dir.0.join("spaces 资料.md");
    fs::write(&original, "test").unwrap();
    let mut target = Target {
        kind: Kind::File,
        path: original.to_string_lossy().into(),
        app: None,
    };
    paths::preflight(&target).unwrap();
    fs::remove_file(&original).unwrap();
    assert!(paths::preflight(&target).is_err());
    let script = dir.0.join("run.command");
    fs::write(&script, "test").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&script, &original).unwrap();
        assert!(paths::preflight(&target).is_err());
    }
    target.path = script.to_string_lossy().into();
    assert!(paths::preflight(&target).is_err());
}

#[test]
fn second_writer_is_rejected_and_ownership_is_released() {
    let dir = Temp::new();
    let store = Workspace::new(Some(&dir.0)).unwrap();
    assert!(Workspace::new(Some(&dir.0)).is_err());
    drop(store);
    Workspace::new(Some(&dir.0)).unwrap();
}

#[test]
fn current_widget_cannot_dispatch_a_stale_or_other_project() {
    let mut s = store();
    let first = s.save(None, 0, draft(), false).unwrap();
    let second = s
        .save(
            None,
            0,
            Config {
                root: "/example/other".into(),
                name: "副本".into(),
                ..draft()
            },
            false,
        )
        .unwrap();
    let view = s.current_only().unwrap();
    assert_eq!(view.projects.len(), 1);
    assert_eq!(view.projects[0].id, second);
    assert!(view.projects[0].plans.is_empty());
    assert!(view.projects[0].details.is_none());
    assert!(s.begin(&first, 1, "project", Action::Continue {}).is_err());
    assert!(s
        .begin(&second, 1, "project", Action::Plan { id: "test".into() })
        .is_err());
    s.select(&first).unwrap();
    assert!(s.begin(&first, 1, "project", Action::Continue {}).is_ok());
}

#[test]
fn pinned_and_named_invocations_of_the_same_targets_coalesce() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    let same = Action::Plan { id: "day".into() };
    assert!(matches!(
        s.begin(&key, 1, "quick", same.clone()),
        Ok(Start::Joined)
    ));
    assert!(s
        .begin(&key, 1, "quick", Action::Plan { id: "test".into() })
        .is_err());
    complete(&mut s, &job, Status::Opened);
    complete(&mut s, &job, Status::Opened);
    assert!(matches!(s.begin(&key, 2, "quick", same), Ok(Start::Joined)));
    assert_eq!(s.get(&key).unwrap().run.as_ref().unwrap().id, job.run);
}

#[test]
fn replacing_a_root_rebinds_root_targets_and_resets_old_state() {
    let mut s = store();
    let mut cfg = draft();
    let key = s.save(None, 0, cfg.clone(), false).unwrap();
    let job = start(&mut s, &key, Action::Continue {});
    complete(&mut s, &job, Status::Opened);
    complete(&mut s, &job, Status::Reused);
    cfg.root = "/example/other".into();
    s.save(Some(key.clone()), 2, cfg, false).unwrap();
    let p = s.get(&key).unwrap();
    assert!(p.last.is_none() && p.run.is_none() && p.receipts.is_empty());
    let job = start(&mut s, &key, Action::Continue {});
    let task = s.next(&job).unwrap().unwrap();
    assert_eq!(task.target.path, "/example/other");
    assert_eq!(task.target.app.as_deref(), Some(EDITOR));
}

#[test]
fn no_target_or_shell_command_can_be_supplied_by_a_quick_panel() {
    for json in [
        r#"{"type":"continue","path":"/other"}"#,
        r#"{"type":"plan","id":"day","arguments":["--shell"]}"#,
        r#"{"type":"shell","command":"test"}"#,
    ] {
        assert!(serde_json::from_str::<Action>(json).is_err());
    }
    assert!(!Action::Temporary {
        target: open(OTHER)
    }
    .allowed("quick"));
    assert!(!Action::Manual {
        run: "1".into(),
        index: 0
    }
    .allowed("quick"));
}

#[test]
fn temporary_open_does_not_consume_next_even_with_the_same_app() {
    let mut s = store();
    let cfg = Config {
        mode: Mode::Follow,
        next: Some(open(OTHER)),
        ..draft()
    };
    let key = s.save(None, 0, cfg, false).unwrap();
    let job = start(
        &mut s,
        &key,
        Action::Temporary {
            target: open(OTHER),
        },
    );
    complete(&mut s, &job, Status::Opened);
    let p = s.get(&key).unwrap();
    assert_eq!(p.config.next.as_ref(), Some(&open(OTHER)));
    let summary = p.summary(false).unwrap();
    assert_eq!(summary.run_title.as_deref(), Some("临时打开"));
    assert_eq!(summary.title, "下次指定");
    let other = start(&mut s, &key, Action::Reveal {});
    complete(&mut s, &other, Status::Opened);
    let follow = start(&mut s, &key, Action::Continue {});
    complete(&mut s, &follow, Status::Failed);
    assert!(s.get(&key).unwrap().config.next.is_some());
    let retry = start(
        &mut s,
        &key,
        Action::Retry {
            run: follow.run,
            index: 0,
        },
    );
    complete(&mut s, &retry, Status::Reused);
    assert!(s.get(&key).unwrap().config.next.is_none());
}

#[test]
fn compact_labels_distinguish_ports_but_do_not_expose_a_url_path_or_query() {
    assert_eq!(
        web("http://127.0.0.1:8080/app?test=private#fragment").label(),
        "127.0.0.1:8080"
    );
    assert_eq!(web(WEBSITE).label(), "example.invalid");
    assert_eq!(web("https://[::1]:4433/test").label(), "[::1]:4433");
}

#[test]
fn native_selection_only_authorizes_the_selected_item() {
    let dir = Temp::new();
    let document = dir.0.join("资料.txt");
    fs::write(&document, "test").unwrap();
    let mut s = store();
    let folder = paths::pick(&dir.0).unwrap();
    let file = paths::pick(&document).unwrap();
    s.choices.register(&folder);
    let mut cfg = Config {
        root: folder.path,
        ..draft()
    };
    cfg.plans[0].targets.push(Target {
        kind: Kind::File,
        path: file.path.clone(),
        app: None,
    });
    assert!(s.save(None, 0, cfg.clone(), false).is_err());
    s.choices.register(&file);
    let key = s.save(None, 0, cfg.clone(), false).unwrap();
    cfg.plans[0].targets[2].kind = Kind::App;
    assert!(s.save(Some(key), 1, cfg, false).is_err());
}

#[test]
fn no_second_item_can_start_until_the_current_item_finishes() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let action = serde_json::from_str::<Action>(r#"{"type":"continue"}"#).unwrap();
    let job = start(&mut s, &key, action);
    let first = s.next(&job).unwrap().unwrap();
    assert!(s.next(&job).unwrap().is_none());
    assert!(!s.finish(&job, &first, outcome(Status::Opened)).unwrap());
    assert_eq!(complete(&mut s, &job, Status::Opened), 1);
}

#[test]
fn same_location_can_be_a_project_and_a_file_across_saved_plans() {
    let tmp = Temp::new();
    let file = tmp.0.join("test.sqlite3");
    let mut s = Store::new(Connection::open(&file).unwrap()).unwrap();
    selected(&mut s);
    let mut cfg = draft();
    let target = Target {
        kind: Kind::Project,
        path: "/example/file.txt".into(),
        app: Some(EDITOR.into()),
    };
    cfg.plans[0].targets = vec![target.clone()];
    cfg.plans[1].targets = vec![Target {
        kind: Kind::File,
        app: Some(OTHER.into()),
        ..target
    }];
    let key = s.save(None, 0, cfg.clone(), false).unwrap();
    drop(s);
    let mut s = Store::new(Connection::open(file).unwrap()).unwrap();
    cfg.name = "切换编辑器".into();
    s.save(Some(key.clone()), 1, cfg.clone(), false).unwrap();
    assert_eq!(s.get(&key).unwrap().config, cfg);
}

#[test]
fn shortcut_can_only_launch_saved_apps_and_preserves_project_memory() {
    let mut s = store();
    let key = s.save(None, 0, draft(), false).unwrap();
    let rev = s.get(&key).unwrap().revision;
    assert!(s
        .begin(&key, rev, "quick", Action::Application { index: 2 })
        .is_err());
    assert!(s.current_only().unwrap().projects[0]
        .applications
        .is_empty());
    let Start::Work(job) = s
        .begin(&key, rev, "quick", Action::Application { index: 1 })
        .unwrap()
    else {
        panic!("expected a queued application")
    };
    let task = s.next(&job).unwrap().unwrap();
    assert_eq!(task.target.path, OTHER);
    assert_eq!(task.target.kind, Kind::App);
    s.finish(&job, &task, outcome(Status::Opened)).unwrap();
    assert!(s.get(&key).unwrap().last.is_none());
}
#[test]
fn restart_resumes_each_project_from_its_own_entry_and_plan() {
    let dir = Temp::new();
    let ws = Workspace::new(Some(&dir.0)).unwrap();
    let mut s = ws.store().unwrap();
    selected(&mut s);
    let dev = s.save(None, 0, draft(), false).unwrap();
    let mut design = draft();
    design.name = "设计".into();
    design.root = "/example/other".into();
    design.pinned = Some("test".into());
    let art = s.save(None, 0, design, false).unwrap();
    for key in [&dev, &art] {
        let job = start(&mut s, key, Action::Continue {});
        while let Some(task) = s.next(&job).unwrap() {
            s.finish(&job, &task, outcome(Status::Opened)).unwrap();
        }
    }
    drop(s);
    drop(ws);

    let ws = Workspace::new(Some(&dir.0)).unwrap();
    let mut s = ws.store().unwrap();
    for (key, entry, root, app) in [
        (&art, "project", "/example/other", OTHER),
        (&dev, "quick", ROOT, EDITOR),
    ] {
        let record = s.get(key).unwrap();
        assert_eq!(record.last.as_ref().unwrap().target, open(app));
        let rev = record.revision;
        let Start::Work(job) = s.begin(key, rev, entry, Action::Continue {}).unwrap() else {
            panic!("expected a new launch");
        };
        let task = s.next(&job).unwrap().unwrap();
        assert_eq!(task.target.path, root);
        assert_eq!(task.target.app.as_deref(), Some(app));
        s.finish(&job, &task, outcome(Status::Reused)).unwrap();
        while let Some(task) = s.next(&job).unwrap() {
            s.finish(&job, &task, outcome(Status::Opened)).unwrap();
        }
    }
}
#[cfg(unix)]
#[test]
fn inherited_descriptor_does_not_delay_reopening_workspace() {
    let dir = Temp::new();
    let ws = Workspace::new(Some(&dir.0)).unwrap();
    // Simulate the duplicate descriptor held between fork and exec.
    let inherited = ws._lock.as_ref().unwrap().0.try_clone().unwrap();
    assert!(Workspace::new(Some(&dir.0)).is_err());
    drop(ws);
    let reopened = Workspace::new(Some(&dir.0)).unwrap();
    drop(inherited);
    assert!(Workspace::new(Some(&dir.0)).is_err());
    drop(reopened);
}
#[test]
fn previous_selection_survives_restart_and_is_only_visible_in_main() {
    let dir = Temp::new();
    let file = dir.0.join("pair.sqlite3");
    let mut s = Store::new(Connection::open(&file).unwrap()).unwrap();
    selected(&mut s);
    let a = s.save(None, 0, draft(), false).unwrap();
    assert_eq!(s.previous().unwrap(), None);
    let b = s
        .save(
            None,
            0,
            Config {
                root: "/example/other".into(),
                ..draft()
            },
            false,
        )
        .unwrap();
    assert_eq!(s.previous().unwrap().as_ref(), Some(&a));
    s.select(&a).unwrap();
    s.select(&a).unwrap();
    assert!(s.select("deleted").is_err());
    assert!(s.current_only().unwrap().previous.is_none());
    assert!(s.overview(false).unwrap().previous.is_none());
    drop(s);
    let mut s = Store::new(Connection::open(file).unwrap()).unwrap();
    assert_eq!(s.overview(true).unwrap().previous.as_ref(), Some(&b));
    let job = start(&mut s, &b, Action::Continue {});
    assert_eq!(s.previous().unwrap().as_ref(), Some(&a));
    s.select(&a).unwrap();
    complete(&mut s, &job, Status::Opened);
    complete(&mut s, &job, Status::Opened);
    assert_eq!(s.overview(true).unwrap().active.as_ref(), Some(&a));
    assert_eq!(s.previous().unwrap().as_ref(), Some(&b));
    s.remove(&b, s.get(&b).unwrap().revision).unwrap();
    assert_eq!(s.previous().unwrap(), None);
    assert_eq!(s.overview(true).unwrap().active.as_ref(), Some(&a));
}

#[test]
fn migration_preserves_selected_project_and_removal_returns_to_previous() {
    let dir = Temp::new();
    let file = dir.0.join("workspace.sqlite3");
    let mut s = Store::new(Connection::open(&file).unwrap()).unwrap();
    selected(&mut s);
    let a = s.save(None, 0, draft(), false).unwrap();
    s.db.execute_batch("ALTER TABLE current_project DROP COLUMN previous; PRAGMA user_version=6;")
        .unwrap();
    drop(s);
    let ws = Workspace::new(Some(&dir.0)).unwrap();
    assert!(ws.backup_notice().is_some());
    let mut s = ws.store().unwrap();
    assert_eq!(s.overview(true).unwrap().active.as_ref(), Some(&a));
    assert!(s.previous().unwrap().is_none());
    selected(&mut s);
    let b = s
        .save(
            None,
            0,
            Config {
                root: "/example/other".into(),
                ..draft()
            },
            false,
        )
        .unwrap();
    let third = Temp::new();
    let picked = paths::pick(&third.0).unwrap();
    s.choices.register(&picked);
    let c = s
        .save(
            None,
            0,
            Config {
                root: picked.path,
                ..draft()
            },
            false,
        )
        .unwrap();
    s.select(&a).unwrap();
    s.select(&b).unwrap();
    s.remove(&b, 1).unwrap();
    assert_eq!(s.overview(true).unwrap().active.as_ref(), Some(&a));
    assert!(s.previous().unwrap().is_none());
    assert!(s.get(&c).is_ok());
}
#[test]
fn simultaneous_switches_and_late_launch_results_keep_the_pair_consistent_on_disk() {
    use std::{sync::Barrier, thread, time::Instant};
    let tmp = Temp::new();
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    let mut s = ws.store().unwrap();
    selected(&mut s);
    let a = s.save(None, 0, draft(), false).unwrap();
    let b = s
        .save(
            None,
            0,
            Config {
                root: "/example/other".into(),
                name: "B".into(),
                ..draft()
            },
            false,
        )
        .unwrap();
    let job = start(&mut s, &a, Action::Continue {});
    drop(s);
    let barrier = Barrier::new(8);
    let started = Instant::now();
    thread::scope(|scope| {
        for n in 0..8 {
            let (ws, barrier, a, b) = (&ws, &barrier, &a, &b);
            scope.spawn(move || {
                barrier.wait();
                for i in 0..100 {
                    let (key, previous) = if (i + n) % 2 == 0 { (a, b) } else { (b, a) };
                    let mut s = ws.store().unwrap();
                    s.select(key).unwrap();
                    assert_eq!(s.current_only().unwrap().active.as_ref(), Some(key));
                    assert_eq!(s.previous().unwrap().as_ref(), Some(previous));
                    assert!(s.ensure_current("project", previous, false).is_err());
                }
            });
        }
    });
    eprintln!("8 x 100 SQLite selections {:?}", started.elapsed());
    let mut s = ws.store().unwrap();
    s.select(&b).unwrap();
    complete(&mut s, &job, Status::Opened);
    complete(&mut s, &job, Status::Reused);
    drop(s);
    drop(ws);
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    let s = ws.store().unwrap();
    assert_eq!(s.current_only().unwrap().active, Some(b.clone()));
    assert_eq!(s.previous().unwrap(), Some(a.clone()));
    assert!(s.get(&b).unwrap().run.is_none());
    assert_eq!(
        s.get(&a).unwrap().last.as_ref().unwrap().target,
        open(EDITOR)
    );
}

#[test]
fn stale_default_panel_result_cannot_continue_or_reselect_the_previous_project() {
    let mut s = store();
    let a = s.save(None, 0, draft(), false).unwrap();
    let b = s
        .save(
            None,
            0,
            Config {
                root: "/example/other".into(),
                ..draft()
            },
            false,
        )
        .unwrap();
    s.select(&a).unwrap();
    let cached = s.overview(false).unwrap().active.unwrap();
    s.select(&b).unwrap();
    assert!(s.ensure_current("quick", &cached, true).is_err());
    assert!(s.ensure_current("quick", &b, true).is_ok());
    assert!(s.ensure_current("project", &cached, false).is_err());
    assert!(s.get(&a).unwrap().run.is_none());
    assert_eq!(s.current_only().unwrap().active, Some(b));
    // Explicit selection by searching or using arrows still permits A.
    s.ensure_current("quick", &cached, false).unwrap();
    assert!(matches!(
        s.begin(&cached, 1, "quick", Action::Continue {}),
        Ok(Start::Work(_))
    ));
}
#[test]
fn renamed_follow_project_keeps_its_method_but_recreated_root_inherits_no_receipts() {
    let tmp = Temp::new();
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    let mut s = ws.store().unwrap();
    selected(&mut s);
    let mut follow = Config {
        mode: Mode::Follow,
        ..draft()
    };
    let a = s.save(None, 0, follow.clone(), false).unwrap();
    let b = s
        .save(
            None,
            0,
            Config {
                root: "/example/other".into(),
                ..follow.clone()
            },
            false,
        )
        .unwrap();
    for (project, plan) in [(&a, "day"), (&b, "test")] {
        let job = start(&mut s, project, Action::Plan { id: plan.into() });
        while let Some(task) = s.next(&job).unwrap() {
            s.finish(&job, &task, outcome(Status::Opened)).unwrap();
        }
    }
    follow.name = "新名称".into();
    let revision = s.get(&a).unwrap().revision;
    s.save(Some(a.clone()), revision, follow.clone(), false)
        .unwrap();
    drop(s);
    drop(ws);
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    let mut s = ws.store().unwrap();
    let renamed = s.get(&a).unwrap();
    assert_eq!(renamed.resume().unwrap().1, vec![open(EDITOR)]);
    assert!(!renamed.receipts.is_empty());
    let revision = renamed.revision;
    s.remove(&a, revision).unwrap();
    selected(&mut s);
    let new_id = s.save(None, 0, follow, false).unwrap();
    drop(s);
    drop(ws);
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    let s = ws.store().unwrap();
    let fresh = s.get(&new_id).unwrap();
    assert_eq!(fresh.resume().unwrap().1, vec![Target::root()]);
    assert!(fresh.run.is_none() && fresh.last.is_none() && fresh.receipts.is_empty());
    assert_eq!(s.get(&b).unwrap().resume().unwrap().1, vec![open(OTHER)]);
    assert_eq!(s.previous().unwrap(), Some(b.clone()));
    let owners: Vec<String> =
        s.db.prepare("SELECT DISTINCT project FROM memory_entries WHERE kind='action'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
    assert_eq!(owners, vec![b]);
}

#[test]
fn inbound_project_selection_never_guesses_a_duplicate_name_or_ignores_an_id() {
    let ws = Workspace::new(None).unwrap();
    selected(&mut ws.store().unwrap());
    let a = ws.store().unwrap().save(None, 0, draft(), false).unwrap();
    let mut second = draft();
    second.root = "/example/other".into();
    let b = ws.store().unwrap().save(None, 0, second, false).unwrap();
    assert!(ws.select_matching_project(None, Some("开发")).is_none());
    assert!(ws
        .select_matching_project(Some("deleted"), Some("开发"))
        .is_none());
    assert_eq!(ws.active_project_id(), Some(b));
    assert_eq!(
        ws.select_matching_project(Some(&a), Some("开发"))
            .unwrap()
            .0,
        a
    );
}
