use super::*;
use crate::workspace::{
    model::{Action, Config, Kind},
    paths::{self, Pick},
    store::{Outcome, Start},
    tests::{draft, store, Temp},
};
use std::{fs, path::Path};
pub(super) fn add(ws: &Workspace, root: &Path) -> String {
    let mut db = ws.store().unwrap();
    let picked = paths::pick(root).unwrap();
    let config = Config {
        root: picked.path.clone(),
        resources: vec![],
        plans: vec![],
        pinned: None,
        mode: crate::workspace::model::Mode::Follow,
        ..draft()
    };
    db.choices.register(&picked);
    db.save(None, 0, config, false).unwrap()
}
fn all() -> Query {
    serde_json::from_str("{}").unwrap()
}
fn rows(ws: &Workspace) -> Vec<Row> {
    ws.store().unwrap().timeline(all()).unwrap().items
}
fn note(project: &str) -> Edit {
    Edit::Note {
        ticket: false,
        project: project.to_owned(),
        title: "待办".into(),
        detail: "整理会议记录".into(),
    }
}
fn scan(ws: &Workspace, id: &str, path: &Path, catchup: bool) -> usize {
    scan::reconcile(ws, id, path, None, catchup, true).unwrap()
}

#[test]
fn baseline_live_restart_catchup_and_deletions_are_idempotent() {
    let tmp = Temp::new();
    let root = tmp.0.join("设计");
    fs::create_dir(&root).unwrap();
    let one = root.join("草稿.txt");
    let two = root.join("附件.png");
    fs::write(&one, "before").unwrap();
    fs::write(&two, "private document body").unwrap();
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    let id = add(&ws, &root);
    assert_eq!(scan(&ws, &id, &root, true), 0);
    fs::write(&one, "new content").unwrap();
    assert_eq!(scan(&ws, &id, &root, false), 1);
    assert_eq!(scan(&ws, &id, &root, false), 0);
    ws.store().unwrap().edit_memory(note(&id)).unwrap();
    drop(ws);
    fs::remove_file(two).unwrap();
    let ws = Workspace::new(Some(&tmp.0)).unwrap();
    assert_eq!(scan(&ws, &id, &root, true), 1);
    assert_eq!(scan(&ws, &id, &root, true), 0);
    let entries = rows(&ws);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].source, "catchup");
    assert!(entries[0].occurred.is_none() && entries[0].since.is_some());
    assert_eq!(entries[1].detail, "整理会议记录");
    assert_eq!(entries[2].source, "live");
    assert!(ws.store().unwrap().get(&id).unwrap().last.is_none());
    let output = serde_json::to_string(&entries).unwrap();
    for secret in [
        "private document body",
        "new content",
        root.to_str().unwrap(),
    ] {
        assert!(!output.contains(secret));
    }
}

#[test]
fn offline_or_incomplete_directory_never_turns_into_deletions() {
    let tmp = Temp::new();
    let ws = Workspace::new(None).unwrap();
    let dir = tmp.0.join("A");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("file"), "sample").unwrap();
    let id = add(&ws, &dir);
    scan(&ws, &id, &dir, true);
    let away = tmp.0.join("B");
    fs::rename(&dir, &away).unwrap();
    assert!(scan::reconcile(&ws, &id, &dir, None, false, false).is_err());
    assert!(rows(&ws).is_empty());
    fs::write(away.join("new"), "offline").unwrap();
    fs::rename(&away, &dir).unwrap();
    assert_eq!(scan(&ws, &id, &dir, false), 1);
    assert_eq!(rows(&ws)[0].source, "catchup");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(tmp.0.join("B"), dir.join("shortcut")).unwrap();
        fs::rename(dir.join("new"), dir.join("renamed")).unwrap();
        assert_eq!(scan(&ws, &id, &dir, false), 1);
        assert_eq!(rows(&ws)[0].title, "移动或重命名");
    }
}

