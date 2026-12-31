use super::*;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn wb_report_key() -> *mut c_char;
        fn wb_key_edit(remove: bool) -> i32;
        fn wb_save_report(body: *const c_char, html: bool) -> i32;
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
        html: bool,
    ) -> Answer<bool> {
        let saving = body.is_some();
        let code = if let Some(body) = body {
            let text = CString::new(body).map_err(error)?;
            unsafe { wb_save_report(text.as_ptr(), html) }
        } else {
            unsafe { wb_key_edit(remove) }
        };
        match code {
            1 => Ok(true),
            0 => Ok(false),
            _ if saving => Err("文件未保存，请检查保存位置和可用空间".into()),
            _ => Err("请检查钥匙串权限或密钥格式".into()),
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
pub(super) fn dialog(_: Option<String>, _: bool, _: bool) -> Answer<bool> {
    Err("此平台暂不支持".into())
}
