use super::*;
use rusqlite::params;
use serde_json::{json, Value};

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Stop,
    Start,
    Wake,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", deny_unknown_fields)]
pub enum Change {
    Refresh {},
    Add {
        path: String,
        custom: bool,
    },
    Favorite {
        id: String,
        on: bool,
    },
    RemoveCustom {
        id: String,
    },
    Grant {
        id: String,
        revision: String,
        always: bool,
    },
    Revoke {
        id: String,
    },
    Dismiss {
        id: String,
    },
    Operate {
        id: String,
        revision: String,
        action: Operation,
    },
}

impl Center {
    fn application(&self, id: &str) -> Answer<Application> {
        self.monitor
            .lock()
            .map_err(error)?
            .apps
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or_else(|| "未找到这个应用".into())
    }
    pub(super) fn change(&self, ws: &Workspace, change: Change) -> Answer<&'static str> {
        let _lock = self.serial.lock().map_err(error)?;
        let operating = matches!(&change, Change::Operate { .. });
        let docker = match &change {
            Change::Grant { id, .. } | Change::Operate { id, .. } => self
                .monitor
                .lock()
                .map_err(error)?
                .view
                .items
                .iter()
                .any(|i| &i.id == id && i.kind == Kind::Docker),
            Change::Refresh {} => true,
            _ => false,
        };
        if docker {
            self.refresh_docker()?;
        }

        if matches!(change, Change::Grant { .. } | Change::Operate { .. }) {
            self.poll(ws)?;
        }
        let message = match change {
            Change::Refresh {} => {
                self.catalog.lock().map_err(error)?.0 = 0;
                "已刷新本机状态"
            }
            Change::Favorite { id, on } => {
                let app = self.application(&id)?;
                let store = ws.store()?;
                store
                    .db
                    .execute(
                        "INSERT INTO center_apps(path,favorite,custom) VALUES(?1,?2,0)
                     ON CONFLICT(path) DO UPDATE SET favorite=excluded.favorite",
                        params![app.path, on],
                    )
                    .map_err(error)?;
                if !on {
                    store
                        .db
                        .execute(
                            "DELETE FROM center_apps WHERE path=?1 AND custom=0",
                            [app.path],
                        )
                        .map_err(error)?;
                    self.catalog.lock().map_err(error)?.0 = 0;
                }
                if on {
                    "已收藏应用"
                } else {
                    "已取消收藏"
                }
            }
            Change::Add { path, custom } => {
                let store = ws.store()?;
                store.choices.check(&path, model::Kind::App)?;
                paths::preflight(&model::Target {
                    kind: model::Kind::App,
                    path: path.clone(),
                    app: None,
                })?;
                store
                    .db
                    .execute(
                        "INSERT INTO center_apps(path,favorite,custom) VALUES(?1,1,?2)
                     ON CONFLICT(path) DO UPDATE SET favorite=1,custom=max(custom,excluded.custom)",
                        params![path, custom],
                    )
                    .map_err(error)?;
                self.catalog.lock().map_err(error)?.0 = 0;
                if custom {
                    "已添加自定义应用，启动后可在后台服务中授权"
                } else {
                    "已添加到收藏"
                }
            }
            Change::RemoveCustom { id } => {
                let app = self.application(&id)?;
                let mut store = ws.store()?;
                let tx = store.db.transaction().map_err(error)?;
                tx.execute("UPDATE center_apps SET custom=0 WHERE path=?1", [&app.path])
                    .map_err(error)?;
                tx.execute(
                    "DELETE FROM center_apps WHERE path=?1 AND favorite=0",
                    [&app.path],
                )
                .map_err(error)?;
                let mut m = self.monitor.lock().map_err(error)?;
                if let Some(row) = m
                    .view
                    .items
                    .iter()
                    .find(|i| i.app && i.kind == Kind::Custom && i.location == app.path)
                    .cloned()
                {
                    tx.execute("DELETE FROM center_grants WHERE id=?1", [&row.id])
                        .map_err(error)?;
                    m.temporary.remove(&row.id);
                    m.intentional.insert(row.id, (row.token, model::now()));
                }
                tx.commit().map_err(error)?;
                self.catalog.lock().map_err(error)?.0 = 0;
                "已移出自定义服务，应用仍保留"
            }
            Change::Grant {
                id,
                revision,
                always,
            } => {
                let mut m = self.monitor.lock().map_err(error)?;
                let item = m.check(&id, &revision)?.clone();
                if item.grant.is_some() {
                    return Err("授权状态已变更".into());
                }
                if always {
                    ws.store()?
                        .db
                        .execute(
                            "INSERT INTO center_grants(id,name) VALUES(?1,?2)",
                            params![id, item.name],
                        )
                        .map_err(error)?;
                    "已永久记住此服务的授权"
                } else {
                    m.temporary.insert(id, item.token);
                    "已授权本次实例"
                }
            }
            Change::Revoke { id } => {
                ws.store()?
                    .db
                    .execute("DELETE FROM center_grants WHERE id=?1", [&id])
                    .map_err(error)?;
                let mut m = self.monitor.lock().map_err(error)?;
                m.temporary.remove(&id);
                for row in &mut m.view.items {
                    if row.id == id {
                        row.grant = None;
                    }
                }
                "已撤销授权，运行状态未改变"
            }
            Change::Dismiss { id } => {
                self.monitor.lock().map_err(error)?.lost.remove(&id);
                "已确认退出提醒"
            }
            Change::Operate {
                id,
                revision,
                action,
            } => {
                self.monitor.lock().map_err(error)?.control(
                    &id,
                    &revision,
                    action,
                    model::now(),
                )?;
                match action {
                    Operation::Stop => "已请求正常停止，请核对状态",
                    Operation::Start => "已请求启动容器",
                    Operation::Wake => "已请求唤起应用",
                }
            }
        };
        if docker && operating {
            self.refresh_docker()?;
        }
        self.poll(ws)?;
        Ok(message)
    }
}

