use super::super::{control::Registration, *};
use crate::storage::ProxyMode;
use futures::future::try_join_all;
use reqwest::{Client, Response, Url, header};
use serde::Deserialize;
use std::{
    io::{BufWriter, Write},
    sync::Mutex,
    time::Instant,
};

#[cfg(test)]
mod tests;

const MIB: u64 = 1024 * 1024;
const MAX: u64 = 2048 * MIB;
const META: &str = "download.json";

fn part(root: &Path, i: usize) -> PathBuf {
    root.join(format!("download-{i}.part"))
}

#[derive(Default, Serialize, Deserialize, PartialEq)]
struct Plan {
    total: Option<u64>,
    etag: Option<String>,
    sizes: Vec<u64>,
}

impl Plan {
    fn from(response: &Response) -> Result<Self> {
        let total = response.content_length();
        ensure!(
            total.is_none_or(|n| n <= MAX && n > 0),
            "安装包为空或超过 2 GiB"
        );
        let ranges = response
            .headers()
            .get(header::ACCEPT_RANGES)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"bytes"));
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .filter(|s| {
                ranges
                    && total.is_some()
                    && s.len() >= 2
                    && s.starts_with('"')
                    && s.ends_with('"')
                    && s.as_bytes()[1..s.len() - 1]
                        .iter()
                        .all(|&c| c >= 0x21 && c != b'"' && c != 0x7f)
            })
            .map(str::to_owned);
        let count = match total.filter(|_| etag.is_some()) {
            Some(n) if n >= 32 * MIB => 4,
            Some(n) if n >= 8 * MIB => 2,
            _ => 1,
        };
        Ok(Self {
            total,
            etag,
            sizes: vec![0; count],
        })
    }
    fn bytes(&self) -> u64 {
        self.sizes.iter().sum()
    }
    fn checkpoint(&mut self, root: &Path) -> Result<()> {
        for (i, size) in self.sizes.iter_mut().enumerate() {
            let path = part(root, i);
            *size = if files::regular(&path)? {
                fs::metadata(path)?.len()
            } else {
                0
            };
        }
        let path = root.join(META);
        if files::regular(&path)? {
            fs::remove_file(&path)?;
        }
        let mut file = File::create_new(path)?;
        serde_json::to_writer(&mut file, self)?;
        file.sync_all()?;
        Ok(())
    }
    fn valid(&self, root: &Path, remote: &Self) -> bool {
        let meta = root.join(META);
        if self.etag.is_none()
            || self.etag != remote.etag
            || self.total != remote.total
            || !files::regular(&meta).unwrap_or(false)
            || !fs::metadata(&meta).is_ok_and(|m| m.len() < 65536)
            || fs::read(meta)
                .ok()
                .and_then(|data| serde_json::from_slice::<Self>(&data).ok())
                .as_ref()
                != Some(self)
        {
            return false;
        }
        let n = self.sizes.len() as u64;
        if !(1..=4).contains(&n) {
            return false;
        }
        let Some(total) = self.total else {
            return false;
        };
        self.sizes.iter().enumerate().all(|(i, &size)| {
            let file = part(root, i);
            let k = i as u64;
            size <= total * (k + 1) / n - total * k / n
                && match files::regular(&file) {
                    Ok(true) => fs::metadata(file).is_ok_and(|m| m.len() == size),
                    Ok(false) => size == 0,
                    _ => false,
                }
        })
    }
}

fn clear(root: &Path) -> Result<u64> {
    ensure!(cache::directory(root, false)?, "下载目录已变化");
    let mut bytes = 0;
    for i in 0..4 {
        let file = part(root, i);
        if files::regular(&file)? {
            let len = fs::metadata(&file)?.len();
            fs::remove_file(file)?;
            bytes += len;
        }
    }
    let meta = root.join(META);
    if files::regular(&meta)? {
        fs::remove_file(meta)?;
    }
    Ok(bytes)
}

fn snapshot(url: &Url) -> Option<String> {
    #[cfg(windows)]
    {
        crate::source::proxy::snapshot(url).ok().flatten()
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        None
    }
}

#[derive(Default)]
struct SlowRoute {
    last: u64,
    slow: Duration,
}
impl SlowRoute {
    fn sample(
        &mut self,
        bytes: u64,
        elapsed: Duration,
        original: &Option<String>,
        current: impl FnOnce() -> Option<String>,
    ) -> Option<ProxyChange> {
        let delta = bytes.saturating_sub(self.last);
        self.last = bytes;
        if delta as f64 >= 128.0 * 1024.0 * elapsed.as_secs_f64() {
            self.slow = Duration::ZERO;
            return None;
        }
        self.slow += elapsed;
        if self.slow < Duration::from_secs(4) {
            return None;
        }
        let new = current()?;
        match original {
            None => Some(ProxyChange::Enabled),
            Some(old) if old != &new => Some(ProxyChange::Changed),
            _ => None,
        }
    }
}

