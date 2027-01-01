#[cfg(target_os = "macos")]
use crate::{notify, present, workspace::Workspace};
use crate::{permit, Answer};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Mutex, OnceLock},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InboundRoute {
    Home,
    Folio,
    Project {
        id: Option<String>,
        name: Option<String>,
    },
    Ticket {
        id: Option<String>,
    },
}

#[cfg(not(target_os = "macos"))]
pub(crate) type ResolvedRoute = ();

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum ResolvedRoute {
    Home,
    Folio,
    Project { id: String },
    Ticket { id: String },
}

#[derive(Default)]
pub(crate) struct PendingSuiteRoute(Mutex<(bool, Option<ResolvedRoute>)>);

#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_inbound_url(raw: &str) -> Option<InboundRoute> {
    if raw.len() > 4096 || !raw.bytes().all(|b| b.is_ascii_graphic()) || raw.contains('#') {
        return None;
    }
    let parsed = url::Url::parse(raw).ok()?;
    if parsed.scheme() != "suworkbench"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || !matches!(parsed.path(), "" | "/")
    {
        return None;
    }
    let action = parsed.host_str()?.to_ascii_lowercase();
    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.trim().to_owned()))
        .collect();
    if pairs.iter().any(|(_, v)| v.is_empty() || v.contains('\0')) {
        return None;
    }
    let args: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    match (action.as_str(), args.as_slice()) {
        ("home", []) => Some(InboundRoute::Home),
        ("folio", []) => Some(InboundRoute::Folio),
        ("project", [("id", id)]) => Some(InboundRoute::Project {
            id: Some((*id).to_owned()),
            name: None,
        }),
        ("project", [("name", name)]) => Some(InboundRoute::Project {
            id: None,
            name: Some((*name).to_owned()),
        }),
        ("project", [("id", id), ("name", name)]) | ("project", [("name", name), ("id", id)]) => {
            Some(InboundRoute::Project {
                id: Some((*id).to_owned()),
                name: Some((*name).to_owned()),
            })
        }
        ("ticket", []) => Some(InboundRoute::Ticket { id: None }),
        ("ticket", [("id", id)]) => Some(InboundRoute::Ticket {
            id: Some((*id).to_owned()),
        }),
        _ => None,
    }
}

fn isolated() -> bool {
    std::env::var_os("WORKBENCH_TEST_DIR").is_some()
        || std::env::var_os("WORKBENCH_M0_EPHEMERAL").is_some()
}

#[cfg(target_os = "macos")]
pub(crate) fn handle_inbound_urls(app: &AppHandle, urls: &[url::Url]) {
    for url in urls {
        let Some(route) = parse_inbound_url(url.as_str()) else {
            continue;
        };
        let resolved = match route {
            InboundRoute::Home => Some(ResolvedRoute::Home),
            InboundRoute::Folio => Some(ResolvedRoute::Folio),
            InboundRoute::Project { id, name } => {
                let ws = app.state::<Workspace>();
                let target = ws.select_matching_project(id.as_deref(), name.as_deref());
                if let Some((pid, pname, count)) = target {
                    crate::workspace::memory::check(app, Some(&pid));
                    notify(app);
                    notify_project_activated(app, &pid, &pname, count);
                    Some(ResolvedRoute::Project { id: pid })
                } else {
                    Some(ResolvedRoute::Home)
                }
            }
            InboundRoute::Ticket { id } => {
                let ws = app.state::<Workspace>();
                if let Some((pid, pname, count)) = ws.select_matching_project(id.as_deref(), None) {
                    crate::workspace::memory::check(app, Some(&pid));
                    notify(app);
                    notify_project_activated(app, &pid, &pname, count);
                    Some(ResolvedRoute::Ticket { id: pid })
                } else if let Some(active_id) = ws.active_project_id().filter(|_| id.is_none()) {
                    Some(ResolvedRoute::Ticket { id: active_id })
                } else {
                    Some(ResolvedRoute::Home)
                }
            }
        };
        let Some(resolved) = resolved else {
            continue;
        };
        let _ = present(app, "main");
        let ready = {
            let state = app.state::<PendingSuiteRoute>();
            let Ok(mut guard) = state.0.lock() else {
                continue;
            };
            if guard.0 {
                true
            } else {
                guard.1 = Some(resolved.clone());
                false
            }
        };
        if ready {
            let _ = app.emit_to("main", "suite-route", &resolved);
        }
    }
}

