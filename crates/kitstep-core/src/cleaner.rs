//! On-demand update cleanup. Only opaque IDs from the last successful scan
//! may be used to operate on files. No path supplied by IPC is ever deleted.
use crate::{
    storage::{AppPaths, StateStore},
    version::{Comparable, normalize},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

mod identity;
#[cfg(windows)]
#[path = "cleaner/windows.rs"]
mod platform;
use identity::{Evidence, Installation};
mod safety;
mod scan;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(not(windows))]
mod platform {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    pub fn linked(m: &fs::Metadata) -> bool {
        m.is_symlink()
    }
    pub fn identity(path: &Path, dir: bool) -> Result<u64> {
        let m = fs::symlink_metadata(path)?;
        ensure!(dir || m.nlink() == 1, LINK);
        Ok(m.ino())
    }
    pub fn folders() -> Result<Folders> {
        anyhow::bail!("仅支持 Windows")
    }
    pub fn processes() -> Result<Vec<PathBuf>> {
        Ok(vec![])
    }
    pub fn recycle(_: &Path) -> Result<()> {
        anyhow::bail!("仅支持 Windows")
    }
}
use safety::{BUSY, LINK, Stamp, busy, norm};

#[derive(Debug, Serialize)]
pub struct Ignored {
    pub path: String,
    pub app: String,
    pub added_at: i64,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Tier {
    Safe,
    Review,
    Locked,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Relation {
    Older,
    Same,
    Newer,
    Unknown,
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub percent: u8,
    pub stage: &'static str,
    pub current_path: PathBuf,
    pub scanned_dirs: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    id: String,
    app: String,
    path: PathBuf,
    bytes: u64,
    modified: u64,
    tier: Tier,
    reason: String,
    checks: Vec<String>,
    icon: Option<String>,
    #[serde(skip)]
    stamp: Stamp,
    #[serde(skip)]
    owner: PathBuf,
    #[serde(skip)]
    installed: Option<Comparable>,
    #[serde(skip)]
    evidence: Evidence,
    installation: Installation,
    product_name: Option<String>,
    company_name: Option<String>,
    file_description: Option<String>,
    package_version: Option<String>,
    installed_version: Option<String>,
    relation: Relation,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Fragment,
    Package,
    Old,
    Possible,
    Download,
    Squirrel,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Recycle,
    Permanent,
}

#[derive(Serialize)]
struct Skip {
    path: PathBuf,
    reason: String,
}
#[derive(Serialize)]
pub struct Receipt {
    mode: Mode,
    removed: Vec<String>,
    bytes: u64,
    skipped: Vec<Skip>,
}

struct Folders {
    local: PathBuf,
    roaming: PathBuf,
    common: PathBuf,
    temp: PathBuf,
    downloads: PathBuf,
    protected: Vec<PathBuf>,
}
struct App {
    publisher: Option<String>,
    name: String,
    root: PathBuf,
    version: Option<Comparable>,
    icon: Option<PathBuf>,
}
struct ContextData {
    folders: Folders,
    apps: Vec<App>,
    // Additional evidence must never expand the set of directories we clean.
    hints: Vec<App>,
    index_complete: bool,
    processes: Vec<PathBuf>,
    ignored: HashSet<PathBuf>,
}
fn label(p: &Path) -> &str {
    p.file_name().and_then(|s| s.to_str()).unwrap_or_default()
}

impl ContextData {
    fn load(paths: &AppPaths, store: &StateStore) -> Result<Self> {
        let mut folders = platform::folders().context("无法确认个人文件夹的位置，已停止扫描")?;
        folders
            .protected
            .push(paths.tmp.parent().context("无法定位数据目录")?.into());
        folders.protected.push(
            std::env::current_exe()?
                .parent()
                .context("无法定位安装目录")?
                .into(),
        );
        folders
            .protected
            .extend(store.settings()?.download_cache_dir.map(PathBuf::from));
        folders.protected.extend(
            store
                .rollback_records(i64::MAX)?
                .into_iter()
                .map(|r| r.directory),
        );
        folders.protected.extend(
            store
                .all_skill_rollbacks(i64::MAX)?
                .into_iter()
                .map(|r| r.snapshot_path),
        );
        let mut apps = Vec::new();
        let mut hints = vec![];
        let (records, mut index_complete) = crate::scanner::registry_index();
        for record in records {
            let mut root = record.dir;
            if label(&root).to_ascii_lowercase().starts_with("app-")
                || (label(&root).eq_ignore_ascii_case("apps")
                    && (record.name.contains("剪映")
                        || record.name.eq_ignore_ascii_case("JianyingPro")))
            {
                root.pop();
            } else if normalize(label(&root)).is_some()
                && root
                    .parent()
                    .is_some_and(|p| label(p).eq_ignore_ascii_case("apps"))
            {
                root.pop();
                root.pop();
            }
            let mut app = App {
                name: record.name,
                publisher: record.publisher,
                root: PathBuf::new(),
                version: record.version.as_deref().and_then(scan::valid),
                icon: record.icon,
            };
            if !root.is_absolute()
                || root.parent().is_none_or(|p| p.parent().is_none())
                    && matches!(
                        label(&root).to_lowercase().as_str(),
                        "" | "program files" | "program files (x86)" | "users"
                    )
            {
                hints.push(app);
                continue;
            }
            if crate::key(&app.name).starts_with("kitstep") {
                folders.protected.push(root);
                continue;
            }
            app.root = root;
            apps.push(app);
        }
        folders.protected = folders.protected.iter().map(|p| norm(p)).collect();
        #[cfg(windows)]
        {
            match platform::shortcuts() {
                Ok(links) => identity::add_links(&folders, &mut hints, links),
                Err(_) => index_complete = false,
            }
        }
        index_complete &= identity::programs(&folders, &mut hints);
        let ignored = store
            .cleaner_ignored()?
            .iter()
            .map(|i| PathBuf::from(&i.path))
            .collect();
        Ok(Self {
            folders,
            apps,
            hints,
            index_complete,
            processes: platform::processes()?,
            ignored,
        })
    }
}

#[derive(Default)]
pub struct Cleaner {
    items: HashMap<String, Item>,
}

impl Cleaner {
    pub fn scan(
        &mut self,
        paths: &AppPaths,
        store: &StateStore,
        downloads: bool,
        cancel: &AtomicBool,
        progress: impl Fn(Progress),
    ) -> Result<Vec<Item>> {
        self.items.clear();
        progress(Progress {
            percent: 5,
            stage: "正在确认已安装的软件和版本",
            current_path: PathBuf::new(),
            scanned_dirs: 0,
        });
        let context = ContextData::load(paths, store)?;
        let items = context.scan(downloads, cancel, progress)?;
        self.items = items.iter().map(|i| (i.id.clone(), i.clone())).collect();
        Ok(items)
    }
    pub fn ai_input(&self, id: &str) -> Result<crate::ai::Input> {
        let i = self.item(id)?;
        Ok(crate::ai::Input::Cleaner {
            path: i.path.to_string_lossy().into_owned(),
            bytes: i.bytes,
            modified: i.modified,
            signature: i.stamp.signature,
            product: i.product_name.clone().unwrap_or_else(|| i.app.clone()),
            publisher: i.company_name.clone().unwrap_or_default(),
            version: i.package_version.clone().unwrap_or_default(),
        })
    }
    fn item(&self, id: &str) -> Result<&Item> {
        self.items.get(id).context("扫描结果已过期，请重新扫描")
    }
    pub fn ignore(&mut self, store: &StateStore, id: &str) -> Result<()> {
        let item = self.item(id)?;
        store.ignore_cleaner(&norm(&item.path).to_string_lossy(), &item.app)?;
        self.items.remove(id);
        Ok(())
    }
    pub fn reveal(&self, id: &str) -> Result<()> {
        let path = &self.item(id)?.path;
        ensure!(path.exists(), "文件已移动，请重新扫描");
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn()?;
        Ok(())
    }
    pub fn clean(
        &mut self,
        paths: &AppPaths,
        store: &StateStore,
        ids: Vec<String>,
        mode: Mode,
        confirmed: bool,
    ) -> Result<Receipt> {
        ensure!(
            mode == Mode::Recycle || confirmed,
            "请确认彻底删除后无法恢复"
        );
        let mut ctx = ContextData::load(paths, store)?;
        self.execute(&mut ctx, ids, mode, platform::processes)
    }
    fn execute(
        &mut self,
        ctx: &mut ContextData,
        ids: Vec<String>,
        mode: Mode,
        processes: impl Fn() -> Result<Vec<PathBuf>>,
    ) -> Result<Receipt> {
        ensure!(
            ids.iter().all(|id| self.items.contains_key(id)),
            "扫描结果已过期，请重新扫描"
        );
        let mut receipt = Receipt {
            mode,
            removed: vec![],
            bytes: 0,
            skipped: vec![],
        };
        for id in ids {
            let Some(item) = self.items.get(&id) else {
                continue;
            };
            match ctx.remove(item, mode, &processes) {
                Ok(()) => {
                    receipt.bytes += item.bytes;
                    self.items.remove(&id);
                    receipt.removed.push(id);
                }
                Err(e) => receipt.skipped.push(Skip {
                    path: item.path.clone(),
                    reason: e.to_string(),
                }),
            }
        }
        Ok(receipt)
    }
}

impl ContextData {
    fn remove(
        &mut self,
        item: &Item,
        mode: Mode,
        processes: &impl Fn() -> Result<Vec<PathBuf>>,
    ) -> Result<()> {
        let path = &item.path;
        ensure!(!self.ignored.contains(&norm(path)), "已忽略");
        if item.kind == Kind::Download {
            ensure!(
                norm(path).starts_with(norm(&self.folders.downloads)),
                "下载文件夹已更改，请重新扫描"
            );
        }
        let stamp =
            self.folders
                .inspect(path, item.kind == Kind::Download, &AtomicBool::new(false))?;
        // A long batch may outlive a software restart or an updater launch.
        self.processes = processes().context("无法确认软件是否正在更新")?;
        let (app, state) = self.identify(&item.owner, &item.evidence);
        ensure!(
            state == item.installation && !self.is_target(path),
            "本机安装状态发生变化，请重新扫描"
        );
        ensure!(
            item.tier != Tier::Locked
                && !busy(&self.processes, path, &item.owner, &item.app)
                && !app.is_some_and(
                    |a| a.root.is_absolute() && busy(&self.processes, path, &a.root, &item.app)
                ),
            BUSY
        );
        ensure!(
            item.installed.as_ref() == app.and_then(|a| self.installed(a)).as_ref(),
            "已安装版本发生变化，请重新扫描"
        );
        ensure!(stamp == item.stamp, "文件已变化，请重新扫描");
        if matches!(item.kind, Kind::Old | Kind::Squirrel) {
            ensure!(self.still_old(item), "无法确认当前使用的版本，请重新扫描");
        }
        match mode {
            Mode::Recycle => platform::recycle(path).context("无法移入回收站，已保留原文件")?,
            Mode::Permanent => {
                if item.kind == Kind::Old {
                    fs::remove_dir_all(path)
                } else {
                    fs::remove_file(path)
                }
                .context("文件正在使用或没有删除权限")?;
            }
        }
        Ok(())
    }
}
