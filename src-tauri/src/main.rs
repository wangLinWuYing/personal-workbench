#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod history;
mod privacy;
use workspace::center::{self, Center};
mod workspace;
use workspace::Workspace;

use history::{Event, History};
use privacy::{Consent, Preview, Project, Provider};
use rusqlite::Connection;
use serde::Serialize;

use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

type Answer<T> = Result<T, String>;
// Keep just one eviction task. A callback already on the UI queue still
// needs the generation check after the async task has been aborted.
#[derive(Default)]
struct PanelLifetime {
    pending: Mutex<(u64, Option<tauri::async_runtime::JoinHandle<()>>)>,
}
impl PanelLifetime {
    fn advance(&self) -> u64 {
        let mut state = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(task) = state.1.take() {
            task.abort();
        }
        state.0 = state.0.wrapping_add(1);
        state.0
    }
    fn arm(&self, ticket: u64, task: tauri::async_runtime::JoinHandle<()>) {
        let mut state = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if state.0 == ticket {
            if let Some(old) = state.1.replace(task) {
                old.abort();
            }
        } else {
            task.abort();
        }
    }
    fn schedule(&self, delay: std::time::Duration, enqueue: impl FnOnce(u64) + Send + 'static) {
        let ticket = self.advance();
        let task = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(delay).await;
            enqueue(ticket);
        });
        self.arm(ticket, task);
    }
    fn current(&self, ticket: u64) -> bool {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).0 == ticket
    }
}
struct Core {
    log: Mutex<History>,
    shortcut: bool,
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(target_os = "macos")]
fn can_preview() -> Option<bool> {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
    }
    // Preflight only. Never capture a screen or request permission here.
    Some(unsafe { CGPreflightScreenCaptureAccess() })
}
#[cfg(not(target_os = "macos"))]
fn can_preview() -> Option<bool> {
    None
}

#[derive(Serialize)]
struct Snapshot {
    notice: Option<String>,
    windows: Vec<String>,
    history: Vec<Event>,
    shortcut: bool,
    capture: Option<bool>,
    inspect: bool,
    workspace: Option<workspace::Overview>,
}

fn permit(label: &str, action: &str) -> Answer<()> {
    match (label, action) {
        ("main", _)
        | ("sample" | "project" | "service", "quick")
        | ("quick" | "project" | "service" | "sample", "main") => Ok(()),
        _ => Err("当前窗口没有这项权限".into()),
    }
}
fn notify(app: &AppHandle) {
    let _ = app.emit("workbench-updated", ());
}
fn record(app: &AppHandle, source: &str, message: &str) -> Answer<()> {
    let state = app.state::<Core>();
    let result = state
        .log
        .lock()
        .map_err(error)?
        .add(source, message)
        .map_err(error);
    notify(app);
    result
}
#[tauri::command]
fn snapshot(window: WebviewWindow, app: AppHandle, lean: Option<bool>) -> Answer<Snapshot> {
    let state = app.state::<Core>();
    let full = window.label() == "main" && lean != Some(true);
    let history = if full {
        state.log.lock().map_err(error)?.list().map_err(error)?
    } else {
        vec![]
    };
    Ok(Snapshot {
        notice: if window.label() == "main" {
            app.state::<Workspace>().backup_notice()
        } else {
            None
        },
        windows: app.webview_windows().into_keys().collect(),
        history,
        shortcut: state.shortcut,
        inspect: full && workspace::can_inspect(),
        workspace: app.state::<Workspace>().snapshot(window.label())?,
        capture: if full { can_preview() } else { None },
    })
}

fn activate(w: &WebviewWindow) -> tauri::Result<()> {
    if w.is_minimized()? {
        w.unminimize()?;
    }
    w.show()?;
    w.set_focus()
}