struct Meter<'a> {
    store: &'a StateStore,
    emit: &'a Progress<'a>,
    transfer: String,
    bytes: u64,
    total: Option<u64>,
    last: Option<Instant>,
    hint: Option<ProxyChange>,
}
impl Meter<'_> {
    fn publish(&self) {
        self.store.1.downloads.progress(self.bytes);
        (self.emit)(Event::Downloading {
            transfer: self.transfer.clone(),
            downloaded_bytes: self.bytes,
            total_bytes: self.total,
            proxy_change: self.hint,
        });
    }
    fn reset(&mut self, plan: &Plan) {
        self.total = plan.total;
        self.bytes = plan.bytes();
        self.last = None;
        self.hint = None;
        self.publish();
    }
    fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        if self
            .last
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(150))
        {
            self.last = Some(Instant::now());
            self.publish();
        }
    }
}

async fn receive(
    mut response: Response,
    path: &Path,
    offset: u64,
    expected: Option<u64>,
    meter: &Mutex<Meter<'_>>,
) -> Result<()> {
    let file = if offset == 0 {
        if files::regular(path)? {
            fs::remove_file(path)?;
        }
        File::create_new(path)?
    } else {
        ensure!(files::regular(path)?, "临时文件已变化");
        let file = File::options().append(true).open(path)?;
        ensure!(file.metadata()?.len() == offset, "临时文件已变化");
        file
    };
    let mut file = BufWriter::with_capacity(256 * 1024, file);
    let mut written = 0;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        written += chunk.len() as u64;
        ensure!(
            written <= expected.unwrap_or(MAX),
            "下载的安装包大小发生变化或超过 2 GiB"
        );
        file.write_all(&chunk)?;
        meter.lock().unwrap().add(chunk.len() as u64);
        // Bound command latency even on a socket that is always ready.
        tokio::task::yield_now().await;
    }
    ensure!(
        written > 0 && expected.is_none_or(|n| written == n),
        "下载的安装包不完整"
    );
    file.flush()?;
    file.get_ref().sync_all()?;
    Ok(())
}

struct Attempt<'a, 'm> {
    client: &'a Client,
    url: &'a Url,
    root: &'a Path,
    meter: &'a Mutex<Meter<'m>>,
}
impl Attempt<'_, '_> {
    async fn ranges(&self, url: &Url, plan: &Plan, tag: &str, total: u64) -> Result<()> {
        let n = plan.sizes.len() as u64;
        try_join_all(
            plan.sizes
                .iter()
                .enumerate()
                .map(|(i, &offset)| async move {
                    let k = i as u64;
                    let start = total * k / n + offset;
                    let end = total * (k + 1) / n - 1;
                    if start > end {
                        return Ok::<_, anyhow::Error>(());
                    }
                    let response = self
                        .client
                        .get(url.clone())
                        .header(header::RANGE, format!("bytes={start}-{end}"))
                        .header(header::IF_RANGE, tag)
                        .send()
                        .await
                        .map_err(reqwest::Error::without_url)?;
                    let headers = response.headers();
                    ensure!(
                        response.status() == reqwest::StatusCode::PARTIAL_CONTENT
                            && headers.get(header::CONTENT_RANGE).is_some_and(
                                |v| v == format!("bytes {start}-{end}/{total}").as_str()
                            )
                            && headers.get(header::ETAG).is_some_and(|v| v == tag)
                            && !headers.contains_key(header::RETRY_AFTER)
                            && response
                                .content_length()
                                .is_none_or(|n| n == end - start + 1),
                        "分段响应不匹配"
                    );
                    receive(
                        response,
                        &part(self.root, i),
                        offset,
                        Some(end - start + 1),
                        self.meter,
                    )
                    .await
                }),
        )
        .await?;
        Ok(())
    }
    async fn run(&self, engine: &Engine<'_>, plan: &mut Plan) -> Result<()> {
        let mut response = engine.get(self.client, self.url.clone()).await?;
        let remote = Plan::from(&response)?;
        if !plan.valid(self.root, &remote) {
            clear(self.root)?;
            *plan = remote;
        }
        self.meter.lock().unwrap().reset(plan);
        if let (Some(tag), Some(total)) = (&plan.etag, plan.total)
            && (plan.sizes.len() > 1 || plan.bytes() > 0)
        {
            // Reuse the already validated CDN destination for this attempt only.
            let destination = response.url().clone();
            drop(response);
            if self.ranges(&destination, plan, tag, total).await.is_ok() {
                return Ok(());
            }
            // Dropping try_join_all closes every sibling before resetting files.
            clear(self.root)?;
            *plan = Plan::default();
            response = engine.get(self.client, self.url.clone()).await?;
            *plan = Plan::from(&response)?;
            plan.sizes = vec![0];
            self.meter.lock().unwrap().reset(plan);
        }
        receive(response, &part(self.root, 0), 0, plan.total, self.meter).await
    }
}

