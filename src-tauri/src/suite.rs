use crate::{permit, Answer};
use tauri::WebviewWindow;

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
}
