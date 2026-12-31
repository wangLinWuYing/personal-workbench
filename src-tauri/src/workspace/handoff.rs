use super::{
    library,
    model::{self, Kind, Target},
    native, paths,
    store::Store,
    Workspace,
};
use crate::{error, permit, Answer};
use base64::prelude::*;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Read {},
    Save {
        keys: Vec<String>,
        detail: String,
    },
    Open {
        note: String,
        keys: Vec<String>,
        manual: bool,
    },
}
#[derive(Serialize, Clone)]
pub(super) struct Choice {
    pub key: String,
    pub name: String,
    pub source: String,
    #[serde(skip)]
    pub target: Target,
}
#[derive(Serialize)]
struct Pin {
    key: String,
    name: String,
    state: String,
    changed: bool,
}
#[derive(Default, Serialize)]
pub struct View {
    options: Vec<Choice>,
    pins: Vec<Pin>,
    note: Option<String>,
    detail: String,
    messages: Vec<String>,
}
struct Stored {
    key: String,
    identity: String,
    modified: String,
}
fn stamp(t: &Target) -> Answer<(String, String)> {
    paths::preflight(t)?;
    if t.kind == Kind::Web {
        return Ok((String::new(), String::new()));
    }
    let meta = fs::metadata(&t.path).map_err(error)?;
    let time = meta
        .modified()
        .map_err(error)?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(error)?;
    Ok((
        library::scan::identity(&meta, &t.path),
        format!("{}:{}", time.as_nanos(), meta.len()),
    ))
}
fn check(c: Option<&Choice>, old: &Stored) -> Pin {
    let mut pin = Pin {
        key: old.key.clone(),
        name: "关联已移除".into(),
        state: "已失效".into(),
        changed: false,
    };
    if let Some(c) = c {
        pin.name = c.name.clone();
        pin.state = match stamp(&c.target) {
            Err(_) => "离线或不可用",
            Ok((identity, _)) if identity != old.identity => "文件已替换",
            Ok((_, modified)) => {
                pin.changed = modified != old.modified;
                match native::presence(&c.target) {
                    Some(true) => "已打开",
                    Some(false) => "可补开",
                    None => "待确认",
                }
            }
        }
        .into();
    }
    pin
}
type Attached = (String, String, Vec<Stored>);
impl Store {
    pub(super) fn targets(&self, id: &str, include_media: bool) -> Answer<Vec<Choice>> {
        let p = self.get(id)?;
        let mut all = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |t: &Target, name: String, source: &str| {
            let target = t.resolved(&p.config.root);
            let key = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(paths::fingerprint(&target)));
            if seen.insert(key.clone()) {
                all.push(Choice {
                    key,
                    name,
                    source: source.into(),
                    target,
                })
            }
        };
        add(&Target::root(), "主文件夹".into(), "目录");
        for r in &p.config.resources {
            add(&r.target, r.name.clone(), "关联资源")
        }
        for plan in &p.config.plans {
            for t in &plan.targets {
                add(t, t.label(), &plan.name)
            }
        }
        if let Some(run) = &p.run {
            for item in &run.items {
                if item.status.success() {
                    add(&item.target, item.target.label(), "上次启动")
                }
            }
        }
        if !include_media {
            return Ok(all);
        }
        let mut q=self.db.prepare("SELECT m.asset,p.path FROM media_links m JOIN media_paths p ON p.asset=m.asset JOIN media_roots r ON r.id=p.source WHERE m.project=?1 ORDER BY r.problem IS NOT NULL,p.modified DESC,p.path").map_err(error)?;
        let mut rows = q.query([id]).map_err(error)?;
        let mut assets = HashSet::<String>::new();
        while let Some(r) = rows.next().map_err(error)? {
            if !assets.insert(r.get(0).map_err(error)?) {
                continue;
            }
            let path: String = r.get(1).map_err(error)?;
            add(
                &Target {
                    kind: Kind::File,
                    path: path.clone(),
                    app: None,
                },
                paths::leaf(&path),
                "项目素材",
            )
        }
        Ok(all)
    }
    fn options(&self, id: &str) -> Answer<Vec<Choice>> {
        self.targets(id, true)
    }
    fn attached(&self, id: &str) -> Answer<Option<Attached>> {
        self.get(id)?;
        let latest:Option<(String,String)>=self.db.query_row("SELECT e.id,e.detail FROM memory_entries e WHERE e.project=? AND e.kind='note' AND e.title='待办' AND e.done=0 AND EXISTS(SELECT 1 FROM ticket_pins t WHERE t.note=e.id AND t.project=e.project) ORDER BY e.observed DESC,e.rowid DESC LIMIT 1",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(error)?;
        let Some((note, detail)) = latest else {
            return Ok(None);
        };
        let mut q=self.db.prepare("SELECT key,identity,modified FROM ticket_pins WHERE note=? AND project=? ORDER BY rowid").map_err(error)?;
        let pins = q
            .query_map(params![note, id], |r| {
                Ok(Stored {
                    key: r.get(0)?,
                    identity: r.get(1)?,
                    modified: r.get(2)?,
                })
            })
            .map_err(error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        Ok(Some((note, detail, pins)))
    }
    fn save_pins(&self, id: &str, detail: &str, pins: &[Stored]) -> Answer<()> {
        if detail.trim().is_empty()
            || detail.chars().count() > 12000
            || detail.contains('\0')
            || pins.is_empty()
            || pins.len() > 12
        {
            return Err("请填写待办，最多带上 12 项资料".into());
        }
        let allowed = self.options(id)?;
        let tx = self.db.unchecked_transaction().map_err(error)?;
        let note = model::id();
        tx.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed,occurred) VALUES(?1,?2,'note','manual','待办',?3,?4,?4)",params![note,id,detail.trim(),model::now()]).map_err(error)?;
        for pin in pins {
            if !allowed.iter().any(|c| c.key == pin.key) {
                return Err("项目资料已变更，请刷新".into());
            }
            tx.execute(
                "INSERT INTO ticket_pins VALUES(?,?,?,?,?)",
                params![note, id, pin.key, pin.identity, pin.modified],
            )
            .map_err(error)?;
        }
        tx.execute(
            "DELETE FROM local_drafts WHERE project=? AND ticket=1 AND detail=?",
            params![id, detail],
        )
        .map_err(error)?;
        tx.commit().map_err(error)
    }
}
fn perform(ws: &Workspace, id: &str, req: Request) -> Answer<View> {
    let options = ws.store()?.options(id)?;
    let lookup = |key: &str| options.iter().find(|c| c.key == key);
    let mut view = View::default();
    match req {
        Request::Read {} => {
            let saved = ws.store()?.attached(id)?;
            if let Some((note, detail, pins)) = saved {
                view.note = Some(note);
                view.detail = detail;
                for old in pins {
                    view.pins.push(check(lookup(&old.key), &old))
                }
            }
            view.options = options;
        }
        Request::Save { keys, detail } => {
            if keys.len() > 12 {
                return Err("每张票最多 12 项".into());
            }
            let mut pins = vec![];
            for key in keys {
                let c = lookup(&key).ok_or("资料已移除")?;
                let (identity, modified) = stamp(&c.target)?;
                pins.push(Stored {
                    key,
                    identity,
                    modified,
                })
            }
            ws.store()?.save_pins(id, &detail, &pins)?;
        }
        Request::Open { note, keys, manual } => {
            if keys.is_empty() || keys.len() > 12 || (manual && keys.len() != 1) {
                return Err("请选择有效资料".into());
            }
            let _guard = ws.launcher.try_lock().map_err(|_| "其他目标正在启动")?;
            let mut seen = HashSet::new();
            for key in keys {
                if !seen.insert(key.clone()) {
                    continue;
                }
                let Some((_, _, pins)) = ws.store()?.attached(id)?.filter(|x| x.0 == note) else {
                    return Err("车票已变化，请重新查看".into());
                };
                let old = pins.iter().find(|p| p.key == key).ok_or("资料已移除")?;
                let c = lookup(&key).ok_or("请重新关联资料")?;
                let pin = check(Some(c), old);
                let result = if pin.state == "可补开" || (manual && pin.state == "待确认") {
                    let valid = ws
                        .store()?
                        .options(id)?
                        .iter()
                        .any(|item| item.key == key && item.target == c.target);
                    if !valid {
                        return Err("资料已变更，请重新查看".into());
                    }
                    native::launch(&c.target, None, manual).message
                } else {
                    pin.state
                };
                view.messages.push(format!("{} · {result}", pin.name))
            }
        }
    }
    Ok(view)
}
#[tauri::command]
pub async fn ticket(
    window: WebviewWindow,
    app: AppHandle,
    project: String,
    request: Request,
) -> Answer<View> {
    permit(window.label(), "memory")?;
    tauri::async_runtime::spawn_blocking(move || {
        let save = matches!(request, Request::Save { .. });
        let v = perform(&app.state::<Workspace>(), &project, request)?;
        if save {
            super::memory::changed(&app)
        }
        Ok(v)
    })
    .await
    .map_err(error)?
}

#[cfg(test)]
#[test]
fn invalid_refs_rollback_and_removal_forgets_pins() {
    use super::tests::{draft, store};
    let mut s = store();
    let a = s.save(None, 0, draft(), false).unwrap();
    let b = s
        .save(
            None,
            0,
            model::Config {
                root: "/example/other".into(),
                ..draft()
            },
            false,
        )
        .unwrap();
    let pin = |key: String| Stored {
        key,
        identity: "".into(),
        modified: "".into(),
    };
    let key = s.options(&a).unwrap()[0].key.clone();
    assert!(s.save_pins(&b, "错误", &[pin(key.clone())]).is_err());
    assert!(s
        .save_pins(&a, "重复", &[pin(key.clone()), pin(key.clone())])
        .is_err());
    assert!(s.attached(&a).unwrap().is_none());
    s.save_pins(&a, "接着做", &[pin(key)]).unwrap();
    assert_eq!(s.attached(&a).unwrap().unwrap().1, "接着做");
    assert!(s.attached(&b).unwrap().is_none());
    s.remove(&a, 1).unwrap();
    assert_eq!(
        s.db.query_row("SELECT count(*) FROM ticket_pins", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        0
    );
}
