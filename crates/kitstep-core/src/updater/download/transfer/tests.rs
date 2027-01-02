use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

#[derive(Clone, Copy, PartialEq)]
enum Behavior {
    Normal,
    Weak,
    NoRanges,
    Ignore,
    Changed,
    Invalid,
    Denied,
    Limited,
    Stall,
    BadGateway,
    StallOnce,
    DropRange,
}

struct Server {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn serve(
    mut socket: TcpStream,
    data: &[u8],
    kind: Behavior,
    requests: &Mutex<Vec<String>>,
    arrived: &AtomicUsize,
) -> std::io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    let lines = BufReader::new(&socket).lines();
    let mut request = String::new();
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        request.push_str(&line.to_ascii_lowercase());
        request.push('\n');
    }
    let range = request
        .lines()
        .find_map(|l| l.strip_prefix("range: bytes="));
    let n = data.len();
    requests.lock().unwrap().push(request.clone());
    let mut headers = String::new();
    if kind != Behavior::NoRanges {
        headers.push_str("Accept-Ranges: bytes\r\n");
    }
    let tag = match kind {
        Behavior::Weak => "W/\"a\"",
        Behavior::Changed if range.is_some() => "\"b\"",
        _ => "\"a\"",
    };
    let mut code = if kind == Behavior::BadGateway {
        "502 Bad Gateway"
    } else {
        "200 OK"
    };
    let mut body = data;
    if let Some(range) = range {
        if kind == Behavior::DropRange {
            return Ok(());
        }
        let (a, b) = range.split_once('-').unwrap();
        let (a, b) = (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap());
        if n >= 32 * MIB as usize && kind == Behavior::Normal {
            arrived.fetch_add(1, Ordering::SeqCst);
            let start = Instant::now();
            while arrived.load(Ordering::SeqCst) < 4 && start.elapsed() < Duration::from_secs(3) {
                thread::sleep(Duration::from_millis(1));
            }
            if arrived.load(Ordering::SeqCst) < 4 {
                return Ok(());
            }
        }
        match kind {
            Behavior::Ignore => (),
            Behavior::Denied => code = "416 Range Not Satisfiable",
            Behavior::Limited => code = "429 Too Many Requests",
            _ => {
                code = "206 Partial Content";
                body = &data[a..=b];
                let total = n + usize::from(kind == Behavior::Invalid);
                headers.push_str(&format!("Content-Range: bytes {a}-{b}/{total}\r\n"));
            }
        }
    }
    write!(
        socket,
        "HTTP/1.1 {code}\r\nConnection: close\r\nETag: {tag}\r\n{headers}Content-Length: {}\r\n\r\n",
        body.len()
    )?;
    if (kind == Behavior::Stall && (range.is_some() || n < 8 * MIB as usize))
        || (kind == Behavior::StallOnce && arrived.fetch_add(1, Ordering::SeqCst) == 0)
    {
        socket.write_all(&body[..4096])?;
        let _ = socket.read(&mut [0]);
    } else {
        socket.write_all(body)?;
    }
    Ok(())
}

