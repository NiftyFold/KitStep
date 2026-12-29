use super::*;
use crate::storage::{AppPaths, MemorySecrets, ProxyMode};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

fn desktop() -> (tempfile::TempDir, Desktop) {
    let dir = tempfile::tempdir().unwrap();
    let d = Desktop::new(
        AppPaths::new(dir.path()),
        Arc::new(MemorySecrets::default()),
    )
    .unwrap();
    (dir, d)
}

fn server(
    count: usize,
    handler: impl Fn(&str, &str, Value) -> (u16, Value) + Send + 'static,
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for (i, stream) in listener.incoming().take(count).enumerate() {
            let mut stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut r = BufReader::new(&stream);
            let mut headers = String::new();
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                headers.push_str(&line);
            }
            let n = headers
                .lines()
                .find_map(|s| {
                    s.to_lowercase()
                        .strip_prefix("content-length: ")?
                        .parse::<usize>()
                        .ok()
                })
                .unwrap_or(0);
            let mut data = vec![0; n];
            r.read_exact(&mut data).unwrap();
            let body = if n == 0 {
                Value::Null
            } else {
                serde_json::from_slice(&data).unwrap()
            };
            let (code, response) = handler(headers.lines().next().unwrap(), &headers, body);
            let body = response.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {code} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nX-Request: {i}\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("http://{addr}")
}
fn config(url: String) -> Config {
    Config {
        ai_enabled: true,
        ai_base_url: url,
        ai_provider_preset: "ollama".into(),
        ai_model: "local-model".into(),
    }
}
fn github(url: String) -> GitHubReleaseSource {
    let mut gh = GitHubReleaseSource::anonymous(&ProxyMode::Direct).unwrap();
    gh.mock = Some((url, Arc::default()));
    gh
}
fn response(reply: Value) -> (u16, Value) {
    let fence = "\x60\x60\x60";
    (
        200,
        json!({"choices":[{"message":{"content":format!("{fence}json\n{reply}\n{fence}")}}]}),
    )
}
fn file(n: usize) -> Input {
    Input::Cleaner {
        path: format!(r"C:\Users\RUNNER~1\AppData\Local\Temp\pending\{n}.exe"),
        bytes: 4321,
        modified: 40,
        product: "样例".into(),
        version: "2".into(),
        publisher: "Local".into(),
    }
}
fn repo(name: &str) -> Input {
    Input::Repo {
        name: name.into(),
        exe: format!(r"C:\Users\用户\{name}.exe"),
        publisher: "Demo".into(),
    }
}
#[test]
fn credentials_are_separate_and_endpoint_bound() -> Result<()> {
    let (_dir, d) = desktop();
    assert!(!status(&d)?.ready);
    d.secrets.set_github_token("gh-test")?;
    let cloud = Config {
        ai_enabled: true,
        ..Config::default()
    };
    assert!(save(&d, cloud.clone(), String::new()).is_err());
    assert!(save(&d, cloud, "mock-ai-key".into())?.ready);
    assert!(!serde_json::to_string(&status(&d)?)?.contains("mock-ai-key"));
    assert!(!d.store.export()?.contains("mock-ai-key"));
    assert!(
        client::Chat::new(
            &d,
            config("https://elsewhere.invalid/v1".into()),
            String::new()
        )
        .is_err()
    );
    d.secrets.delete_ai_key()?;
    assert!(!status(&d)?.ready);
    assert_eq!(d.secrets.github_token()?.as_deref(), Some("gh-test"));
    Ok(())
}
#[test]
fn redaction_covers_unicode_short_names_and_case() {
    for (source, expected) in [
        (r"c:\uSeRs\中文 用户\Tools", r"%USERPROFILE%\Tools"),
        (r"D:\USERS\RUNNER~1\APPDATA\Local\Temp\a", r"%TEMP%\a"),
        ("D:/Users/小明/AppData/Roaming/a", "%APPDATA%/a"),
        (r"C:\Users\中文\AppData\Local\Foo", r"%LOCALAPPDATA%\Foo"),
    ] {
        assert_eq!(privacy::redact(source), expected);
    }
    if let Ok(temp) = std::env::var("TEMP") {
        assert_eq!(
            privacy::redact(&format!(
                r"{}\fixture",
                temp.to_lowercase().trim_end_matches('\\')
            )),
            r"%TEMP%\fixture"
        );
    }
}
#[tokio::test]
async fn auth_failure_never_echoes_response_or_key() {
    let (_dir, d) = desktop();
    let url = server(1, |_, headers, _| {
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("authorization: bearer fixture-secret")
        );
        (401, json!({"error":"fixture-secret"}))
    });
    let err = test(&d, config(url), "fixture-secret".into())
        .await
        .unwrap_err()
        .to_string();
    assert!(!err.contains("fixture-secret") && err.contains("认证失败"));
}
#[tokio::test]
async fn batch_cache_refresh_malformed_item_and_cancel() -> Result<()> {
    let (_dir, d) = desktop();
    let sizes = Arc::new(Mutex::new(Vec::new()));
    let observed = sizes.clone();
    let url = server(3, move |request, headers, body| {
        assert_eq!(request, "POST /v1/chat/completions HTTP/1.1");
        assert!(!headers.to_lowercase().contains("authorization"));
        assert_eq!(body["model"], "local-model");
        assert!(!body.to_string().contains("RUNNER~1"));
        let input: Vec<Value> =
            serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
        observed.lock().unwrap().push(input.len());
        assert_eq!(input[0]["folder"], "pending");
        response(Value::Array(
            input
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    if i == 4 {
                        json!({"id":i,"software_guess":1})
                    } else {
                        json!({"id":i,"software_guess":"安装包","delete_impact":"可重新下载"})
                    }
                })
                .collect(),
        ))
    });
    let mut settings = d.store.settings()?;
    settings.proxy = ProxyMode::Custom("http://127.0.0.1:1".into());
    d.store.set_settings(&settings)?;
    save(&d, config(url), String::new())?;
    let files: Vec<_> = (0..8).map(file).collect();
    let token = AtomicBool::new(false);
    let rows = run(&d, &files, false, &token, |_| {}).await?;
    assert_eq!(rows.len(), 8);
    assert!(rows[4].error.is_some());
    assert_eq!(d.store.ai_count()?, 7);
    assert_eq!(cached(&d.store, &files)?.len(), 7);
    assert_eq!(run(&d, &files[..3], false, &token, |_| {}).await?.len(), 3);
    run(&d, &files, true, &token, |p| {
        if p.done == 6 {
            token.store(true, Ordering::Release)
        }
    })
    .await?;
    assert_eq!(*sizes.lock().unwrap(), [6, 2, 6]);
    d.store.clear_ai_cache()?;
    assert_eq!(d.store.ai_count()?, 0);
    assert!(run(&d, &files, false, &token, |_| {}).await?.is_empty());
    Ok(())
}
#[tokio::test]
async fn lookup_filters_hallucinations_archives_and_closed_source() -> Result<()> {
    let (_dir, d) = desktop();
    let llm = server(1, |_, _, body| {
        assert!(!body.to_string().contains("用户"));
        response(json!([
            {"id":0,"candidates":["owner/tool","fake/missing"]},
            {"id":1,"candidates":["owner/archive","owner/norelease"]},
            {"id":2,"candidates":[]},
            {"id":3,"candidates":["../x","evil.org/path/repo"]}
        ]))
    });
    let gh = server(6, |req, _, _| {
        let path = req.split_whitespace().nth(1).unwrap();
        match path {
            "/repos/owner/tool/releases/latest" => (
                200,
                json!({"tag_name":"v2","prerelease":false,"draft":false,"assets":[{"name":"setup.exe"}]}),
            ),
            "/repos/fake/missing" | "/repos/owner/norelease/releases/latest" => (404, json!({})),
            "/repos/owner/tool" | "/repos/owner/norelease" | "/repos/owner/archive" => (
                200,
                json!({"full_name":&path[7..],"private":false,"archived":path.ends_with("archive"),"size":40,"description":"Verified description"}),
            ),
            _ => panic!("Unexpected request {path}"),
        }
    });
    let s = Session {
        chat: client::Chat::new(&d, config(llm), String::new())?,
        db: &d.store,
        github: Some(github(gh)),
    };
    let inputs = [repo("Tool"), repo("Archive"), repo("微信"), repo("Unknown")];
    let rows = s
        .process(&inputs, false, &AtomicBool::new(false), |_| {})
        .await?;
    for r in &rows {
        let Some(Answer::Repo { verified }) = &r.answer else {
            panic!("{:?}", r.error)
        };
        assert_eq!(verified.len(), usize::from(r.index == 0));
    }
    let cached = serde_json::to_string(&cached(&d.store, &inputs)?)?;
    assert!(cached.contains("owner/tool") && cached.contains("Verified description"));
    assert!(
        !cached.contains("missing") && !cached.contains("archive") && !cached.contains("norelease")
    );
    Ok(())
}
#[tokio::test]
async fn summaries_only_use_public_release_body_and_cap_bullets() -> Result<()> {
    let (_dir, d) = desktop();
    let gh = server(1, |_, headers, _| {
        assert!(!headers.to_lowercase().contains("authorization"));
        (
            200,
            json!({"tag_name":"v2","draft":false,"prerelease":false,"body":r"New UI C:\Users\张三\test","assets":[]}),
        )
    });
    let llm = server(1, |_, _, body| {
        let text = body.to_string();
        assert!(
            text.contains("New UI")
                && text.contains("%USERPROFILE%")
                && !text.contains("张三")
                && !text.contains("private memo")
        );
        response(
            json!([{"id":0,"advice":"建议升级","bullets":["A","B","C","D"],"compat":"留意兼容"}]),
        )
    });
    let s = Session {
        chat: client::Chat::new(&d, config(llm), String::new())?,
        db: &d.store,
        github: Some(github(gh)),
    };
    let input = |notes: &str| Input::Release {
        repo: "owner/tool".into(),
        tag: "v2".into(),
        notes: notes.into(),
        pre: false,
    };
    let rows = s
        .process(
            &[input("private memo")],
            false,
            &AtomicBool::new(false),
            |_| {},
        )
        .await?;
    assert!(matches!(&rows[0].answer,Some(Answer::Release{bullets,..}) if bullets.len()==3));
    assert_ne!(input("old").key(), input("new").key());
    Ok(())
}

#[test]
fn parse_tolerates_prose_and_code_fences() -> Result<()> {
    let wrapped =
        "以下是分析结果：\n```json\n[{\"id\":0,\"advice\":\"建议升级\"}]\n```\n以上仅供参考。";
    assert_eq!(parse(wrapped)?.len(), 1);
    let inline = "结果如下：{\"id\":0,\"advice\":\"常规小修\"}";
    assert_eq!(parse(inline)?.len(), 1);
    assert!(parse("not valid json at all").is_err());
    Ok(())
}
