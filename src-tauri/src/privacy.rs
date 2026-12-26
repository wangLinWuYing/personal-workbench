//! In-memory fixture only. No model client or external command is involved.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Copy, Clone, PartialEq)]
pub enum Project {
    ClipStack,
    Brand,
}
#[derive(Serialize, Deserialize, Debug, Copy, Clone, PartialEq)]
pub enum Field {
    Activity,
    Files,
    Git,
    Note,
    Source,
}
#[derive(Serialize, Deserialize, Debug, Copy, Clone, PartialEq)]
pub enum Provider {
    Local,
    Cloud,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Consent {
    pub project: Project,
    pub provider: Provider,
    pub fields: Vec<Field>,
}
#[derive(Serialize)]
pub struct Item {
    field: Field,
    value: &'static str,
}
#[derive(Serialize)]
pub struct Preview {
    project: Project,
    provider: Provider,
    items: Vec<Item>,
}

const FIXTURES: &[(Project, Field, &str)] = &[
    (Project::ClipStack, Field::Activity, "打开 ClipStack 工程"),
    (Project::ClipStack, Field::Files, "Panel.swift · 已修改"),
    (Project::ClipStack, Field::Git, "调整搜索框焦点逻辑"),
    (Project::ClipStack, Field::Note, "下一步验证方向键切换"),
    (
        Project::ClipStack,
        Field::Source,
        "let marker = \"PRIVATE_CLIP\"",
    ),
    (Project::Brand, Field::Files, "Palette.svg · 已新增"),
    (Project::Brand, Field::Note, "品牌设计 · 校对深色版"),
    (Project::Brand, Field::Source, "PRIVATE_BRAND"),
];

pub fn project_input(
    grant: &Consent,
    project: Project,
    provider: Provider,
) -> Result<Preview, &'static str> {
    if grant.project != project || grant.provider != provider {
        return Err("项目或服务与授权不匹配");
    }
    let items: Vec<_> = FIXTURES
        .iter()
        .filter(|(p, f, _)| *p == project && grant.fields.contains(f))
        .map(|(_, field, value)| Item {
            field: *field,
            value,
        })
        .collect();
    if items.is_empty() {
        return Err("没有可用的已选资料");
    }
    Ok(Preview {
        project,
        provider,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grant() -> Consent {
        Consent {
            project: Project::ClipStack,
            provider: Provider::Local,
            fields: vec![Field::Files],
        }
    }
    #[test]
    fn allowlist_excludes_body_and_other_project() {
        let preview = project_input(&grant(), Project::ClipStack, Provider::Local).unwrap();
        assert_eq!(preview.items.len(), 1);
        let text = serde_json::to_string(&preview).unwrap();
        assert!(text.contains("Panel.swift"));
        for secret in ["PRIVATE_CLIP", "PRIVATE_BRAND", "Palette", "方向键"] {
            assert!(!text.contains(secret));
        }
    }
    #[test]
    fn rejects_different_provider_or_project() {
        assert!(project_input(&grant(), Project::ClipStack, Provider::Cloud).is_err());
        assert!(project_input(&grant(), Project::Brand, Provider::Local).is_err());
    }
    #[test]
    fn no_fields_means_no_payload() {
        let mut c = grant();
        c.fields.clear();
        assert!(project_input(&c, c.project, c.provider).is_err());
    }
}

#[test]
fn explicitly_selected_source_does_not_include_other_projects() {
    let consent = Consent {
        project: Project::Brand,
        provider: Provider::Local,
        fields: vec![Field::Source],
    };
    let result = project_input(&consent, consent.project, consent.provider).unwrap();
    let text = serde_json::to_string(&result).unwrap();
    assert!(text.contains("PRIVATE_BRAND"));
    assert!(!text.contains("PRIVATE_CLIP"));
    assert_eq!(result.items.len(), 1);
}
