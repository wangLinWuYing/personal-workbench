use super::{
    model::{Kind, Target},
    paths,
    store::Outcome,
};
use crate::Answer;

pub fn launch(target: &Target, previous: Option<&str>, force: bool) -> Outcome {
    paths::preflight(target)
        .and_then(|_| platform::open(target, previous, force))
        .unwrap_or_else(Outcome::failed)
}
pub use platform::{choose, place, presence, reveal, thumbnail, trusted};

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::{c_char, c_int, CStr, CString};

    extern "C" {
        fn wb_choose(kind: c_int) -> *mut c_char;
        fn wb_thumbnail(path: *const c_char, edge: c_int) -> *mut c_char;
        fn wb_reveal(path: *const c_char);
        fn wb_trusted() -> bool;
        fn wb_free(ptr: *mut c_char);
        fn wb_place(
            path: *const c_char,
            app: *const c_char,
            kind: c_int,
            saved: *const c_char,
        ) -> *mut c_char;
        fn wb_presence(path: *const c_char, app: *const c_char, kind: c_int) -> c_int;
        fn wb_open(
            path: *const c_char,
            app: *const c_char,
            kind: c_int,
            previous: *const c_char,
            force: bool,
        ) -> *mut c_char;
    }

    // Only consume strings allocated by this bridge, exactly once.
    unsafe fn take(ptr: *mut c_char) -> Answer<Option<String>> {
        if ptr.is_null() {
            return Ok(None);
        }
        let s = unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .map(str::to_owned)
            .map_err(|_| "系统返回了无效的文本".to_string());
        unsafe { wb_free(ptr) };
        s.map(Some)
    }
    fn cstring(s: &str) -> Answer<CString> {
        CString::new(s).map_err(|_| "目标中有非法字符".into())
    }

    pub fn thumbnail(path: &str, edge: i32) -> Answer<String> {
        let path = cstring(path)?;
        unsafe { take(wb_thumbnail(path.as_ptr(), edge)) }?
            .ok_or("无法生成预览，请用系统应用打开".into())
    }
    pub fn reveal(path: &str) -> Answer<String> {
        let path = cstring(path)?;
        unsafe { wb_reveal(path.as_ptr()) };
        Ok("已在访达中定位".into())
    }
    pub fn trusted() -> bool {
        // Read-only preflight. No authorization prompt.
        unsafe { wb_trusted() }
    }

    pub fn choose(kind: Kind) -> Answer<Option<String>> {
        let mode = match kind {
            Kind::Root | Kind::Folder => 0,
            Kind::File => 1,
            Kind::App => 2,
            Kind::Project => 3,
            Kind::Web => return Err("网页无需选择本地文件".into()),
        };
        // The caller guarantees execution on the AppKit main thread.
        unsafe { take(wb_choose(mode)) }
    }

    pub fn place(t: &Target, saved: &str) -> Answer<String> {
        let path = cstring(&t.path)?;
        let app = cstring(t.app.as_deref().unwrap_or_default())?;
        let saved = cstring(saved)?;
        let kind = match t.kind {
            Kind::App => 2,
            Kind::Folder => 3,
            Kind::Project | Kind::File => 0,
            _ => return Err("此目标不支持窗口布局".into()),
        };
        unsafe { take(wb_place(path.as_ptr(), app.as_ptr(), kind, saved.as_ptr())) }?.ok_or_else(
            || {
                "无法唯一匹配可调整的普通窗口，或应用拒绝调整。请检查窗口是否已打开、可见且未全屏。"
                    .into()
            },
        )
    }
    pub fn presence(t: &Target) -> Option<bool> {
        let path = cstring(&t.path).ok()?;
        let app = cstring(t.app.as_deref().unwrap_or_default()).ok()?;
        let mode = match t.kind {
            Kind::Web => 1,
            Kind::App => 2,
            Kind::Folder => 3,
            _ => 0,
        };
        match unsafe { wb_presence(path.as_ptr(), app.as_ptr(), mode) } {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        }
    }
    pub fn open(t: &Target, previous: Option<&str>, force: bool) -> Answer<Outcome> {
        let mode = match t.kind {
            Kind::Web => 1,
            Kind::App => 2,
            Kind::Folder => 3,
            Kind::Project | Kind::File => 0,
            Kind::Root => return Err("缺少主目录".into()),
        };
        let path = cstring(&t.path)?;
        let app = cstring(t.app.as_deref().unwrap_or_default())?;
        let prev = cstring(previous.unwrap_or_default())?;
        // Strings live through the call. No pointers are retained by AppKit.
        let json = unsafe {
            take(wb_open(
                path.as_ptr(),
                app.as_ptr(),
                mode,
                prev.as_ptr(),
                force,
            ))
        }?
        .ok_or("系统没有返回打开结果")?;
        serde_json::from_str(&json).map_err(|_| "无法读取系统打开结果".into())
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::*;
    pub fn thumbnail(_: &str, _: i32) -> Answer<String> {
        Err("暂不支持预览".into())
    }
    pub fn reveal(_: &str) -> Answer<String> {
        Err("暂不支持定位".into())
    }
    pub fn trusted() -> bool {
        false
    }
    pub fn choose(_: Kind) -> Answer<Option<String>> {
        Err("此平台的文件选择器尚未接入".into())
    }
    pub fn place(_: &Target, _: &str) -> Answer<String> {
        Err("此平台尚未接入窗口布局".into())
    }
    pub fn presence(_: &Target) -> Option<bool> {
        None
    }
    pub fn open(_: &Target, _: Option<&str>, _: bool) -> Answer<Outcome> {
        Err("此平台的启动适配器尚未接入".into())
    }
}
