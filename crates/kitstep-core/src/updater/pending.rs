//! Only the running process owns these plans. IPC accepts an app id and a
//! one-shot choice, never a path, release or digest supplied by the UI.
use super::*;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::Mutex};

pub(super) struct Pending {
    pub plan: UpdatePlan,
    pub repository: String,
    pub job: PathBuf,
    pub hash: Option<String>,
}

impl Pending {
    pub(super) fn event(&self) -> Event {
        Event::AwaitingExit {
            retained: self.hash.is_some(),
            new_version: self.plan.to_version.clone(),
        }
    }

    pub(super) fn revalidate(&self, expected: &str) -> Result<(PathBuf, File)> {
        let file = self
            .job
            .join(if self.plan.asset.to_ascii_lowercase().ends_with(".msi") {
                "package.msi"
            } else {
                "package.exe"
            });
        let meta = fs::symlink_metadata(&file).context("待安装文件已丢失，请重新下载")?;
        ensure!(
            meta.is_file()
                && !cache::linked(&meta)
                && file.canonicalize()?.parent() == Some(self.job.canonicalize()?.as_path()),
            "待安装文件路径无效，请重新下载"
        );
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // FILE_SHARE_READ
        }
        let mut guard = options.open(&file)?;
        let mut digest = Sha256::new();
        std::io::copy(&mut guard, &mut digest)?;
        let actual = format!("{:x}", digest.finalize());
        if actual != expected || self.plan.digest.as_ref().is_some_and(|d| *d != actual) {
            return Err(UpdateError::ChecksumMismatch {
                expected: expected.into(),
                actual,
            }
            .into());
        }
        Ok((file, guard))
    }
}

#[derive(Default)]
pub(crate) struct PendingInstalls(Mutex<HashMap<String, Pending>>);

impl PendingInstalls {
    pub(super) fn insert(&self, task: Pending) {
        self.0
            .lock()
            .unwrap()
            .insert(task.plan.app_id.clone(), task);
    }
    pub(crate) fn event(&self, id: &str) -> Option<Event> {
        self.0.lock().unwrap().get(id).map(Pending::event)
    }
    pub(super) fn has_pending(&self) -> bool {
        !self.0.lock().unwrap().is_empty()
    }
    pub(super) fn owns(&self, job: &Path) -> bool {
        // Both paths are immediate children of the same validated cache root.
        // Matching the generated UUID avoids Windows short/long name aliases.
        self.0
            .lock()
            .unwrap()
            .values()
            .any(|t| t.job.file_name() == job.file_name())
    }
}

impl Engine<'_> {
    pub async fn resume(
        &self,
        a: &ManagedApp,
        mode: InstallerExecutionMode,
        emit: &Progress<'_>,
    ) -> Result<ChecksumStatus> {
        let _guard = lock(self.paths)?;
        let task = self
            .store
            .pending_installs()
            .0
            .lock()
            .unwrap()
            .remove(&a.id)
            .context("待安装任务已结束，请重新检查更新")?;
        let p = &task.plan;
        let root = cache::root(self.paths, &self.store.settings()?)?;
        ensure!(
            cache::directory(&task.job, false)?
                && task.job.canonicalize()?.parent() == Some(root.canonicalize()?.as_path()),
            "待安装目录无效，请重新下载"
        );
        let local = version::detect(&a.as_app()).await;
        if !a.verified
            || a.watch.is_some()
            || a.repository != task.repository
            || a.mode != p.mode
            || a.executable != p.target
            || a.skipped_tag.as_ref() == Some(&p.to_version)
            || local.is_none_or(|v| Some(v.normalized) != p.from_version)
        {
            cache::finish(&task.job)?;
            bail!("软件或版本已变化，请重新检查更新");
        }
        self.perform(a, task, mode, emit).await
    }
}

impl StateStore {
    pub(crate) fn pending_installs(&self) -> &PendingInstalls {
        &self.2
    }

    pub fn cancel_install(&self, paths: &AppPaths, id: &str) -> Result<u64> {
        let _guard = lock(paths)?;
        let mut waiting = self.pending_installs().0.lock().unwrap();
        let Some(task) = waiting.get(id) else {
            return Ok(0);
        };
        let bytes = if cache::directory(&task.job, false)? {
            cache::finish(&task.job)?
        } else {
            0
        };
        waiting.remove(id);
        Ok(bytes)
    }
}
