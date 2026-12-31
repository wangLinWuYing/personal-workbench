use super::*;
use crate::workspace::{
    memory::Edit,
    tests::{draft, selected},
};

fn fixture() -> (Workspace, Report) {
    let ws = Workspace::new(None).unwrap();
    let mut s = ws.store().unwrap();
    selected(&mut s);
    let mut projects = vec![];
    for (i, text) in ["完成标记 ALPHA 的验证", "禁止发送 BETA"]
        .iter()
        .enumerate()
    {
        let mut c = draft();
        if i == 1 {
            c.root = "/example/other".into();
            c.name = "设计".into()
        }
        let project = s.save(None, 0, c, false).unwrap();
        s.edit_with_reports(
            Edit::Note {
                ticket: false,
                project: project.clone(),
                title: "验证".into(),
                detail: text.to_string(),
            },
            None,
        )
        .unwrap();
        s.db.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed) VALUES(?1,?2,'file','live','新增文件','DENIED',?3)",params![id(),project,now()]).unwrap();
        projects.push(project);
    }
    let r = Report::new(
        &s,
        Period {
            from: now() - 86400,
            until: now() + 3600,
            kind: "周报".into(),
        },
        projects,
    )
    .unwrap();
    r.save(&s.db).unwrap();
    drop(s);
    (ws, r)
}
fn allow(ws: &Workspace, part: &Part, service: Service) -> Selection {
    let g = Grant {
        project: part.project.clone(),
        service,
        model: match service {
            Service::Deepseek => "deepseek-flash",
            _ => "",
        }
        .into(),
        fields: vec!["note".into()],
        local_only: service != Service::Deepseek,
    };
    save_grant(&ws.store().unwrap(), &g).unwrap();
    Selection {
        only: None,
        project: g.project,
        extras: vec![],
    }
}
fn view(ws: &Workspace, r: &Report, s: &Selection) -> Input {
    prepare(&ws.store().unwrap(), &r.period, s).unwrap()
}
fn get(ws: &Workspace, r: &Report) -> Report {
    Report::load(&ws.store().unwrap().db, &r.id).unwrap()
}
async fn fill(ws: &Workspace, r: &Report, s: &Selection, ticket: String) {
    generate(ws, &Jobs::default(), r.id.clone(), s.clone(), ticket)
        .await
        .unwrap();
}
#[test]
fn scoped_payload_and_sensitive_opt_in() {
    let (ws, r) = fixture();
    for service in [Service::Local, Service::Deepseek] {
        let mut s = allow(&ws, &r.parts[0], service);
        let input = view(&ws, &r, &s);
        let payload = engine::payload(&input, &r.period).to_string();
        assert!(payload.contains("ALPHA"));
        for denied in ["DENIED", "BETA", "example.invalid", "/example/", &s.project] {
            assert!(!payload.contains(denied))
        }
        s.extras.push(Extra {
            kind: "code".into(),
            body: "SECRET".into(),
        });
        let store = ws.store().unwrap();
        assert!(prepare(&store, &r.period, &s).is_err());
        let (mut g, _) = grant(&store.db, &s.project).unwrap().unwrap();
        g.fields.push("code".into());
        save_grant(&store, &g).unwrap();
        assert!(prepare(&store, &r.period, &s).is_ok());
        g.local_only = true;
        g.service = Service::Deepseek;
        g.model = "deepseek-flash".into();
        assert!(save_grant(&store, &g).is_err());
        g.service = Service::Codex;
        g.local_only = false;
        assert!(save_grant(&store, &g).is_err());
    }
}
#[tokio::test]
async fn partial_retries_recheck_consent_and_never_replace_success() {
    let (ws, r) = fixture();
    let a = allow(&ws, &r.parts[0], Service::Local);
    let b = allow(&ws, &r.parts[1], Service::Local);
    let stale = view(&ws, &r, &b).ticket;
    ws.store()
        .unwrap()
        .db
        .execute("DELETE FROM report_grants WHERE project=?1", [&b.project])
        .unwrap();
    fill(&ws, &r, &a, view(&ws, &r, &a).ticket).await;
    fill(&ws, &r, &b, stale.clone()).await;
    let first = get(&ws, &r);
    assert!(first.parts[0].body.contains("ALPHA") && first.parts[1].issue.contains("授权"));
    assert!(first.pending(&a.project).is_err());
    allow(&ws, &r.parts[1], Service::Local);
    fill(&ws, &r, &b, stale).await;
    assert!(get(&ws, &r).parts[1].body.is_empty());
    fill(&ws, &r, &b, view(&ws, &r, &b).ticket).await;
    let mut end = get(&ws, &r);
    assert_eq!(end.parts[0].body, first.parts[0].body);
    assert_eq!(end.period.from, r.period.from);
    assert!(end.parts[1].body.contains("BETA"));
    let text = end.markdown(&ws.store().unwrap().db).unwrap();
    assert!(text.contains("ALPHA") && text.contains("BETA") && !text.contains("DENIED"));
}
#[tokio::test]
async fn selective_correction_deletion_and_expiry() {
    let (ws, r) = fixture();
    let s = allow(&ws, &r.parts[0], Service::Local);
    fill(&ws, &r, &s, view(&ws, &r, &s).ticket).await;
    let mut other = get(&ws, &r);
    other.id = id();
    let key = other.parts[0].refs[0].id.clone();
    let db = ws.store().unwrap();
    other.save(&db.db).unwrap();
    let update = || Edit::Update {
        id: key.clone(),
        revision: 1,
        title: "验证".into(),
        detail: "已修正".into(),
    };
    assert!(db.edit_with_reports(update(), None).is_err());
    let choice = || {
        Some(history::SyncChoice {
            seen: vec![other.id.clone(), r.id.clone()],
            selected: vec![r.id.clone()],
        })
    };
    db.edit_with_reports(update(), choice()).unwrap();
    let read = |id: &str| Report::load(&db.db, id).unwrap();
    assert!(read(&r.id).parts[0].body.contains("已修正"));
    assert_eq!(read(&other.id).parts[0].body, other.parts[0].body);
    db.edit_with_reports(
        Edit::Delete {
            id: key,
            revision: 2,
        },
        choice(),
    )
    .unwrap();
    assert!(read(&r.id).parts[0].refs.is_empty());
    assert_eq!(read(&other.id).parts[0].refs[0].status, "原始记录已删除");
    let file: String = db
        .db
        .query_row(
            "SELECT id FROM memory_entries WHERE project=?1 AND kind='file'",
            [&s.project],
            |r| r.get(0),
        )
        .unwrap();
    other.parts[0].refs = vec![Source {
        id: file.clone(),
        revision: 1,
        status: String::new(),
    }];
    other.save(&db.db).unwrap();
    db.db
        .execute("DELETE FROM memory_entries WHERE id=?1", [file])
        .unwrap();
    let mut expired = read(&other.id);
    expired.mark(&db.db).unwrap();
    assert_eq!(expired.parts[0].refs[0].status, "原始记录已到期");
    assert_eq!(expired.parts[0].body, other.parts[0].body);
}
#[test]
fn tool_responses_are_rejected() {
    let mut response =
        json!({"choices":[{"finish_reason":"stop","message":{"content":"验证完成 [1]"}}]});
    assert!(engine::parse_response(&response).is_ok());
    response["choices"][0]["message"]["tool_calls"] = json!([{}]);
    assert!(engine::parse_response(&response).is_err());
}
#[tokio::test]
async fn deepseek_mock_transport_sends_one_project_and_rejects_redirects() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let (ws, r) = fixture();
    let s = allow(&ws, &r.parts[0], Service::Deepseek);
    let input = view(&ws, &r, &s);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = server.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        for status in ["200 OK", "307 Temporary Redirect"] {
            let (mut stream, _) = server.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut bytes = vec![];
            let mut buf = [0u8; 8192];
            loop {
                let n = stream.read(&mut buf).unwrap();
                assert_ne!(n, 0);
                bytes.extend_from_slice(&buf[..n]);
                if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&bytes[..i]).to_ascii_lowercase();
                    let size = header
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    if bytes.len() < i + 4 + size {
                        continue;
                    }
                    assert!(header.contains("authorization: bearer fixture"));
                    let body = std::str::from_utf8(&bytes[i + 4..]).unwrap();
                    assert!(body.contains("ALPHA") && body.contains("deepseek-flash"));
                    assert!(
                        !body.contains("DENIED")
                            && !body.contains("BETA")
                            && !body.contains("fixture")
                    );
                    break;
                }
            }
            let msg =
                r#"{"choices":[{"finish_reason":"stop","message":{"content":"验证完成 [1]"}}]}"#;
            let redirect = if status.starts_with("307") {
                format!("Location: http://{addr}/unexpected\r\n")
            } else {
                String::new()
            };
            write!(stream,"HTTP/1.1 {status}\r\n{redirect}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{msg}",msg.len()).unwrap();
        }
    });
    let client = engine::client().unwrap();
    let post = || {
        client
            .post(format!("http://{addr}/chat/completions"))
            .bearer_auth("fixture")
            .json(&engine::payload(&input, &r.period))
    };
    let answer = engine::request(post()).await.unwrap();
    let text = engine::parse_response(&answer).unwrap();
    engine::validate_sources(&text, input.facts.len()).unwrap();
    assert!(engine::validate_sources("[2]", 1).is_err());
    assert!(engine::validate_sources("missing", 1).is_err());
    assert!(engine::request(post()).await.unwrap_err().contains("307"));
    handle.join().unwrap();
}
#[tokio::test]
async fn cancellation_and_timeout_interrupt_pending_requests() {
    use std::time::Duration;
    let jobs = Jobs::default();
    let (tx, mut rx) = tokio::sync::watch::channel(false);
    jobs.0.lock().unwrap().insert("demo".into(), tx);
    let waiting = std::future::pending::<Answer<()>>;
    let timeout = controlled(&mut rx, waiting(), Duration::from_millis(5))
        .await
        .unwrap_err();
    assert!(timeout.contains("超时"));
    jobs.cancel("demo").unwrap();
    let cancelled = controlled(&mut rx, waiting(), Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(cancelled.contains("取消"));
}

#[test]
fn preview_ticket_binds_period_supplement_and_project() {
    let (ws, r) = fixture();
    let mut selection = allow(&ws, &r.parts[0], Service::Deepseek);
    let store = ws.store().unwrap();
    let (mut g, _) = grant(&store.db, &selection.project).unwrap().unwrap();
    g.fields.push("image".to_owned());
    save_grant(&store, &g).unwrap();
    selection.extras.push(Extra {
        kind: "image".into(),
        body: "iVBORw0KGgo=".into(),
    });
    let input = prepare(&store, &r.period, &selection).unwrap();
    let payload = engine::payload(&input, &r.period);
    assert_eq!(
        payload["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/png;base64,iVBORw0KGgo="
    );
    assert!(payload.to_string().contains("ALPHA"));
    let mut other = r.clone();
    other.period.from -= 1;
    assert!(checked(&store, &other, &selection, &input.ticket).is_err());
    selection.extras.clear();
    assert!(checked(&store, &r, &selection, &input.ticket).is_err());
    assert!(checked(
        &store,
        &r,
        &Selection {
            only: None,
            project: r.parts[1].project.clone(),
            extras: vec![]
        },
        &input.ticket
    )
    .is_err());
}

#[test]
fn portfolio_cannot_broaden_a_selection_or_mix_projects() {
    let (ws, r) = fixture();
    let mut selection = allow(&ws, &r.parts[0], Service::Local);
    let id = view(&ws, &r, &selection).refs[0].id.clone();
    let other = view(&ws, &r, &allow(&ws, &r.parts[1], Service::Local)).refs[0]
        .id
        .clone();
    let s = ws.store().unwrap();
    s.db.execute("INSERT INTO memory_entries(id,project,kind,source,title,detail,observed) VALUES('x',?,'note','manual','决定','private',?)",params![selection.project,now()]).unwrap();
    selection.only = Some(vec![id.clone()]);
    let input = prepare(&s, &r.period, &selection).unwrap();
    assert_eq!(input.facts.len(), 1);
    assert_eq!(input.refs[0].id, id);
    for ids in [vec![], vec![other], vec![id.clone(), id]] {
        selection.only = Some(ids);
        assert!(prepare(&s, &r.period, &selection).is_err());
    }
}
