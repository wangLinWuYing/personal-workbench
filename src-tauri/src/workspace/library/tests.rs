use super::*;
use crate::workspace::tests::{draft, selected, store, Temp};
use std::fs;

pub(in crate::workspace) fn register(s: &mut Store, dir: &Path) {
    let item = paths::pick(dir).unwrap();
    s.choices.register(&item);
    s.add_source(&item.path).unwrap();
}
pub(in crate::workspace) fn refresh(s: &mut Store) {
    let scanner = Scanner::default();
    for source in s.sources(false).unwrap() {
        let result = scanner.walk(&source.path).unwrap();
        s.apply_scan(&source, result, &scanner).unwrap();
    }
}
fn view(s: &Store, by: By) -> View {
    s.view(Query {
        by,
        ..Query::default()
    })
    .unwrap()
}
pub(super) fn pair(s: &mut Store) -> [String; 2] {
    let a = s.save(None, 0, draft(), false).unwrap();
    let mut c = draft();
    c.root = "/example/other".into();
    c.name = "设计".into();
    let b = s.save(None, 0, c, false).unwrap();
    [a, b]
}

#[test]
fn one_file_two_projects_three_views_and_an_independent_copy() {
    let tmp = Temp::new();
    let mut s = store();
    let [a, b] = pair(&mut s);
    let source = tmp.0.join("共用.png");
    let size = 2 * 1024 * 1024;
    fs::File::create(&source).unwrap().set_len(size).unwrap();
    register(&mut s, &tmp.0);
    refresh(&mut s);
    let asset = view(&s, By::Location).items[0].id.clone();
    for project in [&a, &b] {
        s.link_assets(std::slice::from_ref(&asset), project, true)
            .unwrap();
    }
    for by in [By::Location, By::Project, By::Kind] {
        let v = view(&s, by);
        assert_eq!((v.totals.count, v.totals.bytes), (1, size));
        assert_eq!(v.groups.len(), if by == By::Project { 2 } else { 1 });
        for group in v.groups {
            assert_eq!((group.stats.count, group.stats.bytes), (1, size));
            assert_eq!(
                s.view(Query {
                    by,
                    group: Some(group.key),
                    ..Default::default()
                })
                .unwrap()
                .matches,
                1
            );
        }
    }
    fs::copy(source, tmp.0.join("副本.PNG")).unwrap();
    refresh(&mut s);
    let v = view(&s, By::Kind);
    assert_eq!((v.totals.count, v.totals.bytes), (2, 2 * size));
    assert_eq!(v.groups.len(), 1);
    assert_eq!(v.groups[0].name, "PNG");
    s.link_assets(std::slice::from_ref(&asset), &a, false)
        .unwrap();
    assert_eq!(s.asset(&asset).unwrap().projects, vec![b.clone()]);
    assert_eq!(view(&s, By::Project).totals.count, 2);
    assert_eq!(
        s.view(Query {
            project: Some(a),
            ..Default::default()
        })
        .unwrap()
        .totals
        .count,
        0
    );
    assert_eq!(
        s.view(Query {
            project: Some(b.clone()),
            ..Default::default()
        })
        .unwrap()
        .totals
        .count,
        1
    );
    s.remove(&b, 1).unwrap();
    assert!(s.asset(&asset).unwrap().projects.is_empty());
    assert_eq!(view(&s, By::Project).groups[0].key, "none");
}

