use super::*;
use rusqlite::OptionalExtension;

const LENGTH: u64 = 25 * 60;

#[derive(Serialize, Debug)]
pub struct Session {
    token: String,
    project: String,
    task: String,
    remaining: u64,
    since: Option<u64>,
}

impl Session {
    fn left(&self, at: u64) -> u64 {
        self.remaining
            .saturating_sub(at.saturating_sub(self.since.unwrap_or(at)))
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Start {
        project: String,
        task: String,
    },
    FromTodo {
        project: String,
        note: String,
        revision: u64,
    },
    Pause {
        token: String,
    },
    Resume {
        token: String,
    },
    Record {
        token: String,
    },
    Discard {
        token: String,
    },
}

impl Store {
    pub(in crate::workspace) fn focus(&self) -> Answer<Option<Session>> {
        self.db
            .query_row(
                "SELECT token,project,task,remaining,since FROM focus_session WHERE singleton=1",
                [],
                |r| {
                    Ok(Session {
                        token: r.get(0)?,
                        project: r.get(1)?,
                        task: r.get(2)?,
                        remaining: r.get(3)?,
                        since: r.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(error)
    }

    fn change_focus(&self, request: Request, at: u64) -> Answer<()> {
        let tx = self.db.unchecked_transaction().map_err(error)?;
        let current = self.focus()?;
        let request = if let Request::FromTodo {
            project,
            note,
            revision,
        } = request
        {
            // Never copy a stale title or another project's text into a timer.
            let task: String = tx
                .query_row(
                    "SELECT detail FROM memory_entries
             WHERE id=? AND project=? AND revision=? AND done=0 AND kind='note' AND title='待办'",
                    params![note, project, revision],
                    |row| row.get(0),
                )
                .optional()
                .map_err(error)?
                .ok_or("待办已变化，请刷新后重试")?;
            let line = task.split_whitespace().collect::<Vec<_>>().join(" ");
            let task = if line.chars().count() > 160 {
                format!("{}…", line.chars().take(159).collect::<String>())
            } else {
                line
            };
            Request::Start { project, task }
        } else {
            request
        };
        match request {
            Request::FromTodo { .. } => unreachable!(),
            Request::Start { project, task } => {
                self.get(&project)?;
                if current.is_some() {
                    return Err("已有专注，请先处理当前计时".into());
                }
                let task = task.trim();
                if task.chars().count() > 160 || task.contains(['\n', '\r', '\0']) {
                    return Err("请用一行写下本次专注内容，最多 160 字".into());
                }
                tx.execute("INSERT INTO focus_session(singleton,token,project,task,remaining,since) VALUES(1,?,?,?,?,?)",
                  params![id(),project,task,LENGTH,at]).map_err(error)?;
            }
            Request::Pause { ref token }
            | Request::Resume { ref token }
            | Request::Record { ref token }
            | Request::Discard { ref token } => {
                let previous = current
                    .filter(|s| s.token == *token)
                    .ok_or("计时已变化，请刷新后重试")?;
                let left = previous.left(at);
                match request {
                    Request::Pause { .. } if left > 0 && previous.since.is_some() => {
                        tx.execute(
                            "UPDATE focus_session SET token=?,remaining=?,since=NULL",
                            params![id(), left],
                        )
                        .map_err(error)?;
                    }
                    Request::Resume { .. } if previous.since.is_none() => {
                        tx.execute(
                            "UPDATE focus_session SET token=?,since=?",
                            params![id(), at],
                        )
                        .map_err(error)?;
                    }
                    Request::Discard { .. } | Request::Record { .. } => {
                        if matches!(request, Request::Record { .. }) {
                            if left != 0 {
                                return Err("本次专注还未结束".into());
                            }
                            let mut detail = String::from("专注 25 分钟");
                            if !previous.task.is_empty() {
                                detail.push_str(" · ");
                                detail.push_str(&previous.task);
                            }
                            Entry {
                                kind: "note",
                                source: "manual",
                                title: "笔记",
                                detail: &detail,
                                observed: at,
                                occurred: previous
                                    .since
                                    .map(|t| t.saturating_add(previous.remaining)),
                                since: None,
                            }
                            .insert(&tx, &previous.project)?;
                        }
                        tx.execute("DELETE FROM focus_session", []).map_err(error)?;
                    }
                    _ => return Err("计时状态已变化，请重试".into()),
                }
            }
        }
        tx.commit().map_err(error)
    }
}

#[tauri::command]
pub async fn focus_session(window: WebviewWindow, app: AppHandle, request: Request) -> Answer<()> {
    permit(window.label(), "memory")?;
    let record = matches!(request, Request::Record { .. });
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Workspace>()
            .store()?
            .change_focus(request, now())?;
        if record {
            changed(&app);
        }
        Ok(())
    })
    .await
    .map_err(error)?
}

#[cfg(test)]
mod tests {
    use super::{super::tests::add, Request::*, Workspace};
    use crate::workspace::tests::Temp;

    #[test]
    fn paused_session_survives_restart_and_records_once_against_original_project() {
        let root = Temp::new();
        let other = Temp::new();
        let ws = Workspace::new(Some(&root.0)).unwrap();
        let a = add(&ws, &root.0);
        let b = add(&ws, &other.0);
        let mut s = ws.store().unwrap();
        s.change_focus(
            Start {
                project: a.clone(),
                task: " 排版 ".into(),
            },
            100,
        )
        .unwrap();
        let first = s.focus().unwrap().unwrap();
        assert_eq!(first.left(1), 1500);
        assert!(s
            .change_focus(
                Start {
                    project: b.clone(),
                    task: String::new()
                },
                105
            )
            .is_err());
        assert!(s
            .change_focus(
                Record {
                    token: first.token.clone()
                },
                106
            )
            .is_err());
        s.select(&b).unwrap();
        s.change_focus(
            Pause {
                token: first.token.clone(),
            },
            130,
        )
        .unwrap();
        assert!(s.overview(false).unwrap().focus.is_none());
        assert!(s.current_only().unwrap().focus.is_none());
        drop(s);
        drop(ws);
        let ws = Workspace::new(Some(&root.0)).unwrap();
        let s = ws.store().unwrap();
        let paused = s.overview(true).unwrap().focus.unwrap();
        assert_eq!(paused.left(9999), 1470);
        assert!(s.change_focus(Discard { token: first.token }, 500).is_err());
        s.change_focus(
            Resume {
                token: paused.token,
            },
            500,
        )
        .unwrap();
        let token = s.focus().unwrap().unwrap().token;
        assert!(s
            .change_focus(
                Record {
                    token: token.clone()
                },
                1969
            )
            .is_err());
        assert!(s
            .change_focus(
                Pause {
                    token: token.clone()
                },
                1970
            )
            .is_err());
        s.change_focus(
            Record {
                token: token.clone(),
            },
            2000,
        )
        .unwrap();
        assert!(s.change_focus(Record { token }, 2001).is_err());
        let row:(String,String,u64,u64,i64)=s.db.query_row("SELECT project,detail,occurred,observed,count(*) FROM memory_entries WHERE kind='note'",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap();
        assert_eq!(row, (a, "专注 25 分钟 · 排版".into(), 1970, 2000, 1));
        assert!(s.focus().unwrap().is_none());
    }

    #[test]
    fn failed_record_is_recoverable_and_deleted_projects_leave_no_session() {
        let root = Temp::new();
        let ws = Workspace::new(Some(&root.0)).unwrap();
        let a = add(&ws, &root.0);
        let mut s = ws.store().unwrap();
        let start = |task: &str| Start {
            project: a.clone(),
            task: task.into(),
        };
        assert!(s.change_focus(start(&"字".repeat(161)), 1).is_err());
        s.change_focus(start("练习"), 1).unwrap();
        let token = s.focus().unwrap().unwrap().token;
        s.db.execute_batch("CREATE TRIGGER fail_note BEFORE INSERT ON memory_entries WHEN NEW.kind='note' BEGIN SELECT RAISE(ABORT,'full'); END;").unwrap();
        assert!(s
            .change_focus(
                Record {
                    token: token.clone()
                },
                2000
            )
            .is_err());
        assert_eq!(s.focus().unwrap().unwrap().token, token);
        s.change_focus(
            Discard {
                token: token.clone(),
            },
            2001,
        )
        .unwrap();
        s.change_focus(start(""), 2002).unwrap();
        assert!(s.change_focus(Discard { token }, 2003).is_err());
        s.remove(&a, 1).unwrap();
        assert!(s.focus().unwrap().is_none());
        assert!(s.change_focus(start(""), 2004).is_err());
    }
    #[test]
    fn task_timer_rechecks_the_note_and_never_marks_it_done() {
        let dir = Temp::new();
        let ws = Workspace::new(Some(&dir.0)).unwrap();
        let p = add(&ws, &dir.0);
        let s = ws.store().unwrap();
        s.edit_memory(super::Edit::Note {
            project: p.clone(),
            title: "待办".into(),
            detail: "多行\n".to_owned() + &"正".repeat(220),
            ticket: false,
        })
        .unwrap();
        let note: String =
            s.db.query_row(
                "SELECT id FROM memory_entries WHERE title='待办'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let start = |project: String, revision: u64| FromTodo {
            project,
            revision,
            note: note.clone(),
        };
        assert!(s.change_focus(start("other".into(), 1), 0).is_err());
        assert!(s.change_focus(start(p.clone(), 2), 0).is_err());
        s.change_focus(start(p.clone(), 1), 0).unwrap();
        let timer = s.focus().unwrap().unwrap();
        assert_eq!(timer.task.chars().count(), 160);
        assert!(timer.task.starts_with("多行 正") && timer.task.ends_with('…'));
        assert_eq!(s.card(Some(&p), true).unwrap().pending, 1);
    }
}
