use super::*;
#[derive(Deserialize, Default)]
pub(super) struct Host {
    pub total: Option<u64>,
    pub idle: Option<u64>,
    pub used: Option<u64>,
    pub capacity: Option<u64>,
}
#[derive(Deserialize)]
pub(super) struct Running {
    pub name: String,
    pub path: String,
    pub pid: i32,
    pub resident: bool,
}
#[derive(Deserialize)]
pub(super) struct Process {
    pub exe: String,
    pub stamp: String,
    pub token: String,
    pub ns: Option<u64>,
    pub rss: Option<u64>,
    pub cwd: Option<String>,
    pub digest: Option<String>,
}

#[cfg(target_os = "macos")]
pub(super) use mac::*;
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn wb_free(ptr: *mut c_char);
        fn wb_process(pid: i32, listener: bool) -> *mut c_char;
        fn wb_host() -> *mut c_char;
        fn wb_running() -> *mut c_char;
        fn wb_control(pid: i32, instance: *const c_char, app: bool, wake: bool) -> bool;
        fn wb_windows(pid: i32, instance: *const c_char, selected: u32) -> *mut c_char;
        fn CGRequestScreenCaptureAccess() -> bool;
    }
    fn take<T: serde::de::DeserializeOwned>(ptr: *mut c_char) -> Option<T> {
        if ptr.is_null() {
            return None;
        }
        // Native results are owned, NUL-terminated JSON copies.
        unsafe {
            let data = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).ok();
            wb_free(ptr);
            data
        }
    }
    pub(in crate::workspace::center) fn host() -> Host {
        take(unsafe { wb_host() }).unwrap_or_default()
    }
    pub(in crate::workspace::center) fn running() -> Option<Vec<Running>> {
        take(unsafe { wb_running() })
    }
    pub(in crate::workspace::center) fn process(pid: i32, listener: bool) -> Option<Process> {
        take(unsafe { wb_process(pid, listener) })
    }
    pub(in crate::workspace::center) fn control(
        pid: i32,
        token: &str,
        resident: bool,
        wake: bool,
    ) -> Answer<()> {
        let token = CString::new(token).map_err(error)?;
        if unsafe { wb_control(pid, token.as_ptr(), resident, wake) } {
            Ok(())
        } else {
            Err("系统拒绝操作或进程已变更".into())
        }
    }
    pub(in crate::workspace::center) fn windows(
        pid: i32,
        token: &str,
        selected: u32,
    ) -> Answer<serde_json::Value> {
        let token = CString::new(token).map_err(error)?;
        take(unsafe { wb_windows(pid, token.as_ptr(), selected) }).ok_or_else(|| {
            if selected == 0 {
                "无法预览，请检查屏幕录制权限并使用 macOS 14 或更高版本".into()
            } else {
                "窗口已变化、无法唯一识别或未授予辅助功能权限，请直接切换应用".into()
            }
        })
    }
    pub(in crate::workspace::center) fn request() -> bool {
        unsafe { CGRequestScreenCaptureAccess() }
    }
}
#[cfg(not(target_os = "macos"))]
pub(super) fn host() -> Host {
    Host::default()
}
#[cfg(not(target_os = "macos"))]
pub(super) fn running() -> Option<Vec<Running>> {
    None
}
#[cfg(not(target_os = "macos"))]
pub(super) fn process(_: i32, _: bool) -> Option<Process> {
    None
}
#[cfg(not(target_os = "macos"))]
pub(super) fn control(_: i32, _: &str, _: bool, _: bool) -> Answer<()> {
    Err("此平台暂不支持服务控制".into())
}
#[cfg(not(target_os = "macos"))]
pub(super) fn windows(_: i32, _: &str, _: u32) -> Answer<serde_json::Value> {
    Err("此平台暂不支持窗口预览".into())
}
#[cfg(not(target_os = "macos"))]
pub(super) fn request() -> bool {
    false
}
