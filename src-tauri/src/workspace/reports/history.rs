use super::*;

fn history(db: &Connection) -> Answer<Vec<Report>> {
    let mut stmt = db
        .prepare("SELECT document FROM reports ORDER BY rowid DESC")
        .map_err(error)?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?;
    rows.map(|s| serde_json::from_str(&s.map_err(error)?).map_err(error))
        .collect()
}
fn current(db: &Connection, key: &str) -> Answer<Option<(u64, Fact)>> {
    db.query_row(
        "SELECT revision,kind,title,detail,observed,occurred,done FROM memory_entries
 WHERE id=?1 AND (kind='note' OR observed>=?2)",
        params![key, now().saturating_sub(90 * 86400)],
        |r| {
            Ok((
                r.get(0)?,
                Fact {
                    kind: r.get(1)?,
                    title: r.get(2)?,
                    detail: r.get(3)?,
                    observed: r.get(4)?,
                    occurred: r.get(5)?,
                    done: r.get(6)?,
                },
            ))
        },
    )
    .optional()
    .map_err(error)
}
fn title(db: &Connection, r: &Report) -> Answer<String> {
    let date = |t: u64| {
        db.query_row("SELECT date(?1,'unixepoch','localtime')", [t], |r| {
            r.get::<_, String>(0)
        })
        .map_err(error)
    };
    let start = date(r.period.from)?;
    let end = date(r.period.until - 1)?;
    let span = if start == end {
        start
    } else {
        format!("{start} 至 {end}")
    };
    Ok(format!("{} · {span}", r.period.kind))
}
#[derive(Serialize)]
pub struct Impact {
    pub id: String,
    pub title: String,
    created: u64,
}
pub(super) fn affected(db: &Connection, key: &str) -> Answer<Vec<Impact>> {
    let mut result = vec![];
    for report in history(db)? {
        if report
            .parts
            .iter()
            .any(|p| p.refs.iter().any(|r| r.id == key))
        {
            result.push(Impact {
                title: title(db, &report)?,
                id: report.id,
                created: report.created,
            });
        }
    }
    Ok(result)
}

#[derive(Deserialize, Default)]
pub struct SyncChoice {
    pub seen: Vec<String>,
    pub selected: Vec<String>,
}
pub(in crate::workspace) fn synchronize(
    db: &Connection,
    key: &str,
    choice: Option<SyncChoice>,
) -> Answer<()> {
    let choice = choice.unwrap_or_default();
    let affected = affected(db, key)?;
    if !affected.iter().map(|x| &x.id).eq(&choice.seen)
        || !choice.selected.iter().all(|x| choice.seen.contains(x))
    {
        return Err("受影响的报告已变化，请重新确认".into());
    }
    for item in affected {
        let mut report = Report::load(db, &item.id)?;
        for part in &mut report.parts {
            if !part.refs.iter().any(|r| r.id == key) {
                continue;
            }
            if !choice.selected.contains(&item.id) {
                if current(db, key)?.is_none() {
                    for r in part.refs.iter_mut().filter(|r| r.id == key) {
                        r.status = "原始记录已删除".into()
                    }
                }
                continue;
            }
            // Rebuild only the selected section without resending data or keeping stale AI prose.
            let mut refs = vec![];
            let mut facts = vec![];
            for r in &part.refs {
                if let Some((revision, fact)) = current(db, &r.id)? {
                    if r.id == key || revision == r.revision {
                        facts.push(fact);
                        refs.push(Source {
                            id: r.id.clone(),
                            revision,
                            status: String::new(),
                        });
                    }
                }
            }
            part.body = if facts.is_empty() {
                "相关资料已移除，暂无可用依据。".into()
            } else {
                engine::extract(&facts)
            };
            part.refs = refs;
            part.service = Some(Service::Local);
            part.model = "同步更正".into();
            part.supplemental = false;
        }
        db.execute(
            "UPDATE reports SET document=?1 WHERE id=?2",
            params![serde_json::to_string(&report).map_err(error)?, item.id],
        )
        .map_err(error)?;
    }
    Ok(())
}

impl Report {
    pub(super) fn mark(&mut self, db: &Connection) -> Answer<()> {
        let mut lookup = db
            .prepare_cached(
                "SELECT revision FROM memory_entries WHERE id=?1 AND (kind='note' OR observed>=?2)",
            )
            .map_err(error)?;
        for part in &mut self.parts {
            for r in &mut part.refs {
                let revision: Option<u64> = lookup
                    .query_row(params![r.id, now().saturating_sub(90 * 86400)], |row| {
                        row.get(0)
                    })
                    .optional()
                    .map_err(error)?;
                if r.status.is_empty() {
                    r.status = match revision {
                        None => "原始记录已到期",
                        Some(n) if n != r.revision => "原始记录已更正",
                        _ => "可追溯",
                    }
                    .into();
                }
            }
        }
        Ok(())
    }
    pub(super) fn markdown(&mut self, db: &Connection) -> Answer<String> {
        self.mark(db)?;
        let mut text = format!("# {}\n\n按项目分别处理，在本机合并。\n", title(db, self)?);
        for part in &self.parts {
            let name = part
                .name
                .replace(['\r', '\n'], " ")
                .replace(['#', '[', ']', '<', '>', '!'], "");
            text.push_str(&format!("\n## {name}\n\n"));
            if part.body.is_empty() {
                text.push_str(&format!("待补充 · {}\n", part.issue));
                continue;
            }
            text.push_str(&format!(
                "{} · {} 条记录{}\n\n",
                part.label(),
                part.refs.len(),
                if part.supplemental {
                    " · 含本次临时资料"
                } else {
                    ""
                }
            ));
            for line in part.body.lines() {
                text.push_str(&format!("    {line}\n"))
            }
            let issues = part.refs.iter().filter(|r| r.status != "可追溯").count();
            if issues > 0 {
                text.push_str(&format!("\n有 {issues} 条原始依据已变化或到期。\n"))
            }
        }
        Ok(text)
    }
}
impl Part {
    fn label(&self) -> String {
        let name = match self.service {
            Some(Service::Deepseek) => "DeepSeek",
            Some(Service::Codex) => "Codex",
            _ => "本机摘录",
        };
        format!("{name} {}", self.model)
    }
}
pub(super) fn catalog(store: &Store) -> Answer<serde_json::Value> {
    let mut grants = vec![];
    for p in &store.projects {
        if let Some((g, _)) = grant(&store.db, &p.id)? {
            grants.push(g)
        }
    }
    let mut reports = vec![];
    for r in history(&store.db)? {
        reports.push(serde_json::json!({"id":r.id,"created":r.created,"title":title(&store.db,&r)?,"count":r.parts.len(),"pending":r.parts.iter().filter(|p|p.body.is_empty()).count()}));
    }
    Ok(serde_json::json!({"grants":grants,"reports":reports}))
}
pub(super) fn evidence(db: &Connection, report: &str, project: &str) -> Answer<serde_json::Value> {
    let r = Report::load(db, report)?;
    let p = r
        .parts
        .iter()
        .find(|p| p.project == project)
        .ok_or("找不到报告分段")?;
    let mut result = vec![];
    for s in &p.refs {
        result.push(
            current(db, &s.id)?
                .filter(|(rev, _)| *rev == s.revision)
                .map(|(_, f)| f),
        );
    }
    serde_json::to_value(result).map_err(error)
}