impl Server {
    fn new(data: Arc<Vec<u8>>, kind: Behavior) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let logs = requests.clone();
        let done = stop.clone();
        let worker = thread::spawn(move || {
            let arrived = Arc::new(AtomicUsize::new(0));
            let mut threads = Vec::new();
            for socket in listener.incoming().flatten() {
                if done.load(Ordering::Acquire) {
                    break;
                }
                let (logs, data, arrived) = (logs.clone(), data.clone(), arrived.clone());
                threads.push(thread::spawn(move || {
                    // Probes and interrupted requests close before reading the whole body.
                    let _ = serve(socket, &data, kind, &logs, &arrived);
                }));
            }
            for worker in threads {
                worker.join().unwrap();
            }
        });
        Ok(Self {
            addr,
            requests,
            stop,
            worker: Some(worker),
        })
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    paths: AppPaths,
    store: StateStore,
    app: ManagedApp,
    plan: UpdatePlan,
    data: Arc<Vec<u8>>,
}
impl Fixture {
    fn new(size: usize) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let paths = AppPaths::new(dir.path().join("home"));
        let store = StateStore::open(&paths)?;
        let app = ManagedApp::new(
            "Demo".into(),
            dir.path().join("demo.exe"),
            InstallMode::UserInstaller,
            "org/demo".into(),
        )?;
        let data = Arc::new((0..size).map(|i| (i % 251) as u8).collect::<Vec<_>>());
        let plan = UpdatePlan {
            app_id: app.id.clone(),
            mode: app.mode,
            target: app.executable.clone(),
            asset: "demo.exe".into(),
            from_version: None,
            to_version: "v2".into(),
            elevated: false,
            checksum_digest: None,
            checksum_asset: None,
            checksum_candidates: vec![],
            digest: Some(format!("{:x}", Sha256::digest(data.as_slice()))),
        };
        Ok(Self {
            dir,
            paths,
            store,
            app,
            plan,
            data,
        })
    }
    fn server(&self, kind: Behavior) -> Result<Server> {
        Server::new(self.data.clone(), kind)
    }
    fn engine(&self, server: &Server) -> Result<Engine<'_>> {
        Engine::new(&self.paths, &self.store, &NativeLauncher)?.loopback(server.addr)
    }
    async fn started(&self) -> Result<String> {
        Ok(tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Some(info) = self.store.current_download()
                    && info.downloaded_bytes > 0
                {
                    break info.transfer;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await?)
    }
}

#[tokio::test]
async fn four_concurrent_ranges_merge_and_verify_before_install() -> Result<()> {
    let f = Fixture::new(32 * MIB as usize + 19)?;
    let server = f.server(Behavior::Normal)?;
    let engine = f.engine(&server)?;
    let events = Mutex::new(Vec::new());
    let (path, status) = engine
        .download(&f.app, &f.plan, f.dir.path(), &|e| {
            events.lock().unwrap().push(e)
        })
        .await?;
    assert_eq!(fs::read(path)?, *f.data);
    assert!(!f.dir.path().join("merged.part").exists());
    assert_eq!(status, ChecksumStatus::Verified(f.plan.digest.unwrap()));
    let logs = server.requests.lock().unwrap();
    assert_eq!(logs.len(), 5);
    for req in logs.iter() {
        assert!(!req.contains("authorization:") && !req.contains("referer:"));
        if req.contains("range: bytes=") {
            assert!(req.contains("if-range: \"a\""));
        }
    }
    let events = events.into_inner().unwrap();
    assert!(matches!(events.last(), Some(Event::VerifyingChecksum)));
    assert!(events.len() < 100);
    Ok(())
}

