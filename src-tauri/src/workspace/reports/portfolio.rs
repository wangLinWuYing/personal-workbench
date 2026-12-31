use super::{Answer, Deserialize};
use std::fmt::Write;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    name: String,
    copy: Option<String>,
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    label: String,
    body: String,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(super) fn render(range: &str, pages: &[Page]) -> Answer<String> {
    const LIMIT: usize = 1024 * 1024;
    if pages.is_empty() || range.trim().is_empty() || pages.iter().any(|p| p.items.is_empty()) {
        return Err("请先选择要导出的内容".into());
    }
    let count: usize = pages.iter().map(|p| p.items.len()).sum();
    let range = escape(range);
    let mut doc = format!(
        r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>七日作品集 · {range}</title><style>{}</style></head><body><main>
<header><small>素序工作台　/　{range}</small><h1>七日作品集</h1><div>{} 个项目 · {count} 项</div></header>"#,
        include_str!("portfolio.css"),
        pages.len()
    );
    for (index, page) in pages.iter().enumerate() {
        write!(
            doc,
            "<section><h2><small>{:02}</small>{}</h2>",
            index + 1,
            escape(&page.name)
        )
        .unwrap();
        if let Some(copy) = page.copy.as_ref().filter(|c| !c.is_empty()) {
            write!(doc, "<p>{}</p>", escape(copy)).unwrap();
        }
        doc.push_str("<ul>");
        for item in &page.items {
            write!(
                doc,
                "<li><b>{}</b><span>{}</span></li>",
                escape(&item.label),
                escape(&item.body)
            )
            .unwrap();
            if doc.len() > LIMIT {
                return Err("汇报单超过 1 MB，请分批导出".into());
            }
        }
        doc.push_str("</ul></section>");
    }
    doc.push_str("</main></body></html>");
    if doc.len() > LIMIT || doc.contains('\0') {
        return Err("请检查汇报单内容，最多 1 MB".into());
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Page {
        Page {
            name: "松 & 石 <img>".into(),
            copy: Some("</p><script>alert(1)</script>".into()),
            items: vec![Item {
                label: "<标签>".into(),
                body: "原文\n第二行".into(),
            }],
        }
    }

    #[test]
    fn offline_document_keeps_text_and_only_text() {
        let doc = render("</title>", &[page(), page()]).unwrap();
        assert!(doc.contains("default-src 'none'"));
        assert!(doc.contains("2 个项目 · 2 项"));
        for s in [
            "&lt;/title&gt;",
            "松 &amp; 石 &lt;img&gt;",
            "&lt;script&gt;",
            "&lt;标签&gt;",
            "原文\n第二行",
        ] {
            assert!(doc.contains(s));
        }
        assert!(!doc.contains("<script") && !doc.contains("<img"));
        assert!(serde_json::from_str::<Page>(
            r#"{"name":"A","items":[{"label":"B","body":"C","path":"secret"}]}"#
        )
        .is_err());
    }

    #[test]
    fn reject_empty_nul_and_oversized_documents() {
        assert!(render("七天", &[]).is_err());
        assert!(render("七\0天", &[page()]).is_err());
        let mut huge = page();
        huge.items[0].body = "&".repeat(220_000);
        assert!(render("七天", &[huge]).is_err());
    }
}