#[test]
fn git_cursor_ignores_preexisting_history_private_metadata_and_build_noise() {
    let tmp = Temp::new();
    let root = &tmp.0;
    let ws = Workspace::new(None).unwrap();
    let project = add(&ws, root);
    let logs = root.join(".git/logs");
    fs::create_dir_all(&logs).unwrap();
    let line = |c: char| {
        format!(
            "{} {} Person <private@example.invalid> {} +0800\tcommit: 提交 {c}\n",
            "0".repeat(40),
            c.to_string().repeat(40),
            now()
        )
    };
    fs::write(logs.join("HEAD"), line('a')).unwrap();
    assert_eq!(scan(&ws, &project, root, true), 0);
    fs::create_dir(root.join("node_modules")).unwrap();
    fs::write(root.join("node_modules/input"), "").unwrap();
    fs::write(root.join(".env"), "secret").unwrap();
    fs::write(logs.join("HEAD"), line('a') + &line('b') + &line('c')).unwrap();
    assert_eq!(scan(&ws, &project, root, true), 2);
    assert_eq!(scan(&ws, &project, root, true), 0);
    let entries = rows(&ws);
    assert!(entries
        .iter()
        .all(|r| r.kind == "git" && !r.detail.contains("private")));
    assert_eq!(entries[0].detail, "cccccccc · 提交 c");
    fs::write(logs.join("HEAD"), line('a')).unwrap();
    assert_eq!(scan(&ws, &project, root, true), 0);
}

#[test]
fn edits_todos_filters_archival_and_delete_are_project_scoped() {
    let tmp = Temp::new();
    let ws = Workspace::new(None).unwrap();
    let ids = ["one", "two"].map(|name| {
        let path = tmp.0.join(name);
        fs::create_dir(&path).unwrap();
        let key = add(&ws, &path);
        ws.store().unwrap().edit_memory(note(&key)).unwrap();
        key
    });
    let mut db = ws.store().unwrap();
    let query = || Query {
        project: Some(ids[0].clone()),
        search: Some("会议".into()),
        kind: Some("note".into()),
        ..all()
    };
    let mut view = db.timeline(query()).unwrap();
    assert_eq!(view.total, 1);
    let row = view.items.pop().unwrap();
    let toggle = || Edit::Toggle {
        id: row.id.clone(),
        revision: 1,
    };
    db.edit_memory(toggle()).unwrap();
    assert!(db.edit_memory(toggle()).is_err());
    assert!(db.timeline(query()).unwrap().items[0].done);
    db.edit_memory(Edit::Update {
        id: row.id.clone(),
        revision: 2,
        title: "决定".into(),
        detail: "周五上线".into(),
    })
    .unwrap();
    assert_eq!(db.timeline(query()).unwrap().total, 0);
    db.remove(&ids[0], 1).unwrap();
    assert!(db.timeline(query()).is_err());
    let archived = db
        .timeline(all())
        .unwrap()
        .items
        .into_iter()
        .find(|r| r.id == row.id)
        .unwrap();
    assert!(archived.project.is_none() && archived.archived.is_some() && !archived.done);
    assert_eq!(archived.detail, "周五上线");
    db.edit_memory(Edit::Delete {
        id: row.id,
        revision: archived.revision,
    })
    .unwrap();
    assert_eq!(db.timeline(all()).unwrap().total, 1);
}

#[test]
fn ninety_day_cutoff_preserves_notes_reports_and_files() {
    let tmp = Temp::new();
    let ws = Workspace::new(None).unwrap();
    let file = tmp.0.join("设计稿");
    fs::write(&file, "source").unwrap();
    let key = add(&ws, &tmp.0);
    let db = ws.store().unwrap();
    let at = now();
    db.edit_memory(note(&key)).unwrap();
    db.db
        .execute("UPDATE memory_entries SET observed=1", [])
        .unwrap();
    for observed in [at - KEEP - 1, at - KEEP, at] {
        Entry {
            kind: "file",
            source: "live",
            title: "新增文件",
            detail: "设计稿",
            observed,
            occurred: None,
            since: None,
        }
        .insert(&db.db, &key)
        .unwrap();
    }
    db.db.execute_batch("CREATE TABLE sample_report(body TEXT,source TEXT REFERENCES memory_entries(id) ON DELETE SET NULL);
        INSERT INTO sample_report SELECT '周报正文',id FROM memory_entries WHERE kind='file' ORDER BY observed LIMIT 1;").unwrap();
    assert_eq!(expire(&db.db, at).unwrap(), 1);
    let count: i64 = db
        .db
        .query_row("SELECT count(*) FROM memory_entries", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 3);
    let kept: bool = db
        .db
        .query_row(
            "SELECT source IS NULL AND body='周报正文' FROM sample_report",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(kept);
    assert_eq!(fs::read_to_string(file).unwrap(), "source");
}
#[test]
fn recording_only_the_finished_launch_does_not_store_url_arguments() {
    let mut s = store();
    let id = s.save(None, 0, draft(), false).unwrap();
    let Start::Work(job) = s.begin(&id, 1, "quick", Action::Continue {}).unwrap() else {
        panic!()
    };
    assert!(matches!(
        s.begin(&id, 1, "quick", Action::Continue {}).unwrap(),
        Start::Joined
    ));
    for _ in 0..2 {
        let task = s.next(&job).unwrap().unwrap();
        s.finish(
            &job,
            &task,
            Outcome {
                status: Status::Opened,
                message: "not stored".into(),
                instance: None,
                can_confirm: false,
            },
        )
        .unwrap();
    }
    let view = s.timeline(all()).unwrap();
    assert_eq!(view.total, 1);
    assert_eq!(view.items[0].source, "quick");
    assert!(!view.items[0].detail.contains("?q="));
}
#[test]
fn changing_project_root_resets_snapshot_and_drops_late_results() {
    let tmp = Temp::new();
    let ws = Workspace::new(None).unwrap();
    let [a, b] = ["first", "second"].map(|name| {
        let dir = tmp.0.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(name), "file").unwrap();
        dir
    });
    let key = add(&ws, &a);
    scan(&ws, &key, &a, true);
    {
        let mut db = ws.store().unwrap();
        let mut config = db.get(&key).unwrap().config.clone();
        config.root = b.to_str().unwrap().into();
        db.choices.register(&Pick {
            kind: Kind::Folder,
            path: config.root.clone(),
            name: "test".into(),
        });
        db.save(Some(key.clone()), 1, config, false).unwrap();
    }
    assert_eq!(scan(&ws, &key, &a, true), 0);
    assert_eq!(scan(&ws, &key, &b, true), 0);
    let list = rows(&ws);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].detail, "主文件夹");
}

