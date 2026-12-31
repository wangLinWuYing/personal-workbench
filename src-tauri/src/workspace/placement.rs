use super::{
    handoff::Choice,
    model::{self, Kind, Target},
    native, paths,
    store::Store,
    Workspace,
};
use crate::{error, permit, Answer};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};

pub(super) fn init(db: &Connection) -> Answer<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS window_layout(
 project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
 key TEXT NOT NULL, frame TEXT NOT NULL, revision TEXT NOT NULL,
 PRIMARY KEY(project,key));
 CREATE TEMP TABLE IF NOT EXISTS window_undo(project TEXT NOT NULL,key TEXT NOT NULL, frame TEXT NOT NULL,PRIMARY KEY(project,key));").map_err(error)
}
#[derive(Debug, Serialize, Deserialize, Clone)]
struct Frame {
    screen: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    window: String,
    fallback: bool,
}
impl Frame {
    fn validate(&self) -> Answer<()> {
        if self.screen.is_empty()
            || self.screen.len() > 100
            || self.window.len() > 120
            || ![self.x, self.y, self.w, self.h]
                .iter()
                .all(|n| n.is_finite() && n.abs() <= 16.)
            || self.w <= 0.
            || self.h <= 0.
        {
            return Err("无法读取有效的窗口大小".into());
        }
        Ok(())
    }
    fn saved(mut self) -> Answer<String> {
        self.validate()?;
        self.window.clear();
        self.fallback = false;
        serde_json::to_string(&self).map_err(error)
    }
}
#[derive(Serialize)]
struct Row {
    key: String,
    name: String,
    source: String,
    frame: Option<Frame>,
    revision: String,
    undo: bool,
}
#[derive(Serialize)]
pub struct View {
    rows: Vec<Row>,
    trusted: bool,
    message: String,
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Read,
    Capture,
    Apply,
    Undo,
    Forget,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    action: Action,
    key: String,
    revision: String,
}
fn available(s: &Store, project: &str) -> Answer<Vec<Choice>> {
    s.ensure_current("main", project, true)?;
    Ok(s.targets(project, false)?
        .into_iter()
        .filter(|c| !matches!(c.target.kind, Kind::Web | Kind::Root))
        .collect())
}
fn read(s: &Store, project: &str, message: String) -> Answer<View> {
    let mut rows = vec![];
    for choice in available(s, project)? {
        let key = &choice.key;
        let saved: Option<(String, String)> =
            s.db.query_row(
                "SELECT frame,revision FROM window_layout WHERE project=? AND key=?",
                params![project, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(error)?;
        let (frame, revision) = match saved {
            Some((raw, rev)) => {
                let f: Frame = serde_json::from_str(&raw).map_err(error)?;
                f.validate()?;
                (Some(f), rev)
            }
            None => (None, String::new()),
        };
        let undo = frame.is_some()
            && s.db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM window_undo WHERE project=? AND key=?)",
                    params![project, key],
                    |r| r.get(0),
                )
                .map_err(error)?;
        rows.push(Row {
            key: choice.key,
            name: choice.name,
            source: choice.source,
            frame,
            revision,
            undo,
        });
    }
    Ok(View {
        rows,
        trusted: native::trusted(),
        message,
    })
}
fn plan(s: &Store, id: &str, r: &Request) -> Answer<(Target, String)> {
    let c = available(s, id)?
        .into_iter()
        .find(|x| x.key == r.key)
        .ok_or("目标已移除")?;
    if s.get(id)?.busy() {
        return Err("请等项目启动完成".into());
    }
    let saved: Option<(String, String)> =
        s.db.query_row(
            "SELECT revision,frame FROM window_layout WHERE project=? AND key=?",
            params![id, r.key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(error)?;
    let (revision, mut value) = saved.unwrap_or_default();
    if r.revision != revision || (revision.is_empty() && r.action != Action::Capture) {
        return Err("位置已变化，请重新预览".into());
    }
    if r.action == Action::Undo {
        value =
            s.db.query_row(
                "SELECT frame FROM window_undo WHERE project=? AND key=?",
                params![id, r.key],
                |row| row.get(0),
            )
            .optional()
            .map_err(error)?
            .ok_or("没有本次会话的撤销记录")?;
    }
    if matches!(r.action, Action::Undo | Action::Apply) {
        let f: Frame = serde_json::from_str(&value).map_err(error)?;
        f.validate()?;
        if (r.action == Action::Undo) == f.window.is_empty() {
            return Err("窗口标识无效".into());
        }
    } else {
        value.clear()
    }
    Ok((c.target, value))
}
fn record(s: &Store, id: &str, r: &Request, previous: Option<Frame>) -> Answer<String> {
    let tx = s.db.unchecked_transaction().map_err(error)?;
    let fallback = previous.as_ref().is_some_and(|x| x.fallback);
    let msg = match r.action {
        Action::Read => return Err("无效操作".into()),
        Action::Forget => {
            tx.execute(
                "DELETE FROM window_layout WHERE project=? AND key=?",
                params![id, r.key],
            )
            .map_err(error)?;
            "已忘记位置"
        }
        Action::Capture => {
            tx.execute(
                "INSERT OR REPLACE INTO window_layout VALUES(?,?,?,?)",
                params![
                    id,
                    r.key,
                    previous.ok_or("没有可用的窗口")?.saved()?,
                    model::id()
                ],
            )
            .map_err(error)?;
            "已记住此窗口的位置"
        }
        Action::Apply => {
            let f = previous.ok_or("缺少原位置")?;
            f.validate()?;
            if f.window.is_empty() {
                return Err("缺少窗口标识".into());
            }
            tx.execute(
                "INSERT OR REPLACE INTO window_undo VALUES(?,?,?)",
                params![id, r.key, serde_json::to_string(&f).map_err(error)?],
            )
            .map_err(error)?;
            "已恢复，可在退出前撤销"
        }
        Action::Undo => "已撤销",
    };
    if r.action != Action::Apply {
        tx.execute(
            "DELETE FROM window_undo WHERE project=? AND key=?",
            params![id, r.key],
        )
        .map_err(error)?;
    }
    tx.commit().map_err(error)?;
    Ok(format!(
        "{}{}",
        msg,
        if fallback {
            " · 原屏幕已断开，已移至主屏"
        } else {
            ""
        }
    ))
}
fn perform(ws: &Workspace, id: &str, r: Request) -> Answer<View> {
    if r.action == Action::Read {
        return read(&*ws.store()?, id, String::new());
    }
    let _guard = ws
        .launcher
        .try_lock()
        .map_err(|_| "正在处理另一个窗口操作")?;
    let (target, value) = plan(&*ws.store()?, id, &r)?;
    let frame = if r.action == Action::Forget {
        None
    } else {
        if !native::trusted() {
            return Err("窗口控制不可用，仍可继续工作".into());
        }
        paths::preflight(&target)?;
        plan(&*ws.store()?, id, &r)?;
        Some(serde_json::from_str(&native::place(&target, &value)?).map_err(error)?)
    };
    let s = ws.store()?;
    if r.action == Action::Capture {
        plan(&s, id, &r)?;
    }
    let msg = record(&s, id, &r, frame)?;
    read(&s, id, msg)
}
#[tauri::command]
pub async fn placement(
    window: WebviewWindow,
    app: AppHandle,
    project: String,
    request: Request,
) -> Answer<View> {
    permit(window.label(), "edit")?;
    tauri::async_runtime::spawn_blocking(move || {
        perform(&app.state::<Workspace>(), &project, request)
    })
    .await
    .map_err(error)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{draft, store};
    fn sample() -> Frame {
        Frame {
            screen: "external".into(),
            x: 0.5,
            y: 0.,
            w: 0.5,
            h: 1.,
            window: "pid-and-handle".into(),
            fallback: false,
        }
    }
    #[test]
    fn layout_is_scoped_and_undo_is_consumed_once() {
        let mut s = store();
        let a = s.save(None, 0, draft(), false).unwrap();
        let key = read(&s, &a, String::new()).unwrap().rows[0].key.clone();
        let mut r = Request {
            action: Action::Capture,
            key,
            revision: String::new(),
        };
        record(&s, &a, &r, Some(sample())).unwrap();
        assert!(plan(&s, &a, &r).is_err());
        let v = read(&s, &a, String::new()).unwrap();
        assert!(v.rows[0].frame.as_ref().unwrap().window.is_empty());
        r.revision = v.rows[0].revision.clone();
        r.action = Action::Apply;
        assert!(!plan(&s, &a, &r).unwrap().1.contains("pid-and-handle"));
        record(&s, &a, &r, Some(sample())).unwrap();
        r.action = Action::Undo;
        let mut c = draft();
        c.root = "/example/other".into();
        let b = s.save(None, 0, c, false).unwrap();
        assert!(plan(&s, &a, &r).is_err());
        assert!(plan(&s, &b, &r).is_err());
        s.select(&a).unwrap();
        assert!(plan(&s, &a, &r).unwrap().1.contains("pid-and-handle"));
        record(&s, &a, &r, Some(sample())).unwrap();
        assert!(plan(&s, &a, &r).is_err());
        s.remove(&a, s.get(&a).unwrap().revision).unwrap();
        assert_eq!(
            s.db.query_row("SELECT count(*) FROM window_layout", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
    #[test]
    fn invalid_and_unbounded_frames_are_refused() {
        let mut f = sample();
        f.y = f64::NAN;
        assert!(f.validate().is_err());
        let mut f = sample();
        f.w = 0.;
        assert!(f.saved().is_err());
    }
}