#[test]
fn disconnect_restart_reconnect_preserves_links_and_never_deletes_files() {
    let tmp = Temp::new();
    let database = tmp.0.join("index.sqlite3");
    let dir = tmp.0.join("Disk A");
    let hidden = tmp.0.join("offline");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("素材.txt"), "abc").unwrap();
    let mut s = Store::new(Connection::open(&database).unwrap()).unwrap();
    selected(&mut s);
    let [a, _] = pair(&mut s);
    register(&mut s, &dir);
    refresh(&mut s);
    let item = view(&s, By::Kind).items.remove(0);
    s.link_assets(std::slice::from_ref(&item.id), &a, true)
        .unwrap();
    fs::rename(&dir, &hidden).unwrap();
    refresh(&mut s);
    let v = view(&s, By::Location);
    assert_eq!(v.totals.offline, 1);
    assert!(checked(&v.items[0]).is_err());
    drop(s);
    let mut s = Store::new(Connection::open(database).unwrap()).unwrap();
    fs::rename(hidden, &dir).unwrap();
    refresh(&mut s);
    let item = s.asset(&item.id).unwrap();
    assert_eq!(item.projects, vec![a]);
    assert!(checked(&item).is_ok());
    s.remove_source(&item.source).unwrap();
    assert!(s.asset(&item.id).is_err());
    assert_eq!(fs::read_to_string(dir.join("素材.txt")).unwrap(), "abc");
}

#[cfg(unix)]
#[test]
fn overlap_hard_links_and_symlink_escape() {
    let tmp = Temp::new();
    let root = tmp.0.join("root");
    let nested = root.join("inner");
    fs::create_dir_all(&nested).unwrap();
    let f = nested.join("logo.png");
    fs::write(&f, "image").unwrap();
    fs::hard_link(&f, root.join("again.png")).unwrap();
    std::os::unix::fs::symlink(&tmp.0, root.join("outside")).unwrap();
    fs::write(tmp.0.join("hidden.txt"), "outside").unwrap();
    fs::write(root.join(".env"), "hidden").unwrap();
    let mut s = store();
    assert!(s.add_source(root.to_str().unwrap()).is_err());
    register(&mut s, &root);
    register(&mut s, &nested);
    refresh(&mut s);
    let v = view(&s, By::Location);
    assert_eq!(v.totals.count, 1);
    let item = &v.items[0];
    assert_eq!(item.path, f.to_str().unwrap());
    assert_eq!(s.quick_search("logo").unwrap().len(), 1);
    assert!(s.quick_search("again").unwrap().is_empty());
    s.remove_source(&v.sources[1].id).unwrap();
    assert_eq!(view(&s, By::Location).items[0].id, item.id);
    fs::remove_file(&f).unwrap();
    std::os::unix::fs::symlink(tmp.0.join("hidden.txt"), &f).unwrap();
    assert!(checked(item).is_err());
}

#[test]
fn cancelled_walk_is_not_an_empty_result() {
    let scanner = Scanner::default();
    let dir = Temp::new();
    let guard = scanner.begin().unwrap();
    assert!(scanner.begin().is_err());
    scanner.cancel();
    assert!(scanner.walk(dir.0.to_str().unwrap()).is_err());
    drop(guard);
    assert!(!scanner.busy());
    assert!(scanner.begin().is_ok());
}

#[test]
fn pagination_search_and_atomic_link_validation() {
    let dir = Temp::new();
    let mut s = store();
    let [a, _] = pair(&mut s);
    for i in 0..51 {
        fs::write(dir.0.join(format!("参考 {i}.Jpg")), "data").unwrap();
    }
    register(&mut s, &dir.0);
    refresh(&mut s);
    let v = s
        .view(Query {
            search: "JPG".into(),
            offset: 48,
            ..Default::default()
        })
        .unwrap();
    assert_eq!((v.matches, v.items.len()), (51, 3));
    let key = &v.items[0].id;
    assert!(s
        .link_assets(&[key.clone(), "absent".into()], &a, true)
        .is_err());
    assert!(s.asset(key).unwrap().projects.is_empty());
}

