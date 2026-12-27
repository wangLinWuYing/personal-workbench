//! Selection authority is issued by the native chooser or a main-window drop.
//! Neither a webview-supplied path nor a directory grants access to descendants.
use super::model::{Config, Kind, Mode, Record, Target};
use crate::Answer;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

#[derive(Serialize, Clone, Debug)]
pub struct Pick {
    pub kind: Kind,
    pub path: String,
    pub name: String,
}

pub fn leaf(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path);
    name.strip_suffix(".app").unwrap_or(name).to_string()
}

fn classify(path: &Path) -> Answer<Kind> {
    let meta = fs::metadata(path).map_err(|_| "找不到目标或没有访问权限，请检查文件和磁盘连接")?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if meta.is_dir() {
        return match ext.as_str() {
            "app" => {
                if !path.join("Contents/Info.plist").is_file() {
                    return Err("无法识别这个应用包".into());
                }
                Ok(Kind::App)
            }
            "xcodeproj" | "xcworkspace" | "playground" | "pages" | "numbers" | "key" | "rtfd"
            | "photoslibrary" | "logicx" | "band" | "sketch" => Ok(Kind::File),
            _ => Ok(Kind::Folder),
        };
    }
    if !meta.is_file() {
        return Err("请选择普通文件、目录或应用".into());
    }
    Ok(Kind::File)
}

pub fn pick(input: &Path) -> Answer<Pick> {
    if !input.is_absolute() {
        return Err("请选择绝对路径".into());
    }
    let p = fs::canonicalize(input).map_err(|_| "无法访问所选位置，请检查路径和访问权限")?;
    let kind = classify(&p)?;
    let path = p.to_str().ok_or("路径不是有效的 UTF-8 文本")?.to_string();
    if path.chars().any(char::is_control) {
        return Err("不支持含控制字符的路径".into());
    }
    Ok(Pick {
        name: leaf(&path),
        kind,
        path,
    })
}

fn allowed_kind(actual: Kind, requested: Kind) -> bool {
    actual == requested
        || (requested == Kind::Project && matches!(actual, Kind::File | Kind::Folder))
}

#[derive(Default)]
pub struct Choices(HashMap<String, HashSet<Kind>>);

impl Choices {
    fn allow(&mut self, path: &str, kind: Kind) {
        self.0.entry(path.to_owned()).or_default().insert(kind);
    }

    pub fn register(&mut self, picked: &Pick) {
        self.allow(&picked.path, picked.kind);
    }

    fn include_saved(&mut self, record: &Record) {
        self.allow(&record.config.root, Kind::Folder);
        for t in record
            .config
            .targets()
            .chain(record.last.iter().map(|l| &l.target))
        {
            if !matches!(t.kind, Kind::Web | Kind::Root) {
                // A file or directory can also be an explicit project in another plan.
                self.allow(&t.path, t.kind);
            }
            if let Some(app) = &t.app {
                self.allow(app, Kind::App);
            }
        }
    }
    pub(super) fn check(&self, text: &str, kind: Kind) -> Answer<()> {
        match self.0.get(text) {
            Some(kinds) if kinds.iter().any(|&actual| allowed_kind(actual, kind)) => Ok(()),
            _ => Err("请通过系统选择器或拖放来添加这个位置".into()),
        }
    }

    pub fn target(&self, t: &mut Target) -> Answer<()> {
        if let Some(app) = &t.app {
            self.check(app, Kind::App)?;
        }
        match t.kind {
            Kind::Root if !t.path.is_empty() => return Err("主目录跟随项目，请勿另填路径".into()),
            Kind::Root => (),
            Kind::App if t.app.is_some() => return Err("应用不能嵌套指定打开方式".into()),
            Kind::Project if t.app.is_none() => return Err("请指定用于打开工程的应用".into()),
            Kind::Web => t.path = web(&t.path)?,
            _ => self.check(&t.path, t.kind)?,
        }
        Ok(())
    }

    pub fn with_saved(&self, old: Option<&Record>) -> Self {
        let mut choices = Self(self.0.clone());
        if let Some(record) = old {
            choices.include_saved(record);
        }
        choices
    }