// All targets are fixed app-owned windows. Run each check/create on the UI queue.
fn present(app: &AppHandle, target: &str) -> Answer<bool> {
    if target == "quick" {
        app.state::<PanelLifetime>().advance();
    }
    if let Some(w) = app.get_webview_window(target) {
        activate(&w).map_err(error)?;
        let _ = w.emit_to(target, "workbench-resumed", ());
        return Ok(true);
    }
    let (title, width, height, top) = match target {
        "sample" => ("ClipStack · 样例工程", 610., 408., false),
        "quick" => ("快捷面板", 564., 418., true),
        "project" => ("当前项目", 346., 247., true),
        "service" => ("后台服务", 356., 338., true),
        _ => return Err("未知窗口".into()),
    };
    let mut builder = WebviewWindowBuilder::new(app, target, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width, height)
        .resizable(matches!(target, "service" | "project"))
        .maximizable(false)
        .always_on_top(top);
    if matches!(target, "project" | "service") {
        builder = builder.min_inner_size(width, height);
        if let Some(m) = app.primary_monitor().ok().flatten() {
            let scale = m.scale_factor();
            let pos = m.position().to_logical::<f64>(scale);
            let size = m.size().to_logical::<f64>(scale);
            builder = builder.position(
                pos.x + size.width - width - 24.,
                pos.y + if target == "service" { 330. } else { 66. },
            );
        } else {
            builder = builder.center();
        }
    } else {
        builder = builder.center();
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }
    let w = builder.build().map_err(error)?;
    activate(&w).map_err(error)?;
    notify(app);
    Ok(false)
}

fn show_quick(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(msg) = present(&handle, "quick") {
            eprintln!("quick: {msg}")
        }
    });
}