#[tauri::command]
pub(crate) fn consume_suite_route(
    window: WebviewWindow,
    app: AppHandle,
) -> Answer<Option<ResolvedRoute>> {
    permit(window.label(), "suite")?;
    let state = app.state::<PendingSuiteRoute>();
    let mut guard = state.0.lock().map_err(crate::error)?;
    guard.0 = true;
    Ok(guard.1.take())
}

#[tauri::command]
pub(crate) fn set_suite_appearance(
    window: WebviewWindow,
    app: AppHandle,
    mode: String,
) -> Answer<()> {
    permit(window.label(), "suite")?;
    let normalized = match mode.trim() {
        "system" => "system",
        "light" => "light",
        "dark" => "dark",
        _ => return Err("不支持的外观模式".into()),
    };
    let _ = app.emit("suite-appearance-changed", normalized);
    if isolated() {
        return Ok(());
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        use std::ffi::{c_char, CString};
        extern "C" {
            fn wb_post_appearance_changed(mode: *const c_char);
        }
        if let Ok(c_mode) = CString::new(normalized) {
            unsafe {
                wb_post_appearance_changed(c_mode.as_ptr());
            }
        }
    }
    Ok(())
}

static APPEARANCE_APP: OnceLock<AppHandle> = OnceLock::new();

#[cfg(all(target_os = "macos", not(test)))]
extern "C" fn on_suite_appearance_changed(raw: *const std::ffi::c_char) {
    if raw.is_null() {
        return;
    }
    let Ok(mode) = unsafe { std::ffi::CStr::from_ptr(raw) }.to_str() else {
        return;
    };
    if matches!(mode, "system" | "light" | "dark") {
        if let Some(app) = APPEARANCE_APP.get() {
            let _ = app.emit("suite-appearance-changed", mode);
        }
    }
}