impl Engine<'_> {
    fn connection(&self, url: &Url, mode: &ProxyMode) -> Result<(Client, Option<String>)> {
        if url.scheme() == "http" {
            // Only loopback fixtures accept HTTP. Keep their proxy local too.
            #[cfg(test)]
            if let ProxyMode::Custom(proxy) = mode
                && Url::parse(proxy)?.host_str() == Some("127.0.0.1")
            {
                let client = with_proxy(Client::builder(), mode)
                    .map_err(anyhow::Error::msg)?
                    .redirect(reqwest::redirect::Policy::none())
                    .read_timeout(Duration::from_secs(10))
                    .build()?;
                return Ok((client, None));
            }
            return Ok((self.client.clone(), None));
        }
        let builder = Client::builder();
        #[cfg(windows)]
        if *mode == ProxyMode::System {
            let (builder, route) =
                crate::source::proxy::download(builder, url).map_err(anyhow::Error::msg)?;
            return Ok((Self::download_client(builder)?, route));
        }
        let builder = with_proxy(builder, mode).map_err(anyhow::Error::msg)?;
        Ok((Self::download_client(builder)?, None))
    }

    pub(super) async fn transfer(
        &self,
        app: &ManagedApp,
        url: Url,
        root: &Path,
        path: &Path,
        emit: &Progress<'_>,
    ) -> Result<(u64, Client)> {
        let mut job = Registration::begin(self.store, app.name.clone())?;
        let mut plan = Plan::default();
        let mut paused = false;
        let meter = Mutex::new(Meter {
            store: self.store,
            emit,
            transfer: job.transfer.clone(),
            bytes: 0,
            total: None,
            last: None,
            hint: None,
        });
        let client = loop {
            let request = if paused {
                job.rx.recv().await.context("下载已结束")?
            } else {
                let mode = self.store.settings()?.proxy;
                let system = mode == ProxyMode::System;
                let (client, original) = self.connection(&url, &mode)?;
                meter.lock().unwrap().reset(&plan);
                let mut slow = SlowRoute {
                    last: plan.bytes(),
                    ..Default::default()
                };
                let mut last = Instant::now();
                let mut ticks = tokio::time::interval(Duration::from_secs(1));
                ticks.tick().await;
                let attempt = Attempt {
                    client: &client,
                    url: &url,
                    root,
                    meter: &meter,
                };
                let interrupt = {
                    let transfer = attempt.run(self, &mut plan);
                    tokio::pin!(transfer);
                    loop {
                        tokio::select! {
                            biased;
                            Some(request) = job.rx.recv() => break Some(request),
                            _ = ticks.tick(), if system => {
                                let mut meter = meter.lock().unwrap();
                                let hint = slow.sample(meter.bytes, last.elapsed(), &original, || snapshot(&url));
                                last = Instant::now();
                                if meter.hint != hint {
                                    meter.hint = hint;
                                    meter.publish();
                                }
                            }
                            result = &mut transfer => {
                                result?;
                                break job.finish();
                            }
                        }
                    }
                };
                // All network futures and buffered writers are dropped here.
                let Some(request) = interrupt else {
                    meter.lock().unwrap().publish();
                    break client;
                };
                request
            };
            let control = request.action;
            if matches!(control, DownloadAction::Cancel | DownloadAction::Close) {
                let bytes = match clear(root) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        let _ = request.reply.send(Err(anyhow::anyhow!("{error:#}")));
                        return Err(error);
                    }
                };
                if control == DownloadAction::Close {
                    job.stop_queue();
                }
                let _ = request.reply.send(Ok(bytes));
                return Err(UpdateError::Cancelled(bytes).into());
            }
            if !paused {
                plan.checkpoint(root)?;
            }
            paused = control == DownloadAction::Pause;
            let bytes = plan.bytes();
            if paused {
                self.store.1.downloads.progress(bytes);
                emit(Event::Paused {
                    transfer: job.transfer.clone(),
                    downloaded_bytes: bytes,
                    total_bytes: plan.total,
                });
            }
            let _ = request.reply.send(Ok(bytes));
        };
        emit(Event::VerifyingChecksum);
        let bytes = meter.into_inner().unwrap().bytes;
        ensure!(
            bytes > 0 && bytes <= MAX && plan.total.is_none_or(|n| n == bytes),
            "下载的安装包不完整"
        );
        if plan.sizes.len() == 1 {
            fs::rename(part(root, 0), path)?;
        } else {
            // Leave only an orphan .part if the process exits during the merge.
            let merging = root.join("merged.part");
            let mut file = BufWriter::with_capacity(256 * 1024, File::create_new(&merging)?);
            for i in 0..plan.sizes.len() {
                std::io::copy(&mut File::open(part(root, i))?, &mut file)?;
            }
            file.flush()?;
            file.get_ref().sync_all()?;
            drop(file);
            fs::rename(merging, path)?;
        }
        clear(root)?;
        Ok((bytes, client))
    }
}