#[tauri::command]
async fn show_target(window: WebviewWindow, app: AppHandle, target: String) -> Answer<String> {
    let source = window.label().to_owned();
    permit(&source, &target)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    let requested = target.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(present(&handle, &requested));
    })
    .map_err(error)?;
    let what = match target.as_str() {
        "sample" => "ClipStack 样例窗口",
        "quick" => "快捷面板",
        "main" => "工作台",
        "service" => "后台服务浮窗",
        _ => "项目浮窗",
    };
    tauri::async_runtime::spawn_blocking(move || {
        let existed = match rx.recv().map_err(error)? {
            Ok(value) => value,
            Err(err) => {
                record(&app, &source, &format!("打开失败 · {what}"))?;
                return Err(err);
            }
        };
        // The native event loop applies focus asynchronously. Never wait on the UI thread.
        for _ in 0..12 {
            let Some(w) = app.get_webview_window(&target) else {
                break;
            };
            if w.is_focused().unwrap_or(false) {
                let message = format!("{}{}", if existed { "已复用" } else { "已打开" }, what);
                record(&app, &source, &message)?;
                return Ok(message);
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let message = format!("未确认焦点 · {what}，请手动切换");
        record(&app, &source, &message)?;
        Err(message)
    })
    .await
    .map_err(error)?
}

#[tauri::command]
fn preview_input(
    window: WebviewWindow,
    app: AppHandle,
    consent: Consent,
    project: Project,
    provider: Provider,
) -> Answer<Preview> {
    permit(window.label(), "privacy")?;
    let result = privacy::project_input(&consent, project, provider)?;
    record(&app, "main", "已筛选样例资料 · 未发送")?;
    Ok(result)
}
fn allow_suite_url(url: &str) -> bool {
    const ALLOWED: [&str; 4] = [
        "markwrite://",
        "calendartodo://",
        "clipstack://",
        "activitylogger://",
    ];
    ALLOWED.iter().any(|prefix| url.starts_with(prefix)) && !url.contains('\0')
}

#[tauri::command]
fn open_suite_url(window: WebviewWindow, url: String) -> Answer<()> {
    permit(window.label(), "suite")?;
    if !allow_suite_url(&url) {
        return Err("仅支持联动素序生态内的本地应用地址".into());
    }
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg(&url)
            .status()
            .map_err(error)?;
        if !status.success() {
            return Err("未检测到对应的素序应用，可先从官网安装后使用联动".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("当前系统暂未支持该本地联动协议".into())
    }
}

#[tauri::command]
fn clear_history(window: WebviewWindow, app: AppHandle) -> Answer<()> {
    permit(window.label(), "clear")?;
    app.state::<Core>()
        .log
        .lock()
        .map_err(error)?
        .clear()
        .map_err(error)?;
    notify(&app);
    Ok(())
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            show_target,
            center::center_read,
            center::center_app,
            center::center_change,
            center::center_capture,
            center::center_show,
            center::float_mode,
            preview_input,
            open_suite_url,
            clear_history,
            workspace::choose_location,
            workspace::save_project,
            workspace::remove_project,
            workspace::select_project,
            workspace::layout::desk_layout,
            workspace::library::media_change,
            workspace::library::media_view,
            workspace::library::media_item,
            workspace::library::references::media_usage,
            workspace::library::references::media_views,
            workspace::library::media_search,
            workspace::library::media_show,
            workspace::library::media_file,
            workspace::library::app_icon,
            workspace::backups::backups,
            workspace::reports::reports,
            workspace::memory::drafts::read_drafts,
            workspace::memory::drafts::write_draft,
            workspace::handoff::ticket,
            workspace::placement::placement,
            workspace::memory::memory_card,
            workspace::memory::memory_week,
            workspace::memory::memory_view,
            workspace::memory::memory_edit,
            workspace::memory::memory_check,
            workspace::launch_project
        ])
        .setup(|app| {
            let dir = if std::env::var_os("WORKBENCH_M0_EPHEMERAL").is_some() {
                None
            } else {
                let root = match std::env::var_os("WORKBENCH_TEST_DIR") {
                    Some(path) => std::path::PathBuf::from(path),
                    None => app.path().app_data_dir()?,
                };
                if !root.is_absolute() {
                    return Err("测试数据目录需要使用绝对路径".into());
                }
                std::fs::create_dir_all(&root)?;
                Some(root)
            };
            let ws = Workspace::new(dir.as_deref())?;
            app.manage(PanelLifetime::default());
            app.manage(Center::default());
            app.manage(workspace::reports::Jobs::default());
            app.manage(ws);
            Center::start(app.handle().clone());
            workspace::memory::start(app.handle().clone(), dir.as_deref());
            let db = match dir {
                Some(root) => Connection::open(root.join("m0.sqlite3"))?,
                None => Connection::open_in_memory()?,
            };
            let shortcut = app
                .global_shortcut()
                .on_shortcut("Control+Alt+K", |handle, _, event| {
                    if event.state == ShortcutState::Pressed {
                        show_quick(handle)
                    }
                })
                .is_ok();
            app.manage(Core {
                log: Mutex::new(History::new(db)?),
                shortcut,
            });
            let open = MenuItem::with_id(app, "open", "显示工作台", true, None::<&str>)?;
            let quick = MenuItem::with_id(app, "quick", "快捷面板", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "quit", "退出个人工作台", true, None::<&str>)?;
            // The macOS application menu is also available when another app
            // owns the global shortcut or the tray icon is out of view.
            #[cfg(target_os = "macos")]
            if let Some(bar) = app.menu() {
                let workbench =
                    tauri::menu::Submenu::with_items(app, "工作台", true, &[&open, &quick])?;
                bar.insert(&workbench, 2)?;
            }
            let menu = Menu::with_items(app, &[&open, &quick, &exit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().ok_or("缺少应用图标")?.clone())
                .tooltip("个人工作台")
                .menu(&menu)
                .on_menu_event(|handle, event| match event.id().as_ref() {
                    "open" => {
                        let _ = present(handle, "main");
                    }
                    "quick" => show_quick(handle),
                    "quit" => handle.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|win, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } if win.label() == "main" => {
                api.prevent_close();
                let _ = win.hide();
            }
            tauri::WindowEvent::CloseRequested { api, .. } if win.label() == "quick" => {
                if win.hide().is_ok() {
                    api.prevent_close();
                    let app = win.app_handle().clone();
                    let _ = win.emit_to("quick", "reset-panel", ());
                    win.state::<PanelLifetime>().schedule(
                        std::time::Duration::from_secs(30),
                        move |ticket| {
                            let handle = app.clone();
                            let _ = app.run_on_main_thread(move || {
                                if handle.state::<PanelLifetime>().current(ticket) {
                                    if let Some(w) = handle.get_webview_window("quick") {
                                        if matches!(w.is_visible(), Ok(false)) {
                                            let _ = w.destroy();
                                        }
                                    }
                                }
                            });
                        },
                    );
                }
            }
            tauri::WindowEvent::DragDrop(event) if win.label() == "main" => match event {
                tauri::DragDropEvent::Enter { .. } => {
                    let _ = win.emit_to("main", "workbench-drag", true);
                }
                tauri::DragDropEvent::Drop { paths, .. } => {
                    let _ = win.emit_to("main", "workbench-drag", false);
                    workspace::dropped(win.app_handle().clone(), paths.clone());
                }
                tauri::DragDropEvent::Leave => {
                    let _ = win.emit_to("main", "workbench-drag", false);
                }
                _ => (),
            },
            tauri::WindowEvent::Destroyed => {
                if let Some(state) = win.try_state::<Center>() {
                    state.forget_size(win.label());
                }
                notify(win.app_handle());
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("工作台初始化失败");
    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        if matches!(_event, tauri::RunEvent::Reopen { .. }) {
            let _ = present(_app, "main");
        }
    });
}

#[test]
fn suite_url_allowlist_blocks_arbitrary_schemes() {
    assert!(allow_suite_url("calendartodo://add?title=hello"));
    assert!(allow_suite_url("markwrite://open?path=%2Ftmp%2Fa.md"));
    assert!(allow_suite_url("clipstack://open"));
    assert!(allow_suite_url("activitylogger://dashboard"));
    assert!(!allow_suite_url("https://example.com"));
    assert!(!allow_suite_url("file:///etc/passwd"));
    assert!(!allow_suite_url("calendartodo://add\0bad"));
}

#[test]
fn limited_windows_cannot_manage_services_or_grants() {
    for label in ["quick", "project", "sample", "service"] {
        for action in [
            "control", "privacy", "clear", "edit", "memory", "reports", "backups",
        ] {
            assert!(permit(label, action).is_err());
        }
    }
    assert!(permit("project", "sample").is_err());
    assert!(permit("quick", "sample").is_err());
}

#[test]
fn reopening_panel_invalidates_the_previous_eviction() {
    let state = PanelLifetime::default();
    let first = state.advance();
    assert!(state.current(first));
    state.advance();
    assert!(!state.current(first));
    let second = state.advance();
    assert!(state.current(second));
    assert!(!state.current(first));
}
#[test]
fn repeated_panel_close_releases_tasks_and_rejects_late_callbacks() {
    let state = PanelLifetime::default();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let start = std::time::Instant::now();
    for i in 0..10_000 {
        let close = state.advance();
        let held = tx.clone();
        let task = tauri::async_runtime::spawn(async move {
            std::future::pending::<()>().await;
            drop(held);
        });
        // Include the case where a reopen overtakes timer registration.
        if i % 2 == 0 {
            state.arm(close, task);
            state.advance();
        } else {
            state.advance();
            state.arm(close, task);
        }
        assert!(!state.current(close));
        assert!(state.pending.lock().unwrap().1.is_none());
    }
    drop(tx);
    // All 10,000 captured senders must be released before eviction time.
    assert_eq!(
        rx.recv_timeout(std::time::Duration::from_secs(5)),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    );
    eprintln!("10,000 panel task cycles {:?}", start.elapsed());
}

#[test]
fn panel_expiry_rechecks_the_ticket_after_dispatch_to_the_ui_queue() {
    use std::{sync::mpsc, time::Duration};
    let state = PanelLifetime::default();
    let (tx, rx) = mpsc::channel();
    let close = || {
        let tx = tx.clone();
        state.schedule(Duration::from_millis(5), move |ticket| {
            tx.send(ticket).unwrap()
        });
    };
    close();
    let expired = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    // Reopen after the sleeper fires, but before the UI dequeues its callback.
    state.advance();
    close();
    let latest = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(!state.current(expired));
    assert!(state.current(latest));
}
