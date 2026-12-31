use super::*;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    project: String,
    ticket: bool,
    title: String,
    detail: String,
}
impl Store {
    fn draft_rows(&self) -> Answer<Vec<Draft>> {
        let mut q = self
            .db
            .prepare("SELECT project,ticket,title,detail FROM local_drafts")
            .map_err(error)?;
        let rows = q
            .query_map([], |r| {
                Ok(Draft {
                    project: r.get(0)?,
                    ticket: r.get(1)?,
                    title: r.get(2)?,
                    detail: r.get(3)?,
                })
            })
            .map_err(error)?;
        rows.collect::<Result<_, _>>().map_err(error)
    }
    fn write_draft(&self, d: Draft) -> Answer<()> {
        self.get(&d.project)?;
        if d.detail.is_empty() {
            self.db
                .execute(
                    "DELETE FROM local_drafts WHERE project=? AND ticket=?",
                    params![d.project, d.ticket],
                )
                .map_err(error)?;
        } else {
            validate(&d.title, &d.detail, true)?;
            if d.ticket && d.title != "待办" {
                return Err("车票仅支持待办".into());
            }
            self.db.execute("INSERT INTO local_drafts(project,ticket,title,detail) VALUES(?,?,?,?)
              ON CONFLICT(project,ticket) DO UPDATE SET title=excluded.title,detail=excluded.detail",
              params![d.project,d.ticket,d.title,d.detail]).map_err(error)?;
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
