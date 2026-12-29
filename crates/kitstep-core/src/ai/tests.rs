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
        signature: 42,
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
    assert_ne!(
        input("old").key("m", Some("local")),
        input("new").key("m", Some("local"))
    );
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

#[tokio::test]
async fn models_use_bound_credentials_and_bypass_proxy() -> Result<()> {
    let (_dir, d) = desktop();
    let url = server(1, |req, headers, _| {
        assert_eq!(req, "GET /compatible/v1/models HTTP/1.1");
        assert!(
            headers
                .to_lowercase()
                .contains("authorization: bearer fixture-secret")
        );
        (
            200,
            json!({"data":[{"id":"z"},{"id":" a "},{"id":"a"},{"id":""},{"id":false},{"id":"fixture-secret"}]}),
        )
    });
    let mut settings = d.store.settings()?;
    settings.proxy = ProxyMode::Custom("http://127.0.0.1:1".into());
    d.store.set_settings(&settings)?;
    let base = format!("{url}/compatible/v1/");
    save(&d, config(base.clone()), "fixture-secret".into())?;
    assert_eq!(list_models(&d, base, String::new()).await?, ["a", "z"]);
    Ok(())
}

#[tokio::test]
async fn ollama_fallback_and_unsupported_models_keep_keys_private() -> Result<()> {
    let (_dir, d) = desktop();
    for code in [200, 404] {
        let url = server(2, move |req, _, _| match req {
            "GET /v1/models HTTP/1.1" => (code, json!({"data":[]})),
            "GET /api/tags HTTP/1.1" => (
                200,
                json!({"models":[{"name":"zephyr"},{"name":"llama:7b"},{"name":"zephyr"}]}),
            ),
            _ => panic!("unexpected route"),
        });
        assert_eq!(
            list_models(&d, url, String::new()).await?,
            ["llama:7b", "zephyr"]
        );
    }
    let url = server(2, |_, _, _| (404, json!({"error":"fixture-secret"})));
    let error = list_models(&d, url, "fixture-secret".into())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("手动输入") && !error.contains("fixture-secret"));
    Ok(())
}

fn translation(notes: &str) -> Input {
    Input::ReleaseTranslation {
        repo: "owner/tool".into(),
        tag: "v2".into(),
        pre: false,
        notes: notes.into(),
    }
}