pub(crate) fn start_appearance_observer(app: AppHandle) {
    if isolated() {
        return;
    }
    let _ = APPEARANCE_APP.set(app);
    #[cfg(all(target_os = "macos", not(test)))]
    {
        extern "C" {
            fn wb_observe_suite_appearance(callback: extern "C" fn(*const std::ffi::c_char));
        }
        unsafe {
            wb_observe_suite_appearance(on_suite_appearance_changed);
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkbenchWidgetSnapshot<'a> {
    version: u32,
    updated_at: u64,
    active_project_name: &'a str,
    project_count: usize,
}

fn write_widget_snapshot(dir: &Path, project_name: &str, project_count: usize) {
    let trimmed = project_name.trim();
    if trimmed.is_empty() {
        return;
    }
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let updated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let payload = WorkbenchWidgetSnapshot {
        version: 1,
        updated_at,
        active_project_name: trimmed,
        project_count,
    };
    let Ok(bytes) = serde_json::to_vec_pretty(&payload) else {
        return;
    };
    let path = dir.join("widget-snapshot.json");
    let tmp = dir.join("widget-snapshot.json.tmp");
    if std::fs::write(&tmp, &bytes).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub(crate) fn notify_project_activated(
    app: &AppHandle,
    project_id: &str,
    project_name: &str,
    project_count: usize,
) {
    if isolated() {
        return;
    }
    let clean_name = project_name.trim();
    if clean_name.is_empty() {
        return;
    }
    if let Ok(dir) = app.path().app_data_dir() {
        write_widget_snapshot(&dir, clean_name, project_count);
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        use std::ffi::{c_char, CString};
        extern "C" {
            fn wb_post_project_activated(project_id: *const c_char, project_name: *const c_char);
        }
        if let (Ok(pid), Ok(pname)) = (CString::new(project_id), CString::new(clean_name)) {
            unsafe {
                wb_post_project_activated(pid.as_ptr(), pname.as_ptr());
            }
        }
    }
    #[cfg(not(all(target_os = "macos", not(test))))]
    {
        let _ = project_id;
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SuiteDigest {
    pub(crate) focus_minutes: u64,
    pub(crate) focus_blocks: u64,
    pub(crate) writing_words_delta: u64,
    pub(crate) writing_workspace: String,
    pub(crate) summary_line: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivitySnapshot {
    #[serde(default)]
    focus_seconds: u64,
    #[serde(default)]
    focus_block_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarkWriteSnapshot {
    #[serde(default)]
    today_words_delta: u64,
    #[serde(default)]
    workspace_name: String,
}

fn format_digest(
    activity: Option<ActivitySnapshot>,
    markwrite: Option<MarkWriteSnapshot>,
) -> SuiteDigest {
    let focus_minutes = activity.as_ref().map(|a| a.focus_seconds / 60).unwrap_or(0);
    let focus_blocks = activity.as_ref().map(|a| a.focus_block_count).unwrap_or(0);
    let writing_words_delta = markwrite.as_ref().map(|m| m.today_words_delta).unwrap_or(0);
    let writing_workspace = markwrite.map(|m| m.workspace_name).unwrap_or_default();

    let mut parts = Vec::new();
    if focus_minutes >= 10 {
        let hrs = focus_minutes as f64 / 60.0;
        let dur = if hrs >= 1.0 {
            format!("{hrs:.1} 小时")
        } else {
            format!("{focus_minutes} 分钟")
        };
        if focus_blocks > 0 {
            parts.push(format!(
                "素时账本近 7 天深度专注 {dur}（{focus_blocks} 段心流）"
            ));
        } else {
            parts.push(format!("素时账本近 7 天深度专注 {dur}"));
        }
    }
    if writing_words_delta > 0 {
        if writing_workspace.trim().is_empty() {
            parts.push(format!("墨写今日净增 +{writing_words_delta} 字"));
        } else {
            parts.push(format!(
                "墨写《{}》今日净增 +{writing_words_delta} 字",
                writing_workspace.trim()
            ));
        }
    }
    SuiteDigest {
        focus_minutes,
        focus_blocks,
        writing_words_delta,
        writing_workspace,
        summary_line: parts.join(" · "),
    }
}

fn read_json_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

#[tauri::command]
pub(crate) fn read_suite_digest(window: WebviewWindow) -> Answer<SuiteDigest> {
    permit(window.label(), "suite")?;
    if isolated() {
        return Ok(SuiteDigest::default());
    }
    let Ok(base) = window.app_handle().path().data_dir() else {
        return Ok(SuiteDigest::default());
    };
    let activity = read_json_file::<ActivitySnapshot>(
        &base.join("ActivityLogger").join("widget-snapshot.json"),
    );
    let markwrite =
        read_json_file::<MarkWriteSnapshot>(&base.join("墨写").join("widget-snapshot.json"));
    Ok(format_digest(activity, markwrite))
}

// The UI sends encodeURIComponent values. Do not accept alternate hosts, actions,
// duplicate arguments or extra parameters on the same application scheme.
fn allows(raw: &str) -> bool {
    if raw.len() > 128 * 1024 || !raw.bytes().all(|b| b.is_ascii_graphic()) || raw.contains('#') {
        return false;
    }
    let Some((route, query)) = raw.split_once('?') else {
        return matches!(
            raw,
            "clipstack://open" | "calendartodo://today" | "activitylogger://dashboard"
        );
    };
    if query.contains('?')
        || query
            .split('%')
            .skip(1)
            .any(|s| s.len() < 2 || !s.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit))
    {
        return false;
    }
    let pairs = url::form_urlencoded::parse(query.as_bytes()).collect::<Vec<_>>();
    let args = pairs
        .iter()
        .map(|(k, v)| (k.as_ref(), v.as_ref()))
        .collect::<Vec<_>>();
    if args
        .iter()
        .any(|(_, v)| v.trim().is_empty() || v.contains('\0'))
    {
        return false;
    }
    match (route, args.as_slice()) {
        ("markwrite://append", [("text", text), ("source", "素序工作台")]) => {
            text.encode_utf16().count() <= 6000
        }
        ("markwrite://open", [("path", path)]) => path.starts_with('/'),
        ("markwrite://focus", [("enabled", "0")])
        | ("calendartodo://add", [("title", _)])
        | ("clipstack://pause", [("minutes", "25")])
        | ("activitylogger://log", [("project", _), ("minutes", "25")])
        | ("activitylogger://preset", [("mode", "writer" | "office" | "quiet")]) => true,
        _ => false,
    }
}

#[tauri::command]
pub(crate) fn open_suite_url(window: WebviewWindow, url: String) -> Answer<()> {
    permit(window.label(), "suite")?;
    if isolated() {
        return Err("隔离运行期间已停用外部联动".into());
    }
    if !allows(&url) {
        return Err("请检查联动内容和长度，未发送请求".into());
    }
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, CString};
        extern "C" {
            fn wb_open_suite(url: *const c_char) -> bool;
        }
        let url = CString::new(url).map_err(crate::error)?;
        // Synchronous Tauri command on the main thread. Keep text out of
        // child process arguments and Launch Services error output.
        if !unsafe { wb_open_suite(url.as_ptr()) } {
            return Err("无法打开联动应用，请确认已安装并能正常启动".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    Err("当前系统暂未支持该本地联动协议".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_actions_keep_encoded_content() {
        for url in [
            "calendartodo://today",
            "calendartodo://add?title=hello%26there%23%0A",
            "markwrite://open?path=%2Ftmp%2Fa.md",
            "markwrite://focus?enabled=0",
            "markwrite://append?text=hello&source=%E7%B4%A0%E5%BA%8F%E5%B7%A5%E4%BD%9C%E5%8F%B0",
            "clipstack://open",
            "clipstack://pause?minutes=25",
            "activitylogger://dashboard",
            "activitylogger://log?project=A%26B&minutes=25",
            "activitylogger://preset?mode=quiet",
            "activitylogger://preset?mode=writer",
            "activitylogger://preset?mode=office",
        ] {
            assert!(allows(url), "{url}");
        }
    }

    #[test]
    fn reject_unrelated_or_ambiguous_actions() {
        for url in [
            "https://example.com",
            "file:///etc/passwd",
            "calendartodo://add\0bad",
            "clipstack://open?extra=x",
            "clipstack://pause?minutes=500",
            "clipstack://open#extra",
            "calendartodo://add?title=A&title=B",
            "calendartodo://add?title=%00",
            "calendartodo://add?title=%Q",
            "calendartodo://add?title=+",
            "markwrite://open?path=relative",
            "markwrite://append?text=hello",
            "activitylogger://preset?mode=foo",
            "activitylogger://dashboard@other",
            "activitylogger://log?project=A&minutes=25&other=x",
        ] {
            assert!(!allows(url), "{url}");
        }
        assert!(!allows(&format!(
            "markwrite://append?text={}&source=%E7%B4%A0%E5%BA%8F%E5%B7%A5%E4%BD%9C%E5%8F%B0",
            "x".repeat(6001)
        )));
    }

    #[test]
    fn digest_formats_desensitized_suite_line() {
        let digest = format_digest(
            Some(ActivitySnapshot {
                focus_seconds: 9000,
                focus_block_count: 5,
            }),
            Some(MarkWriteSnapshot {
                today_words_delta: 1680,
                workspace_name: "潮汐邮局".into(),
            }),
        );
        assert_eq!(digest.focus_minutes, 150);
        assert!(digest.summary_line.contains("2.5 小时"));
        assert!(digest.summary_line.contains("5 段心流"));
        assert!(digest.summary_line.contains("潮汐邮局"));
        assert!(digest.summary_line.contains("+1680 字"));
    }

    #[test]
    fn widget_snapshot_writes_desensitized_json() {
        let dir = std::env::temp_dir().join(format!("wb-suite-snap-{}", uuid::Uuid::new_v4()));
        write_widget_snapshot(&dir, "  素序生态  ", 4);
        let path = dir.join("widget-snapshot.json");
        let raw = std::fs::read_to_string(&path).expect("snapshot written");
        let value: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(value["version"], 1);
        assert_eq!(value["activeProjectName"], "素序生态");
        assert_eq!(value["projectCount"], 4);
        assert!(value.get("rootPath").is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inbound_suworkbench_routes_validate_strictly() {
        assert_eq!(
            parse_inbound_url("suworkbench://home"),
            Some(InboundRoute::Home)
        );
        assert_eq!(
            parse_inbound_url("suworkbench://folio"),
            Some(InboundRoute::Folio)
        );
        assert_eq!(
            parse_inbound_url("suworkbench://project?name=%E7%B4%A0%E5%BA%8F"),
            Some(InboundRoute::Project {
                id: None,
                name: Some("素序".into()),
            })
        );
        assert_eq!(
            parse_inbound_url("suworkbench://ticket?id=abc-123"),
            Some(InboundRoute::Ticket {
                id: Some("abc-123".into()),
            })
        );
        assert_eq!(
            parse_inbound_url("suworkbench://ticket"),
            Some(InboundRoute::Ticket { id: None })
        );
        // Reject unknown hosts, fragments, paths, or extra args
        assert!(parse_inbound_url("suworkbench://resume?id=abc").is_none());
        assert!(parse_inbound_url("suworkbench://home?x=1").is_none());
        assert!(parse_inbound_url("suworkbench://home#frag").is_none());
        assert!(parse_inbound_url("suworkbench://project/extra?name=a").is_none());
        assert!(parse_inbound_url("suworkbench://someone@home").is_none());
        assert!(parse_inbound_url("suworkbench://home:8888").is_none());
        assert!(parse_inbound_url("https://example.com").is_none());
    }
}