#[test]
fn deleted_events_stay_deleted_and_date_filters_use_observation_time() {
    let tmp = Temp::new();
    let ws = Workspace::new(None).unwrap();
    let key = add(&ws, &tmp.0);
    scan(&ws, &key, &tmp.0, true);
    let one = tmp.0.join("one");
    fs::write(&one, "first").unwrap();
    fs::write(tmp.0.join("two"), "second").unwrap();
    assert_eq!(scan(&ws, &key, &tmp.0, false), 2);
    let items = rows(&ws);
    let row = &items[0];
    {
        let s = ws.store().unwrap();
        let page = s
            .timeline(Query {
                from: Some(row.observed),
                until: Some(row.observed + 1),
                limit: Some(1),
                offset: Some(1),
                ..all()
            })
            .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].id, items[1].id);
        assert_eq!(
            s.timeline(Query {
                until: Some(row.observed),
                ..all()
            })
            .unwrap()
            .total,
            0
        );
        s.edit_memory(Edit::Delete {
            id: row.id.clone(),
            revision: row.revision,
        })
        .unwrap();
    }
    assert_eq!(scan(&ws, &key, &tmp.0, true), 0);
    assert_eq!(rows(&ws).len(), 1);
    assert_eq!(fs::read_to_string(one).unwrap(), "first");
}