#[tokio::test]
async fn full_translation_preserves_code_and_caches_by_body_and_model() -> Result<()> {
    let (_dir, d) = desktop();
    let notes = format!("{}\n- Run tool.exe v2", "a".repeat(16500));
    let input = [translation(&notes)];
    let gh = server(2, move |_, headers, _| {
        assert!(!headers.to_lowercase().contains("authorization"));
        (
            200,
            json!({"tag_name":"v2","draft":false,"prerelease":false,"body":notes,"assets":[]}),
        )
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let llm = server(2, move |_, _, body| {
        let messages = &body["messages"];
        assert!(
            messages[0]["content"]
                .as_str()
                .unwrap()
                .contains("简体中文")
        );
        assert!(
            messages[1]["content"]
                .as_str()
                .unwrap()
                .contains("Run tool.exe v2")
        );
        let n = observed.fetch_add(1, Ordering::Relaxed);
        response(
            json!([{"id":0,"translation":format!("{}\n{}\n运行 {n}\n```sh\ntool.exe v2\n```","说明".repeat(520),"中文")}]),
        )
    });
    let cfg = config(llm);
    save(&d, cfg.clone(), String::new())?;
    let s = Session {
        chat: client::Chat::new(&d, cfg.clone(), String::new())?,
        db: &d.store,
        github: Some(github(gh)),
    };
    let cancel = AtomicBool::new(false);
    for force in [false, false, true] {
        let rows = s.process(&input, force, &cancel, |_| {}).await?;
        let Some(Answer::ReleaseTranslation { translation }) = &rows[0].answer else {
            panic!("{:?}", rows[0].error)
        };
        assert!(
            translation.contains("tool.exe v2")
                && translation.contains(if force { "运行 1" } else { "运行 0" })
        );
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(d.store.ai_count()?, 1);
    assert_eq!(cached(&d.store, &input)?.len(), 1);
    assert!(cached(&d.store, &[translation("changed")])?.is_empty());
    save(
        &d,
        Config {
            ai_model: "other".into(),
            ..cfg
        },
        String::new(),
    )?;
    assert!(cached(&d.store, &input)?.is_empty());
    Ok(())
}

#[tokio::test]
async fn cancel_during_translation_does_not_cache() -> Result<()> {
    let (_dir, d) = desktop();
    let gh = server(1, |_, _, _| {
        (
            200,
            json!({"tag_name":"v2","draft":false,"prerelease":false,"body":"notes","assets":[]}),
        )
    });
    let token = Arc::new(AtomicBool::new(false));
    let cancel = token.clone();
    let llm = server(1, move |_, _, _| {
        cancel.store(true, Ordering::Release);
        std::thread::sleep(Duration::from_millis(300));
        response(json!([{"translation":"迟到的译文"}]))
    });
    let s = Session {
        chat: client::Chat::new(&d, config(llm), String::new())?,
        db: &d.store,
        github: Some(github(gh)),
    };
    let rows = s
        .process(&[translation("notes")], false, &token, |_| {})
        .await?;
    assert!(token.load(Ordering::Acquire) && rows.is_empty());
    assert_eq!(d.store.ai_count()?, 0);
    Ok(())
}

#[tokio::test]
async fn discovered_release_uses_drawer_version_across_auth_scopes_and_restart() -> Result<()> {
    use crate::{InstallMode, storage::ManagedApp};
    let (dir, d) = desktop();
    let exe = dir.path().join("CC Switch.exe");
    std::fs::write(&exe, b"fixture")?;
    let repo = "farion1231/cc-switch";
    let mut app = ManagedApp::new("CC Switch".into(), exe, InstallMode::Portable, repo.into())?;
    app.verified = false;
    d.store.save(&app)?;
    d.secrets.set_github_token("fixture-token")?;
    let body = "CC Switch v4.0.64\n\nImproved stability.";
    let release = |tag: &str, notes: &str| {
        json!({
            "tag_name": tag, "draft":false, "prerelease":false, "assets":[], "body": notes
        })
    };
    let auth_key = d.github()?.key(repo, false);
    d.store.record_check(
        &auth_key,
        1,
        Some(("auth", &serde_json::to_vec(&release("v4.0.64", body))?)),
        None,
    )?;
    let row = d.detail(&app.id).await?.row;
    assert!(!row.binding.verified);
    assert_eq!(row.notes.as_deref(), Some(body));
    assert_eq!(row.report.latest.as_deref(), Some("v4.0.64"));
    let gh = github(server(1, move |request, headers, _| {
        assert!(!headers.to_ascii_lowercase().contains("authorization"));
        assert_eq!(
            request,
            "GET /repos/farion1231/cc-switch/releases/tags/v4.0.64 HTTP/1.1"
        );
        (200, release("4.0.64", body))
    }));
    d.store.record_check(
        &gh.key(repo, false),
        1,
        Some((
            "latest",
            &serde_json::to_vec(&release("v4.0.65", "other version"))?,
        )),
        None,
    )?;
    let summary = |tag: &str| Input::Release {
        repo: repo.into(),
        tag: tag.into(),
        pre: false,
        notes: row.notes.clone().unwrap(),
    };
    let translate = Input::ReleaseTranslation {
        repo: repo.into(),
        tag: "4.0.64".into(),
        pre: false,
        notes: body.into(),
    };
    let llm = server(2, move |_, _, payload| {
        let inputs: Value =
            serde_json::from_str(payload["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(inputs[0]["notes"], body);
        response(
            json!([{"id":0,"translation":"改进稳定性","advice":"升级","bullets":["稳定性"],"compat":"无"}]),
        )
    });
    let cfg = config(llm);
    save(&d, cfg.clone(), String::new())?;
    let session = Session {
        db: &d.store,
        chat: client::Chat::new(&d, cfg.clone(), String::new())?,
        github: Some(gh),
    };
    let cancel = AtomicBool::new(false);
    for input in [summary("v4.0.64"), translate] {
        let results = session.process(&[input], false, &cancel, |_| {}).await?;
        assert!(results[0].answer.is_some(), "{:?}", results[0].error);
    }
    let reopened = StateStore::open(&d.paths)?;
    assert_eq!(
        cached(&reopened, &[summary("4.0.64"), summary("v4.0.65")])?.len(),
        1
    );
    assert_eq!(cached(&reopened, &[summary("4.0.64")])?[0].index, 0);
    assert_eq!(reopened.ai_count()?, 2);
    for other in [
        Config {
            ai_model: "other".into(),
            ..cfg.clone()
        },
        config("http://localhost:5678/v1".into()),
    ] {
        save(&d, other, String::new())?;
        assert!(cached(&reopened, &[summary("v4.0.64")])?.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn public_notes_match_nonfirst_release_and_distinguish_empty_from_failed_checks() -> Result<()>
{
    let (_dir, d) = desktop();
    let gh = github(server(2, |req, _, _| {
        if req.contains("tags/v3 ") {
            return (503, json!({}));
        }
        (
            200,
            json!({"tag_name":"v4","draft":true,"prerelease":false,"body":"private"}),
        )
    }));
    let release = |tag: &str, body: &str| json!({"tag_name":tag,"body":body,"draft":false,"prerelease":false,"assets":[]});
    let list = json!([
        release("v9", "latest"),
        release("v2", "body"),
        release("v1", "  \n")
    ]);
    d.store.record_check(
        &gh.key("owner/tool", true),
        1,
        Some(("list", &serde_json::to_vec(&list)?)),
        None,
    )?;
    let input = |tag: &str| Input::Release {
        repo: "owner/tool".into(),
        tag: tag.into(),
        pre: false,
        notes: String::new(),
    };
    assert_eq!(
        input("2").metadata(&d.store, Some(&gh)).await?["notes"],
        "body"
    );
    let missing = "未找到这个版本的公开发布说明，请检查更新后重试";
    assert_eq!(
        input("1")
            .metadata(&d.store, Some(&gh))
            .await
            .unwrap_err()
            .to_string(),
        missing
    );
    for tag in ["v3", "v4"] {
        assert_ne!(
            input(tag)
                .metadata(&d.store, Some(&gh))
                .await
                .unwrap_err()
                .to_string(),
            missing
        );
    }
    Ok(())
}

#[test]
fn cleaner_cache_requires_matching_file_stamp_after_restart() -> Result<()> {
    let (_dir, d) = desktop();
    let cfg = config("http://localhost:11434/v1".into());
    save(&d, cfg.clone(), String::new())?;
    let input = file(1);
    let answer = Answer::Cleaner {
        software_guess: "安装包".into(),
        delete_impact: "需重新下载".into(),
        confidence_note: String::new(),
    };
    let key = input.key(&cfg.ai_model, Some(cfg.validate()?.as_str()));
    d.store
        .cache_ai(&key, input.kind(), &cfg.ai_model, &answer)?;
    let reopened = StateStore::open(&d.paths)?;
    let mut replaced = file(1);
    if let Input::Cleaner { signature, .. } = &mut replaced {
        *signature += 1;
    }
    let hits = cached(&reopened, &[replaced, file(1), file(2)])?;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].index, 1);
    reopened.clear_ai_cache()?;
    assert!(cached(&d.store, &[file(1)])?.is_empty());
    Ok(())
}
