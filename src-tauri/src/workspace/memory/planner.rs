use super::*;
use rusqlite::OptionalExtension;

pub(super) fn init(db: &Connection) -> Answer<()> {
    // Scheduling is private metadata. Editing a plan must never revise note
    // text or invalidate a report. Completion still uses memory_edit.
    db.execute_batch(
        "
    CREATE TABLE IF NOT EXISTS day_plan(
      note TEXT PRIMARY KEY REFERENCES memory_entries(id) ON DELETE CASCADE,
      position INTEGER, planned INTEGER, completed INTEGER
    );
    CREATE INDEX IF NOT EXISTS day_plan_position ON day_plan(position);
    CREATE INDEX IF NOT EXISTS day_plan_completed ON day_plan(completed);
    CREATE TRIGGER IF NOT EXISTS day_completed AFTER UPDATE OF done ON memory_entries
    WHEN OLD.done<>NEW.done AND NEW.kind='note' AND NEW.title='待办' AND NEW.project IS NOT NULL
    BEGIN
      INSERT INTO day_plan(note,completed) VALUES(NEW.id,CASE WHEN NEW.done=1 THEN NEW.edited END)
      ON CONFLICT(note) DO UPDATE SET completed=excluded.completed;
      DELETE FROM day_plan WHERE note=NEW.id AND completed IS NULL AND position IS NULL;
    END;
    CREATE TRIGGER IF NOT EXISTS day_archived AFTER UPDATE OF project,title ON memory_entries
    WHEN NEW.project IS NULL OR NEW.title<>'待办'
    BEGIN DELETE FROM day_plan WHERE note=NEW.id; END;
    ",
    )
    .map_err(error)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    project: Option<String>,
    from: u64,
    until: u64,
    offsets: [usize; 3],
    search: String,
}

#[derive(Serialize)]
struct Item {
    entry: Row,
    position: Option<i64>,
    planned: Option<u64>,
    completed: Option<u64>,
    pins: u64,
}

#[derive(Serialize)]
struct Lane {
    total: usize,
    items: Vec<Item>,
    offset: usize,
}

#[derive(Serialize)]
pub struct Plan {
    inbox: Lane,
    today: Lane,
    finished: Lane,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Add {
        project: String,
        detail: String,
    },
    Move {
        project: String,
        note: String,
        revision: u64,
        position: Option<i64>,
        destination: Destination,
    },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    Inbox,
    Today,
    First,
}

#[derive(Serialize)]
pub struct Line {
    project: String,
    detail: String,
    done: bool,
}

impl Query {
    fn validate(&self, store: &Store) -> Answer<()> {
        if let Some(key) = self.project.as_deref() {
            store.get(key)?;
        }
        if !(20 * 3600..=28 * 3600).contains(&self.until.saturating_sub(self.from))
            || self.search.len() > 800
        {
            return Err("请检查日期或搜索词".into());
        }
        Ok(())
    }
}
const PAGE: usize = 12;