#[test]
fn consuming_next_records_launch_and_manual_confirmation_instead_of_settings() {
    for status in [Status::Opened, Status::Unknown] {
        let mut s = store();
        let mut config = draft();
        config.mode = crate::workspace::model::Mode::Follow;
        config.next = Some(config.plans[0].targets[0].clone());
        let key = s.save(None, 0, config, false).unwrap();
        let Start::Work(job) = s.begin(&key, 1, "quick", Action::Continue {}).unwrap() else {
            panic!()
        };
        let task = s.next(&job).unwrap().unwrap();
        s.finish(
            &job,
            &task,
            Outcome {
                status,
                message: String::new(),
                instance: None,
                can_confirm: status == Status::Unknown,
            },
        )
        .unwrap();
        let result = s.timeline(all()).unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(result.items[0].title, "启动 · 下次指定");
        assert_eq!(result.items[0].source, "quick");
        if status == Status::Unknown {
            s.begin(
                &key,
                1,
                "main",
                Action::Confirm {
                    run: job.run,
                    index: 0,
                },
            )
            .unwrap();
            let result = s.timeline(all()).unwrap();
            assert_eq!(result.total, 2);
            assert_eq!(result.items[0].title, "确认打开 · 下次指定");
            assert_eq!(result.items[0].source, "main");
        }
        assert!(s.get(&key).unwrap().config.next.is_none());
    }
}
#[test]
fn pending_tasks_survive_restart_and_are_filtered_before_pagination() {
    let data = Temp::new();
    let dev = Temp::new();
    let art = Temp::new();
    let ws = Workspace::new(Some(&data.0)).unwrap();
    let first = add(&ws, &dev.0);
    let second = add(&ws, &art.0);
    {
        let store = ws.store().unwrap();
        store.edit_memory(note(&first)).unwrap();
        store
            .db
            .execute("UPDATE memory_entries SET observed=1", [])
            .unwrap();
        store.edit_memory(note(&second)).unwrap();
        for _ in 0..6 {
            action(&store.db, &first, "main", "待办", "非笔记").unwrap();
        }
    }
    drop(ws);
    let ws = Workspace::new(Some(&data.0)).unwrap();
    let mut store = ws.store().unwrap();
    let first_page = store
        .timeline(Query {
            limit: Some(3),
            ..all()
        })
        .unwrap();
    assert_eq!(first_page.pending, 2);
    assert!(first_page.items.iter().all(|x| x.kind == "action"));
    let tasks = |done| Query {
        todo_done: Some(done),
        ..all()
    };
    let page = store
        .timeline(Query {
            limit: Some(1),
            offset: Some(1),
            ..tasks(false)
        })
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].project.as_ref(), Some(&first));
    let scoped = store
        .timeline(Query {
            project: Some(first.clone()),
            search: Some("会议".into()),
            ..tasks(false)
        })
        .unwrap();
    assert_eq!((scoped.pending, scoped.total), (1, 1));
    let task = &scoped.items[0];
    store
        .edit_memory(Edit::Toggle {
            id: task.id.clone(),
            revision: task.revision,
        })
        .unwrap();
    assert_eq!(store.timeline(tasks(true)).unwrap().total, 1);
    let open = store.timeline(tasks(false)).unwrap();
    assert_eq!((open.pending, open.total), (1, 1));
    store.remove(&second, 1).unwrap();
    let open = store.timeline(tasks(false)).unwrap();
    assert_eq!((open.pending, open.total), (0, 0));
    assert!(store
        .timeline(all())
        .unwrap()
        .items
        .iter()
        .any(|x| x.archived.is_some()));
}
#[test]
fn dashboard_card_surfaces_one_pending_task_only_for_its_project() {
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
    s.edit_memory(note(&a)).unwrap();
    s.edit_memory(note(&b)).unwrap();
    s.db.execute("UPDATE memory_entries SET observed=1", [])
        .unwrap();
    for _ in 0..6 {
        action(&s.db, &a, "main", "待办", "操作记录").unwrap();
    }
    let global = s.card(None, false).unwrap();
    assert_eq!(global.pending, 2);
    assert!(global.items.iter().all(|x| x.kind == "action"));
    let first = s.card(Some(&a), false).unwrap();
    assert_eq!((first.pending, first.items.len()), (1, 3));
    let item = &first.items[0];
    assert_eq!(item.kind, "note");
    assert_eq!(item.project.as_ref(), Some(&a));
    assert_eq!(s.card(Some(&a), true).unwrap().items[0].id, item.id);
    assert_eq!(s.card(Some(&b), false).unwrap().items.len(), 1);
    s.edit_memory(Edit::Toggle {
        id: item.id.clone(),
        revision: item.revision,
    })
    .unwrap();
    assert_eq!(s.card(Some(&a), false).unwrap().items[0].kind, "action");
    s.remove(&b, 1).unwrap();
    assert!(s.card(Some(&b), false).is_err());
    assert_eq!(s.card(None, true).unwrap().pending, 0);
}

#[test]
fn dashboard_large_timeline() {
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
    s.edit_memory(note(&b)).unwrap();
    s.db.execute(
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<100000)
        INSERT INTO memory_entries(id,project,kind,source,title,detail,observed)
        SELECT 'log-'||i,?1,'file','live','修改','mock',?2-i FROM n",
        params![a, now()],
    )
    .unwrap();
    for scope in [None, Some(b)] {
        let start = std::time::Instant::now();
        let timeline = s
            .timeline(Query {
                project: scope.clone(),
                limit: Some(3),
                ..all()
            })
            .unwrap();
        let full = start.elapsed();
        let end = now() + 1;
        let edges: Vec<_> = (0..=84).rev().map(|i| end - i * 7200).collect();
        let start = std::time::Instant::now();
        let counts = s.week(scope.as_deref(), &edges).unwrap();
        eprintln!("week 100k scoped={} {:?}", scope.is_some(), start.elapsed());
        assert_eq!(counts.iter().sum::<u64>(), timeline.total);
        let start = std::time::Instant::now();
        let card = s.card(scope.as_deref(), false).unwrap();
        eprintln!(
            "memory 100k scoped={} full={full:?} card={:?}",
            scope.is_some(),
            start.elapsed()
        );
        assert_eq!(card.pending, timeline.pending);
        assert_eq!(card.items.len(), timeline.items.len());
        assert_eq!(card.items[0].id, timeline.items[0].id);
    }
}