#[tokio::test]
async fn weak_or_missing_validators_skip_ranges_and_bad_probes_retry_full() -> Result<()> {
    let f = Fixture::new(8 * MIB as usize)?;
    for kind in [
        Behavior::Weak,
        Behavior::NoRanges,
        Behavior::Ignore,
        Behavior::Changed,
        Behavior::Invalid,
        Behavior::Denied,
        Behavior::Limited,
    ] {
        let server = f.server(kind)?;
        let root = tempfile::tempdir_in(f.dir.path())?;
        let (path, _) = f
            .engine(&server)?
            .download(&f.app, &f.plan, root.path(), &|_| {})
            .await?;
        assert_eq!(fs::metadata(path)?.len(), 8 * MIB);
        let requests = server.requests.lock().unwrap();
        if matches!(kind, Behavior::Weak | Behavior::NoRanges) {
            assert_eq!(requests.len(), 1);
        } else {
            assert!(requests.iter().any(|r| r.contains("range: bytes=")));
            assert_eq!(
                requests
                    .iter()
                    .filter(|r| !r.contains("range: bytes="))
                    .count(),
                2
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn paused_single_and_parallel_downloads_resume_through_new_proxy() -> Result<()> {
    for n in [65536, 8 * MIB as usize] {
        let f = Fixture::new(n)?;
        let source = f.server(Behavior::Stall)?;
        let proxy = f.server(Behavior::Normal)?;
        let engine = f.engine(&source)?;
        let root = f.dir.path();
        let task = engine.download(&f.app, &f.plan, root, &|_| {});
        let control = async {
            let token = f.started().await?;
            let saved = f
                .store
                .control_download(&token, DownloadAction::Pause)
                .await?;
            assert!(saved >= 4096);
            let plan: Plan = serde_json::from_slice(&fs::read(root.join(META))?)?;
            assert_eq!(saved, plan.bytes());
            let mut settings = f.store.settings()?;
            settings.proxy = ProxyMode::Custom(format!("http://{}", proxy.addr));
            f.store.set_settings(&settings)?;
            assert_eq!(
                saved,
                f.store
                    .control_download(&token, DownloadAction::Resume)
                    .await?
            );
            Ok::<_, anyhow::Error>(())
        };
        let ((path, _), ()) = tokio::try_join!(task, control)?;
        assert_eq!(fs::read(path)?, *f.data);
        let logs = proxy.requests.lock().unwrap();
        assert!(logs.iter().all(|r| r.starts_with("get http://")));
        assert!(
            logs.iter()
                .any(|r| r.contains("range: bytes=4096-") || r.contains("range: bytes=4198400-"))
        );
        assert!(!root.join(META).exists());
    }
    Ok(())
}

#[tokio::test]
async fn cancel_interrupts_stalled_body_and_deletes_only_current_files() -> Result<()> {
    for action in [DownloadAction::Cancel, DownloadAction::Close] {
        let f = Fixture::new(65536)?;
        let source = f.server(Behavior::Stall)?;
        let engine = f.engine(&source)?;
        let root = f.dir.path();
        fs::write(root.join("saved.exe"), b"other")?;
        let task = engine.download(&f.app, &f.plan, root, &|_| {});
        let control = async {
            let token = f.started().await?;
            if action == DownloadAction::Close {
                assert_eq!(
                    f.store
                        .control_download(&token, DownloadAction::Pause)
                        .await?,
                    4096
                );
            }
            assert!(f.store.control_download("stale", action).await.is_err());
            let freed = tokio::time::timeout(
                Duration::from_secs(1),
                f.store.control_download(&token, action),
            )
            .await??;
            assert_eq!(freed, 4096);
            assert!(!part(root, 0).exists() && !root.join(META).exists());
            assert_eq!(fs::read(root.join("saved.exe"))?, b"other");
            Ok::<_, anyhow::Error>(())
        };
        let (task, control) = tokio::join!(task, control);
        control?;
        assert!(matches!(
            task.unwrap_err().downcast_ref::<UpdateError>(),
            Some(UpdateError::Cancelled(4096))
        ));
        assert_eq!(f.store.closing(), action == DownloadAction::Close);
        assert!(f.store.current_download().is_none());
    }
    Ok(())
}

#[test]
fn direct_hint_requires_eight_slow_seconds_and_fast_downloads_never_probe() {
    let mut rate = SlowRoute::default();
    let tick = Duration::from_secs(2);
    for _ in 0..3 {
        assert_eq!(
            rate.sample(0, tick, &None, || Ok(None)),
            Decision::Hint(None)
        );
    }
    assert_eq!(
        rate.sample(0, tick, &None, || Ok(None)),
        Decision::Hint(Some(ProxyChange::SlowDirect))
    );
    assert_eq!(
        rate.sample(200_000, tick, &None, || Ok(None)),
        Decision::Hint(None)
    );
    assert_eq!(
        rate.sample(1_224_000, tick, &None, || panic!()),
        Decision::Hint(None)
    );
    let a = Some("http://a.invalid".to_owned());
    let b = Some("http://b.invalid".to_owned());
    assert_eq!(
        rate.sample(1_224_000, tick, &None, || Ok(a.clone())),
        Decision::Switch(a.clone())
    );
    rate.reset(0);
    assert_eq!(
        rate.sample(0, tick, &None, || Ok(a.clone())),
        Decision::Hint(Some(ProxyChange::Enabled))
    );
    assert_eq!(
        rate.sample(0, tick, &a, || Ok(b.clone())),
        Decision::Switch(b.clone())
    );
    assert_eq!(
        rate.sample(0, tick, &a, || Ok(b.clone())),
        Decision::Hint(Some(ProxyChange::Changed))
    );
}

struct TestRoutes<'a> {
    engine: &'a Engine<'a>,
    proxy: String,
    attempts: AtomicUsize,
    manual: Option<String>,
}
impl Routes for TestRoutes<'_> {
    fn snapshot(&self, _: &Url) -> Result<Route> {
        Ok(Some(self.proxy.clone()))
    }
    fn connection(&self, url: &Url, mode: &ProxyMode) -> Result<Connection> {
        assert_eq!(mode, &ProxyMode::System);
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst);
        if attempt == 0 {
            return self.engine.connection(url, &ProxyMode::Direct);
        }
        let route = if attempt > 1 {
            self.manual.as_ref().unwrap()
        } else {
            &self.proxy
        };
        let (client, _) = self
            .engine
            .connection(url, &ProxyMode::Custom(route.clone()))?;
        Ok((client, Some(route.clone())))
    }
}

#[tokio::test]
async fn automatic_switch_continues_stalled_parts_once() -> Result<()> {
    let f = Fixture::new(8 * MIB as usize)?;
    let source = f.server(Behavior::Stall)?;
    let proxy = f.server(Behavior::Normal)?;
    let engine = f.engine(&source)?;
    let routes = TestRoutes {
        engine: &engine,
        proxy: format!("http://{}", proxy.addr),
        manual: None,
        attempts: AtomicUsize::new(0),
    };
    let path = f.dir.path().join("result");
    let events = Mutex::new(vec![]);
    engine
        .transfer_via(
            &f.app,
            engine.asset_url(&f.app, &f.plan, &f.plan.asset)?,
            f.dir.path(),
            &path,
            &|e| events.lock().unwrap().push(e),
            &routes,
        )
        .await?;
    assert_eq!(fs::read(path)?, *f.data);
    assert_eq!(routes.attempts.load(Ordering::SeqCst), 2);
    let requests = proxy.requests.lock().unwrap();
    for offset in [4096, 4 * MIB + 4096] {
        assert!(requests.iter().any(
            |r| r.contains(&format!("range: bytes={offset}-")) && r.contains("if-range: \"a\"")
        ));
    }
    assert!(!events.lock().unwrap().iter().any(|e| matches!(
        e,
        Event::Downloading {
            proxy_change: Some(_),
            ..
        } | Event::Paused { .. }
    )));
    Ok(())
}

#[tokio::test]
async fn disconnected_proxy_range_resumes_on_previous_client() -> Result<()> {
    let f = Fixture::new(65536)?;
    let source = f.server(Behavior::StallOnce)?;
    let proxy = f.server(Behavior::DropRange)?;
    let engine = f.engine(&source)?;
    let routes = TestRoutes {
        engine: &engine,
        proxy: format!("http://{}", proxy.addr),
        attempts: AtomicUsize::new(0),
        manual: None,
    };
    let path = f.dir.path().join("result");
    engine
        .transfer_via(
            &f.app,
            engine.asset_url(&f.app, &f.plan, &f.plan.asset)?,
            f.dir.path(),
            &path,
            &|_| {},
            &routes,
        )
        .await?;
    assert_eq!(fs::read(path)?, *f.data);
    for server in [&source, &proxy] {
        assert!(
            server
                .requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.contains("range: bytes=4096-"))
        );
    }
    assert_eq!(routes.attempts.load(Ordering::SeqCst), 2);
    Ok(())
}