#[test]
fn svg_is_bounded_and_encoded_as_an_image() {
    let tmp = Temp::new();
    let path = tmp.0.join("art.svg");
    let name = path.to_str().unwrap();
    fs::write(&path, "<svg/>").unwrap();
    assert_eq!(
        svg_image(name).unwrap(),
        "data:image/svg+xml;base64,PHN2Zy8+"
    );
    fs::write(&path, "<!DOCTYPE svg><svg/>").unwrap();
    assert!(svg_image(name).is_err());
    fs::write(&path, "<svg/>").unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(1_048_577)
        .unwrap();
    assert!(svg_image(name).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_generates_png_previews() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png");
    assert!(native::thumbnail(path, 320)
        .unwrap()
        .starts_with("data:image/png;base64,iVBOR"));
}

#[test]
fn timeline_counts_changed_links_once_per_batch() {
    let tmp = Temp::new();
    let mut s = store();
    let [project, _] = pair(&mut s);
    for name in ["one.png", "two.png"] {
        fs::write(tmp.0.join(name), "fixture").unwrap();
    }
    register(&mut s, &tmp.0);
    refresh(&mut s);
    let ids: Vec<_> = view(&s, By::Location)
        .items
        .into_iter()
        .map(|a| a.id)
        .collect();
    for link in [true, true, false, false] {
        s.link_assets(&ids, &project, link).unwrap();
    }
    let count:u64=s.db.query_row("SELECT count(*) FROM memory_entries WHERE project=?1 AND kind='action' AND detail='2 项素材'",[project],|r|r.get(0)).unwrap();
    assert_eq!(count, 2);
}

#[test]
fn panel_matches_multiple_words_without_exposing_paths_or_links() {
    let tmp = Temp::new();
    let mut store = store();
    let [a, b] = pair(&mut store);
    for i in 0..12 {
        fs::write(tmp.0.join(format!("设计 {i} ÉTÉ.PNG")), "test").unwrap();
    }
    register(&mut store, &tmp.0);
    refresh(&mut store);
    assert!(store.quick_search("   ").unwrap().is_empty());
    assert!(store.quick_search("workbench-test-").unwrap().is_empty());
    let hits = store.quick_search("été  设计").unwrap();
    assert_eq!(hits.len(), 8);
    let key = hits[0].id.clone();
    assert_eq!(hits[0].kind, "PNG");
    for id in [&a, &b] {
        store
            .link_assets(std::slice::from_ref(&key), id, true)
            .unwrap();
    }
    let scoped = store
        .view(Query {
            project: Some(a),
            ..Query::default()
        })
        .unwrap();
    assert_eq!(scoped.totals.count, 1);
    assert_eq!(scoped.items[0].projects.len(), 2);
    let json = serde_json::to_value(&hits[0]).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 3);
    assert!(json.get("path").is_none() && json.get("projects").is_none());
}
#[test]
fn recent_card_matches_full_view_across_roots_and_projects() {
    let mut s = store();
    let [one, two] = pair(&mut s);
    let tmp = Temp::new();
    let nested = tmp.0.join("nested");
    fs::create_dir(&nested).unwrap();
    for n in 0..13 {
        fs::write(nested.join(format!("item-{n}.txt")), vec![5; n]).unwrap();
    }
    fs::hard_link(nested.join("item-2.txt"), tmp.0.join("alias.txt")).unwrap();
    register(&mut s, &tmp.0);
    register(&mut s, &nested);
    refresh(&mut s);
    let ids: Vec<_> = view(&s, By::Location)
        .items
        .into_iter()
        .map(|a| a.id)
        .collect();
    s.link_assets(&ids[..10], &one, true).unwrap();
    s.link_assets(&ids[6..], &two, true).unwrap();
    let compare = |s: &Store| {
        for scope in [None, Some(one.clone()), Some(two.clone())] {
            let full = s
                .view(Query {
                    project: scope.clone(),
                    limit: Some(6),
                    ..Default::default()
                })
                .unwrap();
            let card = s
                .view(Query {
                    project: scope,
                    recent: true,
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(
                serde_json::to_value(&full.items).unwrap(),
                serde_json::to_value(&card.items).unwrap()
            );
            assert_eq!(
                serde_json::to_value(&full.totals).unwrap(),
                serde_json::to_value(&card.totals).unwrap()
            );
        }
    };
    compare(&s);
    s.db.execute(
        "UPDATE media_roots SET problem='offline' WHERE path=?1",
        [nested.to_str().unwrap()],
    )
    .unwrap();
    compare(&s);
    s.remove_source(&s.sources(false).unwrap()[0].id).unwrap();
    compare(&s);
}

#[test]
fn dashboard_large_library() {
    let mut s = store();
    let [project, _] = pair(&mut s);
    s.db.execute_batch(
        "
        INSERT INTO media_roots(id,path) VALUES('source','/synthetic');
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<20000)
        INSERT INTO media(id) SELECT printf('asset-%05d',i) FROM n;
        INSERT INTO media_paths(source,path,identity,asset,bytes,modified)
        SELECT 'source','/synthetic/'||id||'.jpg',id,id,50,rowid%300 FROM media;
    ",
    )
    .unwrap();
    s.db.execute(
        "INSERT INTO media_links(asset,project) SELECT id,?1 FROM media WHERE rowid%2000=0",
        [&project],
    )
    .unwrap();
    for scoped in [false, true] {
        for recent in [false, true] {
            let start = std::time::Instant::now();
            let view = s
                .view(Query {
                    project: scoped.then(|| project.clone()),
                    limit: Some(6),
                    recent,
                    ..Default::default()
                })
                .unwrap();
            eprintln!(
                "media 20k scoped={scoped} recent={recent} {:?}",
                start.elapsed()
            );
            assert_eq!(view.items.len(), 6);
            assert_eq!(view.totals.count, if scoped { 10 } else { 20000 });
            assert_eq!(view.totals.bytes, view.totals.count as u64 * 50);
            assert_eq!(view.items[0].modified, if scoped { 200 } else { 299 });
        }
    }
}

#[test]
fn cancellation_between_walk_and_write_preserves_index_and_allows_catchup() {
    let tmp = Temp::new();
    let mut s = store();
    fs::write(tmp.0.join("one.txt"), "one").unwrap();
    register(&mut s, &tmp.0);
    refresh(&mut s);
    let original = view(&s, By::Location).items[0].id.clone();
    fs::write(tmp.0.join("two.txt"), "two").unwrap();
    let scanner = Scanner::default();
    let source = s.sources(false).unwrap().pop().unwrap();
    let guard = scanner.begin().unwrap();
    let scanned = scanner.walk(&source.path).unwrap();
    scanner.cancel();
    assert!(s.apply_scan(&source, scanned, &scanner).is_err());
    drop(guard);
    assert_eq!(view(&s, By::Location).matches, 1);
    let _guard = scanner.begin().unwrap();
    s.apply_scan(&source, scanner.walk(&source.path).unwrap(), &scanner)
        .unwrap();
    let after = view(&s, By::Location);
    assert_eq!(after.matches, 2);
    assert!(after.items.iter().any(|a| a.id == original));
}

#[cfg(unix)]
#[test]
fn atomic_save_after_hard_link_split_does_not_merge_independent_files() {
    let tmp = Temp::new();
    let left = tmp.0.join("left");
    let right = tmp.0.join("right");
    fs::create_dir(&left).unwrap();
    fs::create_dir(&right).unwrap();
    let original = left.join("original.txt");
    let alias = right.join("alias.txt");
    fs::write(&original, "original").unwrap();
    fs::hard_link(&original, &alias).unwrap();
    let mut s = store();
    let [a, b] = pair(&mut s);
    register(&mut s, &left);
    register(&mut s, &right);
    refresh(&mut s);
    let before = view(&s, By::Location);
    assert_eq!(before.totals.count, 1);
    let key = before.items[0].id.clone();
    for project in [&a, &b] {
        s.link_assets(std::slice::from_ref(&key), project, true)
            .unwrap();
    }
    let replacement = tmp.0.join("new");
    fs::write(&replacement, "replacement").unwrap();
    fs::rename(&replacement, &original).unwrap();
    refresh(&mut s);
    let after = view(&s, By::Location);
    assert_eq!(after.totals.count, 2);
    let retained = s.asset(&key).unwrap();
    assert_eq!(retained.path, alias.to_str().unwrap());
    assert!(retained.projects.contains(&a) && retained.projects.contains(&b));
    let fresh = after.items.iter().find(|row| row.id != key).unwrap();
    assert!(fresh.projects.is_empty());
    // A later atomic save without another live alias preserves this path's ID.
    fs::write(&replacement, "edit again").unwrap();
    fs::rename(&replacement, &original).unwrap();
    refresh(&mut s);
    assert_eq!(s.asset(&fresh.id).unwrap().bytes, 10);
}

#[test]
fn mixed_scan_rolls_back_on_failure_then_retries_without_losing_links() {
    let dir = Temp::new();
    let first = dir.0.join("first.txt");
    let second = dir.0.join("second.txt");
    let deleted = dir.0.join("removed.txt");
    let mut s = store();
    let [a, _] = pair(&mut s);
    fs::write(&first, "A").unwrap();
    fs::write(&deleted, "X").unwrap();
    register(&mut s, &dir.0);
    refresh(&mut s);
    let v = view(&s, By::Location);
    let k = v
        .items
        .iter()
        .find(|i| i.name == "first.txt")
        .unwrap()
        .id
        .clone();
    s.link_assets(std::slice::from_ref(&k), &a, true).unwrap();
    fs::write(&first, "expanded").unwrap();
    fs::write(&second, "other").unwrap();
    fs::remove_file(&deleted).unwrap();
    s.db.execute_batch(
        "CREATE TEMP TRIGGER fail_delete BEFORE DELETE ON media_paths
        BEGIN SELECT RAISE(ABORT,'simulated failure'); END;",
    )
    .unwrap();
    let scanner = Scanner::default();
    let source = s.sources(false).unwrap().pop().unwrap();
    assert!(s
        .apply_scan(&source, scanner.walk(&source.path).unwrap(), &scanner)
        .is_err());
    let rolled_back = view(&s, By::Location);
    assert_eq!(rolled_back.totals.bytes, 2);
    assert_eq!(s.asset(&k).unwrap().bytes, 1);
    assert!(rolled_back.items.iter().any(|i| i.name == "removed.txt"));
    s.db.execute_batch("DROP TRIGGER fail_delete").unwrap();
    refresh(&mut s);
    assert_eq!(s.asset(&k).unwrap().bytes, 8);
    assert_eq!(s.asset(&k).unwrap().projects, vec![a]);
    assert_eq!(view(&s, By::Location).totals.count, 2);
}

#[test]
fn targeted_scan_uses_only_registered_ids_and_does_not_touch_another_root() {
    let left = Temp::new();
    let right = Temp::new();
    let mut s = store();
    fs::write(left.0.join("left.txt"), "left").unwrap();
    fs::write(right.0.join("right.txt"), "right").unwrap();
    register(&mut s, &left.0);
    let picked = paths::pick(&right.0).unwrap();
    s.choices.register(&picked);
    let key = s.add_source(&picked.path).unwrap();
    let payload = serde_json::json!({"type":"scanSource","id":key});
    assert!(
        matches!(serde_json::from_value::<Change>(payload),Ok(Change::ScanSource{id}) if id==key)
    );
    assert!(serde_json::from_str::<Change>(
        r#"{"type":"scanSource","id":"x","path":"unregistered"}"#
    )
    .is_err());
    assert!(s.scan_sources(Some(&picked.path)).is_err());
    let sources = s.scan_sources(Some(&key)).unwrap();
    assert_eq!(sources.len(), 1);
    let scanner = Scanner::default();
    for source in sources {
        s.apply_scan(&source, scanner.walk(&source.path).unwrap(), &scanner)
            .unwrap();
    }
    let all = s.scan_sources(None).unwrap();
    assert!(all[0].checked.is_none());
    assert!(all[1].checked.is_some());
    let result = view(&s, By::Location);
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].name, "right.txt");
    s.remove_source(&key).unwrap();
    assert!(s.scan_sources(Some(&key)).is_err());
    assert_eq!(s.scan_sources(None).unwrap().len(), 1);
}