#[test]
fn deleted_project_invalidates_stale_task_edits_but_archive_is_editable() {
    let mut s = store();
    let id = s.save(None, 0, draft(), false).unwrap();
    s.edit_memory(note(&id)).unwrap();
    let row = s
        .timeline(all())
        .unwrap()
        .items
        .into_iter()
        .find(|r| r.kind == "note")
        .unwrap();
    s.remove(&id, 1).unwrap();
    let toggle = |revision| Edit::Toggle {
        id: row.id.clone(),
        revision,
    };
    assert!(s.edit_memory(toggle(row.revision)).is_err());
    let archived = s
        .timeline(all())
        .unwrap()
        .items
        .into_iter()
        .find(|r| r.id == row.id)
        .unwrap();
    assert!(archived.archived.is_some() && !archived.done);
    s.edit_memory(toggle(archived.revision)).unwrap();
}

#[test]
fn unchanged_recheck_only_updates_status_and_then_records_next_write() {
    let root = Temp::new();
    let file = root.0.join("kept.txt");
    fs::write(&file, "original").unwrap();
    let ws = Workspace::new(None).unwrap();
    let key = add(&ws, &root.0);
    scan(&ws, &key, &root.0, true);
    ws.store()
        .unwrap()
        .db
        .execute_batch(
            "
        UPDATE memory_state SET checked=1,issue='offline',watching=0;
        CREATE TEMP TRIGGER unexpected_snapshot_write BEFORE UPDATE OF snapshot ON memory_state
        BEGIN SELECT RAISE(ABORT,'unchanged snapshot rewritten'); END;",
        )
        .unwrap();
    assert_eq!(scan(&ws, &key, &root.0, true), 0);
    {
        let s = ws.store().unwrap();
        let recovered:bool=s.db.query_row("SELECT issue IS NULL AND watching=1 AND checked>1 FROM memory_state WHERE project=?1",
            [&key],|r|r.get(0)).unwrap();
        assert!(recovered);
        s.db.execute_batch("DROP TRIGGER unexpected_snapshot_write")
            .unwrap();
    }
    fs::write(file, "new content").unwrap();
    assert_eq!(scan(&ws, &key, &root.0, false), 1);
    assert_eq!(scan(&ws, &key, &root.0, false), 0);
    assert_eq!(rows(&ws).len(), 1);
}

#[test]
fn week_matches_observation_boundaries_scope_and_archival() {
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
    let start = now() - 7 * 86400;
    let mut edges: Vec<_> = (0..=84).map(|i| start + i * 7200).collect();
    edges[1] -= 3600;
    for (project, kind, at) in [
        (&a, "note", start - 1),
        (&a, "note", start),
        (&b, "file", edges[1] - 1),
        (&a, "file", edges[1]),
        (&a, "note", edges[84] - 1),
        (&b, "file", edges[84]),
    ] {
        Entry {
            kind,
            source: "catchup",
            title: "标题",
            detail: "正文",
            observed: at,
            occurred: Some(start - 1),
            since: None,
        }
        .insert(&s.db, project)
        .unwrap();
    }
    let counts = s.week(None, &edges).unwrap();
    assert_eq!(counts.len(), 84);
    assert_eq!((counts[0], counts[1], counts[83]), (2, 1, 1));
    assert_eq!(counts.iter().sum::<u64>(), 4);
    assert_eq!(s.week(Some(&b), &edges).unwrap().iter().sum::<u64>(), 1);
    s.remove(&a, 1).unwrap();
    assert!(s.week(Some(&a), &edges).is_err());
    assert_eq!(s.week(None, &edges).unwrap().iter().sum::<u64>(), 3);
    assert_eq!(s.week(Some(&b), &edges).unwrap()[0], 1);
    assert!(s.week(None, &edges[1..]).is_err());
    edges.swap(1, 2);
    assert!(s.week(None, &edges).is_err());
    assert!(s.week(None, &[0; 85]).is_err());
}
