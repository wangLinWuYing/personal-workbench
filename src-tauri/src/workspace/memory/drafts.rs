use super::*;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    project: String,
    ticket: bool,
    title: String,
    detail: String,
    #[serde(default)]
    keys: Vec<String>,
}
impl Store {
    fn draft_rows(&self) -> Answer<Vec<Draft>> {
        let mut q = self
            .db
            .prepare("SELECT project,ticket,title,detail,pins FROM local_drafts")
            .map_err(error)?;
        let rows = q
            .query_map([], |r| {
                Ok(Draft {
                    project: r.get(0)?,
                    ticket: r.get(1)?,
                    title: r.get(2)?,
                    detail: r.get(3)?,
                    keys: serde_json::from_str(&r.get::<_, String>(4)?).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            4,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?,
                })
            })
            .map_err(error)?;
        rows.collect::<Result<_, _>>().map_err(error)
    }
    fn write_draft(&self, d: Draft) -> Answer<()> {
        self.get(&d.project)?;
        // Drafts contain only opaque fingerprints. Current authorization and
        // file identity are checked when submitting the ticket.
        let mut seen = std::collections::HashSet::new();
        if (!d.ticket && !d.keys.is_empty())
            || d.keys.len() > 12
            || d.keys.iter().any(|k| {
                k.len() != 43
                    || !k
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    || !seen.insert(k)
            })
        {
            return Err("车票资料无效或重复，请重新选择".into());
        }
        if d.detail.is_empty() && d.keys.is_empty() {
            self.db
                .execute(
                    "DELETE FROM local_drafts WHERE project=? AND ticket=?",
                    params![d.project, d.ticket],
                )
                .map_err(error)?;
        } else {
            if !d.detail.is_empty() {
                validate(&d.title, &d.detail, true)?;
            }
            if d.ticket && d.title != "待办" {
                return Err("车票仅支持待办".into());
            }
            self.db.execute("INSERT INTO local_drafts(project,ticket,title,detail,pins) VALUES(?,?,?,?,?)
              ON CONFLICT(project,ticket) DO UPDATE SET title=excluded.title,detail=excluded.detail,pins=excluded.pins",
              params![d.project,d.ticket,d.title,d.detail,serde_json::to_string(&d.keys).map_err(error)?]).map_err(error)?;
        }
        Ok(())
    }
}

#[tauri::command]
pub fn read_drafts(window: WebviewWindow, app: AppHandle) -> Answer<Vec<Draft>> {
    permit(window.label(), "memory")?;
    app.state::<Workspace>().store()?.draft_rows()
}
#[tauri::command]
pub fn write_draft(window: WebviewWindow, app: AppHandle, draft: Draft) -> Answer<()> {
    permit(window.label(), "memory")?;
    app.state::<Workspace>().store()?.write_draft(draft)
}

#[cfg(test)]
#[test]
fn drafts_survive_restart_and_submit_independently() {
    use crate::workspace::tests::Temp;
    let root = Temp::new();
    let id;
    {
        let ws = Workspace::new(Some(&root.0)).unwrap();
        id = super::tests::add(&ws, &root.0);
        let s = ws.store().unwrap();
        for ticket in [true, false] {
            s.write_draft(Draft {
                project: id.clone(),
                ticket,
                title: "待办".into(),
                detail: "继续".into(),
                keys: vec![],
            })
            .unwrap();
        }
        assert_eq!(s.card(None, false).unwrap().items.len(), 0);
    }
    let ws = Workspace::new(Some(&root.0)).unwrap();
    let mut s = ws.store().unwrap();
    assert_eq!(s.draft_rows().unwrap().len(), 2);
    let submit = |detail: &str| Edit::Note {
        project: id.clone(),
        title: "待办".into(),
        detail: detail.into(),
        ticket: true,
    };
    assert!(s.edit_memory(submit("")).is_err());
    assert_eq!(s.draft_rows().unwrap().len(), 2);
    s.edit_memory(submit("继续")).unwrap();
    let rows = s.draft_rows().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].ticket);
    s.remove(&id, 1).unwrap();
    assert!(s.draft_rows().unwrap().is_empty());
}

#[cfg(test)]
#[test]
fn ticket_choices_survive_restart_and_old_v7_text_migrates() {
    use crate::workspace::tests::Temp;
    let root = Temp::new();
    let id;
    let key = "a".repeat(43);
    {
        let ws = Workspace::new(Some(&root.0)).unwrap();
        id = super::tests::add(&ws, &root.0);
        let s = ws.store().unwrap();
        s.db.execute_batch("ALTER TABLE local_drafts DROP COLUMN pins;")
            .unwrap();
        s.db.execute(
            "INSERT INTO local_drafts VALUES(?,0,'笔记','旧版正文')",
            [&id],
        )
        .unwrap();
    }
    let draft = |ticket, keys| Draft {
        project: id.clone(),
        ticket,
        title: "待办".into(),
        detail: String::new(),
        keys,
    };
    {
        let ws = Workspace::new(Some(&root.0)).unwrap();
        let s = ws.store().unwrap();
        let original = s.draft_rows().unwrap().pop().unwrap();
        assert_eq!(original.detail, "旧版正文");
        assert!(original.keys.is_empty());
        s.write_draft(draft(true, vec![key.clone()])).unwrap();
        assert!(s.write_draft(draft(false, vec![key.clone()])).is_err());
        assert!(s
            .write_draft(draft(true, vec![key.clone(), key.clone()]))
            .is_err());
        assert!(s
            .write_draft(draft(true, vec!["/unexpected/path".into()]))
            .is_err());
    }
    let ws = Workspace::new(Some(&root.0)).unwrap();
    let s = ws.store().unwrap();
    let saved = s
        .draft_rows()
        .unwrap()
        .into_iter()
        .find(|d| d.ticket)
        .unwrap();
    assert_eq!(saved.keys, vec![key]);
    assert!(saved.detail.is_empty());
    s.write_draft(draft(true, vec![])).unwrap();
    assert_eq!(s.draft_rows().unwrap().len(), 1);
}
