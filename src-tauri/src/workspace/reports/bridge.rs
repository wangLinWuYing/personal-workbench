use super::*;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn wb_report_key() -> *mut c_char;
        fn wb_key_edit(remove: bool) -> i32;
        fn wb_save_report(body: *const c_char) -> i32;
        fn wb_free(value: *mut c_char);
    }
    pub(in crate::workspace::reports) fn key() -> Answer<String> {
        let ptr = unsafe { wb_report_key() };
        if ptr.is_null() {
            return Err("请先在钥匙串中保存 DeepSeek 密钥或允许读取".into());
        }
        let key = unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .map(str::to_owned)
            .map_err(|_| "密钥格式错误".to_owned());
        unsafe { wb_free(ptr) };
        key
    }
    pub(in crate::workspace::reports) fn dialog(
        body: Option<String>,
        remove: bool,
    ) -> Answer<bool> {
        let code = if let Some(body) = body {
            let text = CString::new(body).map_err(error)?;
            unsafe { wb_save_report(text.as_ptr()) }
        } else {
            unsafe { wb_key_edit(remove) }
        };
        match code {
            1 => Ok(true),
            0 => Ok(false),
            _ => Err("未能完成操作，请检查钥匙串权限、密钥格式或保存位置".into()),
        }
    }
}
#[cfg(target_os = "macos")]
pub(super) use mac::*;
#[cfg(not(target_os = "macos"))]
pub(super) fn key() -> Answer<String> {
    Err("此平台尚未接入凭据库".into())
}
#[cfg(not(target_os = "macos"))]
pub(super) fn dialog(_: Option<String>, _: bool) -> Answer<bool> {
    Err("此平台暂不支持".into())
}