#[tokio::test]
async fn failed_proxy_keeps_original_stream_and_manual_reconnect() -> Result<()> {
    let f = Fixture::new(65536)?;
    let source = f.server(Behavior::Stall)?;
    let proxy = f.server(Behavior::Normal)?;
    let engine = f.engine(&source)?;
    let unavailable = f.server(Behavior::BadGateway)?;
    let routes = TestRoutes {
        engine: &engine,
        proxy: format!("http://{}", unavailable.addr),
        manual: Some(format!("http://{}", proxy.addr)),
        attempts: AtomicUsize::new(0),
    };
    let path = f.dir.path().join("result");
    let hint = tokio::sync::Notify::new();
    let emit = |e| {
        if let Event::Downloading {
            proxy_change: Some(ProxyChange::Enabled),
            downloaded_bytes,
            ..
        } = e
        {
            assert_eq!(downloaded_bytes, 4096);
            hint.notify_one();
        }
    };
    let task = engine.transfer_via(
        &f.app,
        engine.asset_url(&f.app, &f.plan, &f.plan.asset)?,
        f.dir.path(),
        &path,
        &emit,
        &routes,
    );
    let reconnect = async {
        let token = f.started().await?;
        tokio::time::timeout(Duration::from_secs(8), hint.notified()).await?;
        assert_eq!(routes.attempts.load(Ordering::SeqCst), 2);
        assert_eq!(source.requests.lock().unwrap().len(), 1);
        assert_eq!(unavailable.requests.lock().unwrap().len(), 1);
        let saved = f
            .store
            .control_download(&token, DownloadAction::Reconnect)
            .await?;
        assert_eq!(saved, 4096);
        Ok::<_, anyhow::Error>(())
    };
    let (_, ()) = tokio::try_join!(task, reconnect)?;
    assert_eq!(fs::read(path)?, *f.data);
    assert!(
        proxy
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.contains("range: bytes=4096-"))
    );
    Ok(())
}