#[tauri::command]
pub async fn center_change(
    window: WebviewWindow,
    app: AppHandle,
    change: Change,
) -> Answer<String> {
    permit(window.label(), "control")?;
    tauri::async_runtime::spawn_blocking(move || {
        let result = app
            .state::<Center>()
            .change(&app.state::<Workspace>(), change);
        Center::changed(&app);
        result.map(String::from)
    })
    .await
    .map_err(error)?
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Read {
    Summary {},
    Apps {},
    History { id: String },
    Permissions {},
}
#[tauri::command]
pub async fn center_read(window: WebviewWindow, app: AppHandle, query: Read) -> Answer<Value> {
    let main = window.label() == "main";
    if !main
        && !matches!(
            (window.label(), &query),
            ("service", Read::Summary {}) | ("quick", Read::Apps {})
        )
    {
        return Err("当前窗口无权读取此数据".into());
    }
    tauri::async_runtime::spawn_blocking(move || read(&app, main, query))
        .await
        .map_err(error)?
}
fn read(app: &AppHandle, main: bool, query: Read) -> Answer<Value> {
    let ws = app.state::<Workspace>();
    let center = app.state::<Center>();
    match query {
        Read::Summary {} => {
            let mut view = center.monitor.lock().map_err(error)?.view.clone();
            if !main {
                for row in &mut view.items {
                    row.location.clear();
                    row.cwd = None;
                    row.can_control = false;
                    row.revision.clear();
                }
            }
            serde_json::to_value(view).map_err(error)
        }
        Read::History { id } => {
            let m = center.monitor.lock().map_err(error)?;
            let min = model::now().saturating_sub(3599);
            Ok(json!(m
                .trends
                .get(&id)
                .map(|t| t.points.iter().filter(|p| p.0 >= min).collect::<Vec<_>>())
                .unwrap_or_default()))
        }
        Read::Apps {} => {
            let custom = if main {
                let store = ws.store()?;
                let mut stmt = store
                    .db
                    .prepare("SELECT path FROM center_apps WHERE custom=1")
                    .map_err(error)?;
                let rows = stmt
                    .query_map([], |r| r.get::<_, String>(0))
                    .map_err(error)?
                    .collect::<Result<HashSet<_>, _>>()
                    .map_err(error)?;
                rows
            } else {
                HashSet::new()
            };
            let m = center.monitor.lock().map_err(error)?;
            let apps = m
                .apps
                .iter()
                .map(|a| {
                    json!({
                        "id":a.id,"name":a.name,"favorite":a.favorite,"running":a.pid.is_some(),
                        "bytes":if main {a.bytes} else {None},"custom":custom.contains(&a.path),
                        "path":if main {&a.path} else {""}
                    })
                })
                .collect();
            Ok(Value::Array(apps))
        }
        Read::Permissions {} => {
            let store = ws.store()?;
            let mut stmt = store
                .db
                .prepare("SELECT id,name FROM center_grants ORDER BY name")
                .map_err(error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?}))
                })
                .map_err(error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(error)?;
            Ok(Value::Array(rows))
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum AppAction {
    Open {},
    Icon {},
    Preview {},
    Focus { window: u32 },
}
#[tauri::command]
pub async fn center_app(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
    action: AppAction,
) -> Answer<Value> {
    if !(window.label() == "quick" && matches!(action, AppAction::Open {})) {
        permit(window.label(), "control")?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let a = app.state::<Center>().application(&id)?;
        let target = model::Target {
            kind: model::Kind::App,
            path: a.path,
            app: None,
        };
        paths::preflight(&target)?;
        match action {
            AppAction::Open {} => {
                let ws = app.state::<Workspace>();
                let _lock = ws.launcher.lock().map_err(error)?;
                let outcome = native::launch(&target, None, false);
                if outcome.status == model::Status::Failed {
                    return Err(outcome.message);
                }
                Ok(json!(outcome.message))
            }
            AppAction::Icon {} => native::thumbnail(&target.path, 0).map(Value::String),
            AppAction::Preview {} | AppAction::Focus { .. } => {
                let selected = if let AppAction::Focus { window } = action {
                    if window == 0 {
                        return Err("无效的窗口".into());
                    }
                    window
                } else {
                    0
                };
                platform::windows(
                    a.pid.ok_or("应用未运行")?,
                    &a.token.ok_or("实例已失效")?,
                    selected,
                )
            }
        }
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub fn center_capture(window: WebviewWindow) -> Answer<bool> {
    permit(window.label(), "control")?;
    Ok(platform::request())
}

#[tauri::command]
pub fn center_show(window: WebviewWindow, app: AppHandle) -> Answer<()> {
    if window.label() != "service" {
        return Err("仅服务浮窗可用".into());
    }
    crate::present(&app, "main")?;
    app.emit_to("main", "show-center", ()).map_err(error)
}
#[tauri::command]
pub fn float_mode(window: WebviewWindow, pinned: bool, folded: bool) -> Answer<()> {
    let (width, height) = match window.label() {
        "project" => (346., 247.),
        "service" => (356., 338.),
        _ => return Err("仅浮窗可用".into()),
    };
    window.set_always_on_top(pinned).map_err(error)?;
    let state = window.state::<Center>();
    let scale = window.scale_factor().map_err(error)?;
    let size = if folded {
        let previous = window.inner_size().map_err(error)?.to_logical::<f64>(scale);
        state
            .expanded
            .lock()
            .map_err(error)?
            .insert(window.label().into(), previous);
        let compact = tauri::LogicalSize::new(192., 48.);
        window.set_min_size(Some(compact)).map_err(error)?;
        compact
    } else {
        let Some(previous) = state.expanded.lock().map_err(error)?.remove(window.label()) else {
            return Ok(());
        };
        window
            .set_min_size(Some(tauri::LogicalSize::new(width, height)))
            .map_err(error)?;
        previous
    };
    window.set_size(size).map_err(error)?;
    if let Some(screen) = window.current_monitor().map_err(error)? {
        let pos = window.outer_position().map_err(error)?;
        let edge = screen.position().x + screen.size().width as i32 - (size.width * scale) as i32;
        let bottom =
            screen.position().y + screen.size().height as i32 - (size.height * scale) as i32;
        let x = if folded {
            edge
        } else {
            pos.x.min(edge).max(screen.position().x)
        };
        let y = pos.y.min(bottom).max(screen.position().y);
        window
            .set_position(tauri::PhysicalPosition::new(x, y))
            .map_err(error)?;
    }
    Ok(())
}