impl Store {
    fn plan(&self, q: Query) -> Answer<Plan> {
        q.validate(self)?;
        let term = q.search.trim();
        let lanes = |index: usize, extra: &str, order: &str| -> Answer<Lane> {
            let filter = format!(
                "FROM memory_entries e LEFT JOIN day_plan d ON e.id=d.note
                 WHERE e.kind='note' AND e.title='待办' AND e.project IS NOT NULL
                 AND (?1 IS NULL OR e.project=?1)
                 AND {extra}
                 AND (?2='' OR instr(lower(e.detail),lower(?2))>0)"
            );
            let args = params![q.project, term, q.from, q.until];
            let total: usize = self
                .db
                .prepare_cached(&format!("SELECT count(*) {filter}"))
                .map_err(error)?
                .query_row(if index == 2 { args } else { &args[..2] }, |r| r.get(0))
                .map_err(error)?;
            let offset = (q.offsets[index].min(total.saturating_sub(1)) / PAGE) * PAGE;
            let sql = format!(
                "SELECT {COLUMNS},d.position,d.planned,d.completed,
               (SELECT count(*) FROM ticket_pins t WHERE t.note=e.id AND t.project=e.project)
               {filter} ORDER BY {order}, e.rowid DESC LIMIT ?5 OFFSET ?6"
            );
            let mut stmt = self.db.prepare_cached(&sql).map_err(error)?;
            let items = stmt
                .query_map(
                    params![q.project, term, q.from, q.until, PAGE, offset],
                    |r| {
                        Ok(Item {
                            entry: read_row(r)?,
                            position: r.get(13)?,
                            planned: r.get(14)?,
                            completed: r.get(15)?,
                            pins: r.get(16)?,
                        })
                    },
                )
                .map_err(error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(error)?;
            Ok(Lane {
                total,
                items,
                offset,
            })
        };
        Ok(Plan {
            inbox: lanes(0, "e.done=0 AND d.position IS NULL", "e.observed DESC")?,
            today: lanes(1, "e.done=0 AND d.position IS NOT NULL", "d.position ASC")?,
            finished: lanes(
                2,
                "e.done=1 AND d.completed>=?3 AND d.completed<?4",
                "d.completed DESC",
            )?,
        })
    }

    fn recap(&self, q: Query) -> Answer<Vec<Line>> {
        q.validate(self)?;
        // Read all matching pages in a single SQLite snapshot. Never include
        // the unplanned queue, linked paths, focus text, or other notes.
        let mut stmt = self
            .db
            .prepare(
                "SELECT e.project,e.detail,e.done
            FROM day_plan d JOIN memory_entries e ON e.id=d.note
            WHERE e.kind='note' AND e.title='待办' AND e.project IS NOT NULL
            AND (?1 IS NULL OR e.project=?1)
            AND (?2='' OR instr(lower(e.detail),lower(?2))>0)
            AND ((e.done=1 AND d.completed>=?3 AND d.completed<?4) OR
                 (e.done=0 AND d.position IS NOT NULL))
            ORDER BY e.done DESC,d.completed DESC,d.position,e.rowid DESC",
            )
            .map_err(error)?;
        let mut rows = stmt
            .query(params![q.project, q.search.trim(), q.from, q.until])
            .map_err(error)?;
        let mut result = vec![];
        let mut bytes = 0;
        while let Some(row) = rows.next().map_err(error)? {
            let key: String = row.get(0).map_err(error)?;
            let project = self.get(&key)?.config.name.clone();
            let detail: String = row.get(1).map_err(error)?;
            bytes += project.len() + detail.len();
            if bytes > 1024 * 1024 || result.len() >= 2000 {
                return Err("内容较多，请按项目或搜索词筛选后再生成".into());
            }
            result.push(Line {
                project,
                detail,
                done: row.get(2).map_err(error)?,
            });
        }
        Ok(result)
    }

    fn arrange(&self, change: Change, at: u64) -> Answer<()> {
        let tx = self.db.unchecked_transaction().map_err(error)?;
        let (note, destination) = match change {
            Change::Add { project, detail } => {
                self.get(&project)?;
                let text = detail.trim();
                validate("待办", text, true)?;
                let note = id();
                tx.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed,occurred)
                  VALUES(?1,?2,'note','manual','待办',?3,?4,?4)",params![note,project,text,at]).map_err(error)?;
                (note, Destination::Today)
            }
            Change::Move {
                project,
                note,
                revision,
                position,
                destination,
            } => {
                let current=tx.query_row("SELECT d.position FROM memory_entries e LEFT JOIN day_plan d ON e.id=d.note
                    WHERE e.id=? AND e.project=? AND e.revision=? AND e.kind='note' AND e.title='待办' AND e.done=0",
                    params![note,project,revision], |r|r.get::<_,Option<i64>>(0)).optional().map_err(error)?;
                if current != Some(position) {
                    return Err("这条待办已变化，请按最新内容重试".into());
                }
                (note, destination)
            }
        };
        match destination {
            Destination::Inbox => {
                tx.execute("DELETE FROM day_plan WHERE note=?", [note])
                    .map_err(error)?;
            }
            Destination::First | Destination::Today => {
                let sql = if matches!(destination, Destination::First) {
                    "SELECT coalesce(min(position),0)-1 FROM day_plan"
                } else {
                    "SELECT coalesce(max(position),0)+1 FROM day_plan"
                };
                let position: i64 = tx.query_row(sql, [], |r| r.get(0)).map_err(error)?;
                tx.execute("INSERT INTO day_plan(note,position,planned) VALUES(?,?,?)
                  ON CONFLICT(note) DO UPDATE SET position=excluded.position,planned=excluded.planned",
                  params![note,position,at]).map_err(error)?;
            }
        }
        tx.commit().map_err(error)
    }
}