#[tokio::test]
async fn reconnect_reuses_only_unchanged_parts_and_fresh_validators() -> Result<()> {
    for scenario in ["reconnect", "bad-file", "bad-metadata", "changed-tag"] {
        let f = Fixture::new(65536)?;
        let source = f.server(Behavior::Stall)?;
        let proxy = f.server(if scenario == "changed-tag" {
            Behavior::Weak
        } else {
            Behavior::Normal
        })?;
        let engine = f.engine(&source)?;
        let root = f.dir.path();
        let task = engine.download(&f.app, &f.plan, root, &|_| {});
        let control = async {
            let token = f.started().await?;
            let mut settings = f.store.settings()?;
            settings.proxy = ProxyMode::Custom(format!("http://{}", proxy.addr));
            f.store.set_settings(&settings)?;
            if scenario == "reconnect" {
                f.store
                    .control_download(&token, DownloadAction::Reconnect)
                    .await?;
            } else {
                f.store
                    .control_download(&token, DownloadAction::Pause)
                    .await?;
                if scenario == "bad-file" {
                    fs::write(part(root, 0), b"short")?;
                }
                if scenario == "bad-metadata" {
                    fs::write(root.join(META), b"invalid")?;
                }
                f.store
                    .control_download(&token, DownloadAction::Resume)
                    .await?;
            }
            Ok::<_, anyhow::Error>(())
        };
        let ((path, _), ()) = tokio::try_join!(task, control)?;
        assert_eq!(fs::read(path)?, *f.data);
        let logs = proxy.requests.lock().unwrap();
        assert_eq!(
            logs.iter().any(|r| r.contains("range: bytes=4096-")),
            scenario == "reconnect"
        );
    }
    Ok(())
}

#[tokio::test]
async fn individual_cancel_releases_update_lock_and_does_not_log_failure() -> Result<()> {
    let mut f = Fixture::new(65536)?;
    f.app.verified = true;
    fs::write(&f.app.executable, b"installed")?;
    f.app.asset_pattern = Some("demo.exe".into());
    let release = serde_json::from_value(serde_json::json!({
        "tag_name":"v2.0.0","assets":[{"name":"demo.exe","digest":format!("sha256:{}",f.plan.digest.as_ref().unwrap())}]
    }))?;
    let source = f.server(Behavior::Stall)?;
    let engine = f.engine(&source)?;
    let events = Mutex::new(Vec::new());
    let emit = |e| events.lock().unwrap().push(e);
    let control = async {
        let token = f.started().await?;
        f.store
            .control_download(&token, DownloadAction::Cancel)
            .await
    };
    let (result, bytes) = tokio::join!(engine.update(&f.app, &release, &emit), control);
    assert_eq!(bytes?, 4096);
    assert!(matches!(
        result.unwrap_err().downcast_ref::<UpdateError>(),
        Some(UpdateError::Cancelled(4096))
    ));
    assert_eq!(
        events.into_inner().unwrap().last(),
        Some(&Event::Cancelled {
            cleaned_bytes: 4096
        })
    );
    assert!(f.store.history()?.is_empty());
    assert!(lock(&f.paths).is_ok());
    assert!(!f.store.closing());
    assert_eq!(cache::status(&f.paths, &f.store)?.file_count, 0);
    let next = f.server(Behavior::Normal)?;
    let (_, status) = f
        .engine(&next)?
        .download(&f.app, &f.plan, f.dir.path(), &|_| {})
        .await?;
    assert_eq!(status, ChecksumStatus::Verified(f.plan.digest.unwrap()));
    Ok(())
}
