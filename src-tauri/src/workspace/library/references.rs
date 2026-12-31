use super::*;

#[derive(Serialize)]
pub struct Reference {
    id: String,
    project: String,
    detail: String,
    ticket: bool,
    selected: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    project: String,
    note: String,
    selected: bool,
}
impl Store {
    fn usage(&self, asset: &str, mark: Option<Mark>) -> Answer<Vec<Reference>> {
        self.asset(asset)?;
        if let Some(m) = mark {
            if m.selected {
                let n=self.db.execute("INSERT OR REPLACE INTO media_decisions
                   SELECT l.asset,l.project,e.id FROM media_links l JOIN memory_entries e ON l.project=e.project
                   WHERE l.asset=? AND l.project=? AND e.id=? AND e.kind='note' AND e.title='决定'",
                   params![asset,m.project,m.note]).map_err(error)?;
                if n == 0 {
                    return Err("决定或项目关联已失效".into());
                }
            } else {
                self.db
                    .execute(
                        "DELETE FROM media_decisions WHERE asset=? AND project=? AND note=?",
                        params![asset, m.project, m.note],
                    )
                    .map_err(error)?;
            }
        }
        let mut q=self.db.prepare("SELECT e.id,l.project,e.detail,e.title='待办',d.note IS NOT NULL
            FROM media_links l JOIN memory_entries e ON e.project=l.project
            LEFT JOIN media_decisions d ON d.asset=l.asset AND d.project=l.project AND d.note=e.id
            WHERE l.asset=? AND e.kind='note' AND (e.title='决定' OR
              (e.title='待办' AND EXISTS(SELECT 1 FROM ticket_pins t JOIN media_paths p ON p.identity=t.identity
                 WHERE t.note=e.id AND t.project=l.project AND p.asset=l.asset)))
            ORDER BY e.observed DESC,e.rowid DESC").map_err(error)?;
        let rows = q
            .query_map([asset], |r| {
                Ok(Reference {
                    id: r.get(0)?,
                    project: r.get(1)?,
                    detail: r.get(2)?,
                    ticket: r.get(3)?,
                    selected: r.get(4)?,
                })
            })
            .map_err(error)?;
        rows.collect::<Result<_, _>>().map_err(error)
    }
    fn saved_views(
        &self,
        name: Option<String>,
        query: Option<Query>,
    ) -> Answer<Vec<(String, Query)>> {
        if let Some(n) = name {
            let n = n.trim();
            if n.is_empty() || n.chars().count() > 36 {
                return Err("视图名称需为 1–36 个字".into());
            }
            if let Some(q) = query {
                if q.search.len() > 2048 || q.group.as_ref().is_some_and(|g| g.len() > 256) {
                    return Err("筛选条件过长".into());
                }
                self.db
                    .execute(
                        "INSERT INTO media_views VALUES(?,?,?)",
                        params![n, q.project, serde_json::to_string(&q).map_err(error)?],
                    )
                    .map_err(|_| "保存失败，请检查项目和视图名称是否重复".to_string())?;
            } else {
                self.db
                    .execute("DELETE FROM media_views WHERE name=?", [n])
                    .map_err(error)?;
            }
        }
        let mut q = self
            .db
            .prepare("SELECT name,query FROM media_views ORDER BY rowid DESC")
            .map_err(error)?;
        let mut rows = q.query([]).map_err(error)?;
        let mut v = vec![];
        while let Some(r) = rows.next().map_err(error)? {
            v.push((
                r.get(0).map_err(error)?,
                serde_json::from_str(&r.get::<_, String>(1).map_err(error)?).map_err(error)?,
            ));
        }
        Ok(v)
    }
}
#[tauri::command]
pub fn media_usage(
    window: WebviewWindow,
    workspace: State<'_, Workspace>,
    id: String,
    mark: Option<Mark>,
) -> Answer<Vec<Reference>> {
    permit(window.label(), "memory")?;
    workspace.store()?.usage(&id, mark)
}
#[tauri::command]
pub fn media_views(
    window: WebviewWindow,
    workspace: State<'_, Workspace>,
    name: Option<String>,
    query: Option<Query>,
) -> Answer<Vec<(String, Query)>> {
    permit(window.label(), "edit")?;
    workspace.store()?.saved_views(name, query)
}
#[cfg(test)]
mod regression {
    use super::super::tests::{pair, refresh, register};
    use super::*;
    use crate::workspace::tests::{store, Temp};
    #[test]
    fn shared_artwork_only_shows_decisions_and_tickets_for_current_links() {
        let tmp = Temp::new();
        let mut s = store();
        let [a, b] = pair(&mut s);
        std::fs::write(tmp.0.join("旅途.png"), b"test").unwrap();
        register(&mut s, &tmp.0);
        refresh(&mut s);
        let count = |s: &Store, smart| {
            s.view(Query {
                smart,
                ..Default::default()
            })
            .unwrap()
            .matches
        };
        assert_eq!(count(&s, Smart::Orphan), 1);
        assert_eq!(count(&s, Smart::Week), 1);
        let id = s.view(Query::default()).unwrap().items[0].id.clone();
        for p in [&a, &b] {
            s.link_assets(std::slice::from_ref(&id), p, true).unwrap();
        }
        assert_eq!(count(&s, Smart::Shared), 1);
        s.db.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed) VALUES('d',?1,'note','manual','决定','蓝',0),('t',?1,'note','manual','待办','明天',1)",[&a]).unwrap();
        s.db.execute(
            "INSERT INTO ticket_pins SELECT 't',?,'key',identity,'0' FROM media_paths",
            [&a],
        )
        .unwrap();
        let mark = |p: &str| {
            Some(Mark {
                project: p.into(),
                note: "d".into(),
                selected: true,
            })
        };
        assert!(s.usage(&id, mark(&b)).is_err());
        let rows = s.usage(&id, mark(&a)).unwrap();
        assert!(rows[0].ticket && rows[1].selected);
        s.link_assets(std::slice::from_ref(&id), &a, false).unwrap();
        assert!(s.usage(&id, None).unwrap().is_empty());
        s.link_assets(std::slice::from_ref(&id), &a, true).unwrap();
        assert!(!s.usage(&id, None).unwrap()[1].selected);
    }
    #[test]
    fn named_filter_round_trip_and_delete() {
        let s = store();
        s.saved_views(
            Some("散落".into()),
            Some(Query {
                smart: Smart::Orphan,
                ..Default::default()
            }),
        )
        .unwrap();
        assert!(matches!(
            s.saved_views(None, None).unwrap()[0].1.smart,
            Smart::Orphan
        ));
        assert!(s.saved_views(Some("散落".into()), None).unwrap().is_empty());
    }
}
