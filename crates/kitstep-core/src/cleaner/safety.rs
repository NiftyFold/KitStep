use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) const BUSY: &str = "文件正在使用或没有访问权限";
pub(super) const LINK: &str = "文件或目录包含链接，可能与其他位置共用";
const PROTECTED: &str = "此位置包含受保护的数据";

pub(super) fn norm(p: &Path) -> PathBuf {
    PathBuf::from(
        p.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('/', std::path::MAIN_SEPARATOR_STR)
            .to_lowercase(),
    )
}

fn forbidden(part: &str) -> bool {
    matches!(
        part,
        "windows"
            | "windowsapps"
            | "package cache"
            | "windows installer"
            | "releases"
            | "winsxs"
            | "system32"
            | "$recycle.bin"
            | "system volume information"
            | "documents"
            | "desktop"
            | "pictures"
            | "videos"
            | "music"
            | "文档"
            | "桌面"
            | "图片"
            | "视频"
            | "jianyingpro drafts"
            | "drafts"
            | "user data"
            | "projects"
            | "resources"
            | "cache"
            | "code cache"
            | "gpucache"
            | "shadercache"
            | "dawncache"
            | "cachestorage"
            | "service worker"
            | "indexeddb"
            | "local storage"
            | "extensions"
            | "blob_storage"
            | "crashpad"
            | "crashdumps"
            | "logs"
            | "log"
            | "npm-cache"
            | "pnpm-store"
            | ".pnpm-store"
            | ".npm"
            | ".nuget"
            | ".gradle"
            | ".m2"
            | ".idea"
            | ".vs"
            | "indices"
            | "index"
            | "steamapps"
            | "gamelogs"
            | "gameassets"
            | "textures"
            | "thumbnails"
            | "localcache"
            | "tempstate"
            | "webview2"
            | "ebwebview"
            | "wechat files"
            | "tencent files"
            | "xwechat_files"
            | "filestorage"
            | "msg"
            | "chatlogs"
            | "media"
            | "offline"
            | "offlinemusic"
            | "downloadmusic"
            | "downloadedmusic"
            | "musicdownload"
            | "cachemusic"
            | "musiclibrary"
            | "云音乐"
            | "下载歌曲"
            | "离线歌曲"
            | "歌词"
            | "songs"
            | "song"
            | "cloudmusiccache"
            | "cloudmusicdata"
            | "musiccache"
            | "cachedata"
            | "lyric"
            | "lyrics"
            | "playlist"
            | "account"
            | "accounts"
            | "userdata"
            | "netease cloud music"
            | "profile"
            | "profiles"
            | "default"
            | "workspaces"
            | "sessions"
            | ".git"
            | ".svn"
            | "node_modules"
            | "target"
            | "build"
            | "dist"
            | "out"
            | ".venv"
            | ".cargo"
            | "kitstep"
            | "kitstep-updater"
            | ".kitstep-cache"
            | "rollback"
            | "rollbacks"
            | "snapshots"
            | "snapshot"
            | "skill-rollbacks"
    ) || part.starts_with("profile ")
        || part.starts_with("kitstep_")
        || part.starts_with("kitstep-")
        || part.starts_with("kitstep.")
}

impl Folders {
    pub(super) fn blocked(&self, path: &Path, downloads: bool) -> bool {
        let p = norm(path);
        !p.is_absolute()
            || p.to_str().is_none()
            || (!downloads && p.starts_with(norm(&self.downloads)))
            || self.protected.iter().any(|root| p.starts_with(root))
            || p.components().any(|part| match part {
                std::path::Component::ParentDir => true,
                std::path::Component::Normal(v) => v
                    .to_str()
                    .is_none_or(|s| forbidden(s.trim_end_matches(['.', ' '])) || s.contains(':')),
                #[cfg(windows)]
                std::path::Component::Prefix(pre) => {
                    !matches!(pre.kind(), std::path::Prefix::Disk(_))
                }
                _ => false,
            })
    }

    // Check each parent before accessing the next component, also for explicit
    // registry roots that did not come from walking the hot directories.
    pub(super) fn guard(&self, p: &Path, downloads: bool) -> Result<()> {
        ensure!(
            !self.blocked(p, downloads) && p.to_str().is_some(),
            PROTECTED
        );
        let mut cur = PathBuf::new();
        for part in p.components() {
            cur.push(part);
            if matches!(part, std::path::Component::Normal(_)) {
                let m = fs::symlink_metadata(&cur)
                    .map_err(|_| anyhow::anyhow!("文件已移动或无法访问"))?;
                ensure!(!platform::linked(&m), LINK);
                if m.is_dir() {
                    ensure!(
                        fs::symlink_metadata(cur.join(".git"))
                            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                        PROTECTED
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn inspect(&self, p: &Path, downloads: bool, cancel: &AtomicBool) -> Result<Stamp> {
        self.guard(p, downloads)?;
        let mut stamp = Stamp::default();
        self.walk(p, downloads, cancel, &mut stamp, 0)?;
        Ok(stamp)
    }

    fn walk(
        &self,
        p: &Path,
        downloads: bool,
        cancel: &AtomicBool,
        stamp: &mut Stamp,
        depth: usize,
    ) -> Result<()> {
        ensure!(depth < 64 && !cancel.load(Ordering::Relaxed), "已停止检查");
        ensure!(
            !self.blocked(p, downloads) && p.to_str().is_some(),
            PROTECTED
        );
        let m = fs::symlink_metadata(p).map_err(|_| anyhow::anyhow!(BUSY))?;
        ensure!(!platform::linked(&m), LINK);
        let id = platform::identity(p, m.is_dir())?;
        let mut hash = DefaultHasher::new();
        (id, p, m.len(), m.modified()?).hash(&mut hash);
        stamp.signature ^= hash.finish();
        if m.is_dir() {
            for entry in fs::read_dir(p).map_err(|_| anyhow::anyhow!(BUSY))? {
                self.walk(&entry?.path(), downloads, cancel, stamp, depth + 1)?;
            }
        } else {
            ensure!(m.is_file(), PROTECTED);
            stamp.bytes += m.len();
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Stamp {
    pub bytes: u64,
    pub(super) signature: u64,
}

pub(super) fn busy(processes: &[PathBuf], path: &Path, owner: &Path, app: &str) -> bool {
    let (path, owner, app) = (norm(path), norm(owner), crate::key(app));
    processes.iter().any(|exe| {
        let name = label(exe);
        exe.starts_with(&path)
            || (["update", "upgrade", "install", "setup", "patch"]
                .iter()
                .any(|word| name.contains(word))
                && (exe.starts_with(&owner)
                    || (!app.is_empty() && crate::key(name).contains(&app))
                    || path.parent().is_some_and(|dir| exe.starts_with(dir))))
    })
}
