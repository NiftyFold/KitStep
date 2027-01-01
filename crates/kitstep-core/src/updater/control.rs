//! The update lock serializes jobs. Only a registered transfer may be interrupted.
//! Commands carry a fresh token so a delayed click cannot affect the next job.
use super::*;
use serde::Deserialize;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DownloadAction {
    Pause,
    Resume,
    Reconnect,
    Cancel,
    Close,
}

#[derive(Clone, Serialize)]
pub struct DownloadInfo {
    pub transfer: String,
    pub name: String,
    pub downloaded_bytes: u64,
}

pub(super) struct Request {
    pub action: DownloadAction,
    pub reply: oneshot::Sender<Result<u64>>,
}

#[derive(Default)]
pub(crate) struct Downloads {
    active: Mutex<Option<(DownloadInfo, mpsc::Sender<Request>)>>,
    closing: AtomicBool,
}

impl StateStore {
    pub fn current_download(&self) -> Option<DownloadInfo> {
        self.1
            .downloads
            .active
            .lock()
            .unwrap()
            .as_ref()
            .map(|(info, _)| info.clone())
    }
    pub async fn control_download(&self, transfer: &str, action: DownloadAction) -> Result<u64> {
        let (reply, response) = oneshot::channel();
        {
            let active = self.1.downloads.active.lock().unwrap();
            let (_, tx) = active
                .as_ref()
                .filter(|(info, _)| info.transfer == transfer)
                .context("下载已结束")?;
            tx.try_send(Request { action, reply })
                .map_err(|_| anyhow::anyhow!("下载状态已变化，请稍后再试"))?;
        }
        response.await.context("下载已结束")?
    }
    pub(crate) fn closing(&self) -> bool {
        self.1.downloads.closing.load(Ordering::Acquire)
    }
}

pub(super) struct Registration<'a> {
    state: &'a Downloads,
    pub transfer: String,
    pub rx: mpsc::Receiver<Request>,
}

impl<'a> Registration<'a> {
    pub fn begin(store: &'a StateStore, name: String) -> Result<Self> {
        let state = &store.1.downloads;
        let transfer = Uuid::new_v4().to_string();
        let (tx, rx) = mpsc::channel(1);
        let mut active = state.active.lock().unwrap();
        ensure!(active.is_none() && !store.closing(), "更新任务正在运行");
        *active = Some((
            DownloadInfo {
                transfer: transfer.clone(),
                name,
                downloaded_bytes: 0,
            },
            tx,
        ));
        Ok(Self {
            state,
            transfer,
            rx,
        })
    }
}
impl Downloads {
    pub(super) fn progress(&self, bytes: u64) {
        if let Some((info, _)) = self.active.lock().unwrap().as_mut() {
            info.downloaded_bytes = bytes;
        }
    }
}
impl Registration<'_> {
    pub fn stop_queue(&self) {
        self.state.closing.store(true, Ordering::Release);
    }

    // Atomically retire the token or service a command that raced the last byte.
    pub fn finish(&mut self) -> Option<Request> {
        let mut active = self.state.active.lock().unwrap();
        if let Ok(request) = self.rx.try_recv() {
            return Some(request);
        }
        *active = None;
        None
    }
}
impl Drop for Registration<'_> {
    fn drop(&mut self) {
        let mut active = self.state.active.lock().unwrap();
        if active
            .as_ref()
            .is_some_and(|(info, _)| info.transfer == self.transfer)
        {
            *active = None;
        }
    }
}