#[tauri::command]
pub async fn day_recap(window: WebviewWindow, app: AppHandle, query: Query) -> Answer<Vec<Line>> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Workspace>().store()?.recap(query))
        .await
        .map_err(error)?
}
#[tauri::command]
pub async fn day_plan(window: WebviewWindow, app: AppHandle, query: Query) -> Answer<Plan> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Workspace>().store()?.plan(query))
        .await
        .map_err(error)?
}
#[tauri::command]
pub async fn arrange(window: WebviewWindow, app: AppHandle, change: Change) -> Answer<()> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Workspace>().store()?.arrange(change, now())?;
        changed(&app);
        Ok(())
    })
    .await
    .map_err(error)?
}

#[cfg(test)]
mod tests {
    use super::{super::tests::add, *};
    use crate::workspace::tests::Temp;
    fn query(project: Option<String>) -> Query {
        Query {
            project,
            from: now() - 7200,
            until: now() + 79200,
            offsets: [0; 3],
            search: String::new(),
        }
    }
    fn move_to(item: &Item, destination: Destination) -> Change {
        Change::Move {
            project: item.entry.project.clone().unwrap(),
            note: item.entry.id.clone(),
            position: item.position,
            revision: item.entry.revision,
            destination,
        }
    }
    fn flip(item: &Item) -> Edit {
        Edit::Toggle {
            id: item.entry.id.clone(),
            revision: item.entry.revision,
        }
    }
    #[test]
    fn schedule_survives_restart_stale_clicks_and_completion_undo() {
        let dir = Temp::new();
        let other = Temp::new();
        let ws = Workspace::new(Some(&dir.0)).unwrap();
        let a = add(&ws, &dir.0);
        let b = add(&ws, &other.0);
        let s = ws.store().unwrap();
        for p in [&a, &b] {
            s.arrange(
                Change::Add {
                    project: p.clone(),
                    detail: format!("安排 {p}"),
                },
                now() - 86400,
            )
            .unwrap();
        }
        let view = s.plan(query(None)).unwrap();
        assert_eq!(view.today.total, 2);
        let second = &view.today.items[1];
        assert!(second.planned.unwrap() < query(None).from);
        s.arrange(move_to(second, Destination::First), now())
            .unwrap();
        assert!(s
            .arrange(move_to(second, Destination::Inbox), now())
            .is_err());
        drop(s);
        drop(ws);
        let ws = Workspace::new(Some(&dir.0)).unwrap();
        let mut s = ws.store().unwrap();
        let first = &s.plan(query(None)).unwrap().today.items[0];
        assert_eq!(first.entry.project.as_ref(), Some(&b));
        assert_eq!(s.plan(query(Some(a.clone()))).unwrap().today.total, 1);
        s.edit_memory(flip(first)).unwrap();
        let done = s.plan(query(None)).unwrap();
        assert_eq!((done.today.total, done.finished.total), (1, 1));
        let mut next = query(None);
        next.from += 86400;
        next.until += 86400;
        assert_eq!(s.plan(next).unwrap().finished.total, 0);
        s.edit_memory(flip(&done.finished.items[0])).unwrap();
        let restored = &s.plan(query(None)).unwrap().today.items[0];
        assert_eq!(restored.entry.id, first.entry.id);
        s.arrange(move_to(restored, Destination::Inbox), now())
            .unwrap();
        assert_eq!(s.plan(query(None)).unwrap().inbox.total, 1);
        s.remove(&a, 1).unwrap();
        assert_eq!(s.plan(query(None)).unwrap().today.total, 0);
        assert_eq!(
            s.db.query_row("SELECT count(*) FROM day_plan", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
    #[test]
    fn paging_and_project_guards_preserve_notes_and_report_revisions() {
        let dir = Temp::new();
        let ws = Workspace::new(Some(&dir.0)).unwrap();
        let p = add(&ws, &dir.0);
        let s = ws.store().unwrap();
        for i in 0..15 {
            s.edit_memory(Edit::Note {
                project: p.clone(),
                title: "待办".into(),
                detail: format!("条目 {i}"),
                ticket: false,
            })
            .unwrap();
        }
        let mut q = query(None);
        q.offsets[0] = usize::MAX;
        let inbox = s.plan(q).unwrap().inbox;
        assert_eq!((inbox.total, inbox.offset, inbox.items.len()), (15, 12, 3));
        let item = &inbox.items[0];
        let mut wrong = move_to(item, Destination::Today);
        if let Change::Move { project, .. } = &mut wrong {
            *project = "other".into();
        }
        assert!(s.arrange(wrong, now()).is_err());
        s.arrange(move_to(item, Destination::Today), now()).unwrap();
        let mut q = query(None);
        q.search = item.entry.detail.clone();
        let planned = s.plan(q).unwrap();
        let row = &planned.today.items[0].entry;
        assert_eq!(row.revision, item.entry.revision);
        assert_eq!(row.detail, item.entry.detail);
        s.edit_memory(Edit::Update {
            id: row.id.clone(),
            revision: row.revision,
            title: "笔记".into(),
            detail: "已转笔记".into(),
        })
        .unwrap();
        assert_eq!(s.plan(query(None)).unwrap().today.total, 0);
        assert!(s
            .arrange(
                Change::Add {
                    project: p,
                    detail: " ".into()
                },
                now()
            )
            .is_err());
    }
    #[test]
    fn recap_obeys_scope_and_day_but_not_pagination() {
        let dir = Temp::new();
        let other = Temp::new();
        let ws = Workspace::new(Some(&dir.0)).unwrap();
        let p = add(&ws, &dir.0);
        let b = add(&ws, &other.0);
        let s = ws.store().unwrap();
        for i in 0..15 {
            s.arrange(
                Change::Add {
                    project: p.clone(),
                    detail: format!("手册 {i}"),
                },
                now(),
            )
            .unwrap();
        }
        s.arrange(
            Change::Add {
                project: b,
                detail: "其他项目".into(),
            },
            now(),
        )
        .unwrap();
        s.edit_memory(Edit::Note {
            project: p.clone(),
            ticket: false,
            title: "待办".into(),
            detail: "尚未安排".into(),
        })
        .unwrap();
        let mut q = query(Some(p));
        s.edit_memory(flip(&s.plan(query(None)).unwrap().today.items[0]))
            .unwrap();
        q.offsets[1] = 12;
        let all = s.recap(q).unwrap();
        assert_eq!(all.len(), 15);
        assert!(all[0].done && all.iter().all(|x| x.detail.starts_with("手册")));
        let mut q = query(None);
        q.search = "手册 0".into();
        assert_eq!(s.recap(q).unwrap().len(), 1);
        let mut q = query(None);
        q.from += 86400;
        q.until += 86400;
        assert!(s.recap(q).unwrap().iter().all(|x| !x.done));
    }
}