    pub fn validate(&self, c: &mut Config) -> Answer<()> {
        name(&mut c.name, 80, "项目")?;
        self.check(&c.root, Kind::Folder)?;
        if c.resources.len() > 200 || c.plans.len() > 30 {
            return Err("每个项目最多可关联 200 个资源、保存 30 套方案".into());
        }
        if let Some(next) = &mut c.next {
            self.target(next)?;
            if !next.remembers_method() {
                return Err("请为项目指定打开应用".into());
            }
        }
        let mut unique = HashSet::new();
        for r in &mut c.resources {
            name(&mut r.name, 128, "资源")?;
            self.target(&mut r.target)?;
            if matches!(r.target.kind, Kind::Root | Kind::Project)
                || r.target.path == c.root
                || !unique.insert(r.target.path.clone())
            {
                return Err("该资源已关联或与主目录重复".into());
            }
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for p in &mut c.plans {
            name(&mut p.name, 40, "方案")?;
            if p.id.is_empty()
                || p.id.len() > 80
                || !p
                    .id
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
                || !ids.insert(&p.id)
                || !names.insert(p.name.to_lowercase())
            {
                return Err("方案标识或名称重复，请更换名称".into());
            }
            if p.targets.is_empty() || p.targets.len() > 24 {
                return Err("每套方案需要 1 至 24 个目标".into());
            }
            let mut destinations = HashSet::new();
            for t in &mut p.targets {
                self.target(t)?;
                if !destinations.insert(fingerprint(&t.resolved(&c.root))) {
                    return Err(format!("「{}」中有重复目标，请合并后保存", p.name));
                }
            }
        }
        if let Some(pinned) = &c.pinned {
            c.plan(pinned)?;
        } else if c.mode == Mode::Fixed {
            return Err("请先选择一套要固定的方案".into());
        }
        Ok(())
    }
}

fn name(value: &mut String, limit: usize, label: &str) -> Answer<()> {
    *value = value.trim().to_string();
    if value.is_empty() || value.chars().count() > limit || value.chars().any(char::is_control) {
        return Err(format!("{label}名称需要 1 至 {limit} 个可见字符"));
    }
    Ok(())
}

fn web(s: &str) -> Answer<String> {
    let trimmed = s.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.len() > 4096
        || trimmed.chars().any(char::is_control)
        || trimmed.contains('\\')
        || !(lower.starts_with("http://") || lower.starts_with("https://"))
    {
        return Err("只支持 http 或 https 网页地址".into());
    }
    let url = url::Url::parse(trimmed).map_err(|_| "网页地址格式有误")?;
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err("请输入不含账号密码的完整网页地址".into());
    }
    Ok(url.to_string())
}

// Paths and URLs cannot contain NUL. A project file and a linked file opened
// with the same handler represent the same native destination.
pub fn fingerprint(t: &Target) -> String {
    format!("{}\0{}", t.path, t.app.as_deref().unwrap_or_default())
}

fn verify_path(path: &str, kind: Kind) -> Answer<()> {
    let p = pick(Path::new(path))?;
    if p.path != path || !allowed_kind(p.kind, kind) {
        return Err("位置或文件类型已变更，请重新选择".into());
    }
    Ok(())
}

pub fn preflight(t: &Target) -> Answer<()> {
    if let Some(app) = &t.app {
        verify_path(app, Kind::App)?;
    }
    match t.kind {
        Kind::Root => return Err("缺少主目录".into()),
        Kind::App if t.app.is_some() => return Err("无效的应用目标".into()),
        Kind::Web => {
            if web(&t.path)? != t.path {
                return Err("请重新保存网页地址".into());
            }
        }
        _ => verify_path(&t.path, t.kind)?,
    }
    if matches!(t.kind, Kind::File | Kind::Project) {
        let path = Path::new(&t.path);
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "command"
                | "sh"
                | "bash"
                | "zsh"
                | "fish"
                | "scpt"
                | "applescript"
                | "workflow"
                | "action"
                | "pkg"
                | "mpkg"
                | "dmg"
                | "exe"
                | "bat"
                | "cmd"
                | "ps1"
                | "lnk"
                | "webloc"
                | "url"
                | "terminal"
                | "tool"
                | "app"
                | "mobileconfig"
        ) {
            return Err("请在系统中手动处理脚本、安装包或快捷方式".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = fs::metadata(path).map_err(|_| "文件不可访问")?;
            if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                return Err("不自动打开可执行文件，请选择应用包或普通文档".into());
            }
        }
    }
    Ok(())
}
