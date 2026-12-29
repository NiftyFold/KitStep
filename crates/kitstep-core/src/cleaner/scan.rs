use super::*;
use crate::key;
use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

const MIN: u64 = 10 * 1024 * 1024;
const DAY: u64 = 86400;
const WEEK: u64 = 7 * DAY;
const PENDING: &str = "近期下载，可能尚未安装，删除后该软件可能重新下载";
const KNOWN: &[(&str, &str)] = &[
    ("JianyingPro", "剪映专业版"),
    ("Netease/CloudMusic", "网易云音乐"),
    ("Tencent/WeChat", "微信"),
    ("Tencent/Weixin", "微信"),
    ("Tencent/QQ", "QQ"),
    ("Tencent/QQNT", "QQNT"),
    ("DingTalk", "钉钉"),
    ("DingTalk/Dingtalk", "钉钉"),
    ("ByteDance/Feishu", "飞书"),
    ("Feishu", "飞书"),
    ("Tencent/WXWork", "企业微信"),
    ("Kingsoft/WPS Office", "WPS Office"),
    ("Kingsoft/Office6", "WPS Office"),
    ("Bilibili", "哔哩哔哩"),
    ("BaiduNetdisk", "百度网盘"),
    ("Google/Chrome", "Google Chrome"),
    ("Microsoft/Edge", "Microsoft Edge"),
    ("Programs/Microsoft VS Code", "Microsoft Visual Studio Code"),
    ("Programs/Cursor", "Cursor"),
    ("Discord", "Discord"),
    ("orca-updater", "Orca"),
];
fn entries(p: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}
fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn package(p: &Path, download: bool) -> bool {
    let e = ext(p);
    matches!(e.as_str(), "exe" | "msi" | "msix" | "msixbundle")
        || (!download && matches!(e.as_str(), "nupkg" | "7z" | "zip" | "cab" | "msp"))
}
pub(super) fn cold_fragment(age: u64, size: u64) -> bool {
    age > DAY && size >= MIN
}
fn fragment(p: &Path) -> bool {
    let file = label(p).to_lowercase();
    matches!(ext(p).as_str(), "part" | "crdownload" | "partial" | "tmp")
        || file.starts_with("temp-")
        || file.starts_with("tmp-")
}
fn retained(path: &Path) -> bool {
    label(path).eq_ignore_ascii_case("installer.exe")
        && path
            .parent()
            .is_some_and(|p| label(p).to_lowercase().ends_with("-updater"))
}

fn setup(p: &Path) -> bool {
    let name = label(p).to_lowercase();
    ["install", "setup", "upgrade", "patch", "update"]
        .iter()
        .any(|s| name.contains(s))
}

// The updater itself often lives beside its downloads. It is part of the
// application, even if it hasn't been modified in months.
fn helper(name: &str) -> bool {
    name.starts_with("unins")
        || name.ends_with("updater.exe")
        || name.ends_with("updatehelper.exe")
        || name.ends_with("updateservice.exe")
        || matches!(
            name,
            "update.exe" | "upgrade.exe" | "setuphost.exe" | "patcher.exe"
        )
}
fn filename_version(p: &Path) -> Option<Comparable> {
    static VERSION: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)(?:^|[^0-9.])(\d+(?:\.\d+){1,3}(?:-(?:alpha|beta|rc|preview)\.?\d*)?)",
        )
        .unwrap()
    });
    let stem = p.file_stem()?.to_str()?;
    VERSION
        .captures_iter(stem)
        .filter_map(|c| valid(&c[1]))
        .max()
}
pub(super) fn valid(raw: &str) -> Option<Comparable> {
    normalize(raw).filter(|v| Some(v) != normalize("0.0.0").as_ref())
}
fn binary_version(p: &Path) -> Option<Comparable> {
    #[cfg(windows)]
    {
        let raw = match ext(p).as_str() {
            "exe" => crate::version::pe::read(p),
            "msi" => platform::msi_version(p),
            _ => None,
        };
        raw.as_deref().and_then(valid)
    }
    #[cfg(not(windows))]
    {
        let _ = p;
        None
    }
}

fn metadata_version(info: &Path, package: &Path, folders: &Folders) -> Option<Comparable> {
    folders.guard(info, false).ok()?;
    platform::identity(info, false).ok()?;
    let data: serde_json::Value = serde_json::from_str(&crate::read_small(info)?).ok()?;
    let name = data
        .get("fileName")
        .or_else(|| data.get("path"))
        .and_then(|n| n.as_str());
    // A newer pending download may coexist with a cached installer.exe.
    // Never attribute another installer's metadata to this file.
    if name.is_some_and(|n| !label(Path::new(n)).eq_ignore_ascii_case(label(package))) {
        return None;
    }
    data.get("version")
        .and_then(|v| v.as_str())
        .and_then(valid)
        .or_else(|| name.and_then(|n| filename_version(Path::new(n))))
}

fn package_version(
    p: &Path,
    kind: Kind,
    folders: &Folders,
    info: &crate::version::ProductInfo,
) -> Option<Comparable> {
    if kind == Kind::Old {
        return history_version(p, !label(p).to_lowercase().starts_with("app-"));
    }
    let filename = filename_version(p);
    if filename.is_some() {
        return filename;
    }
    let parent = p.parent()?;
    let mut version = valid(label(parent));
    if kind == Kind::Package {
        for dir in [parent.to_owned(), parent.join("pending")] {
            version = version.max(metadata_version(&dir.join("update-info.json"), p, folders));
        }
    }
    // Conflicting sources must never make a newer package look obsolete.
    version.max(if ext(p) == "exe" {
        info.version.as_deref().and_then(valid)
    } else {
        binary_version(p)
    })
}

fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn history_version(path: &Path, jy: bool) -> Option<Comparable> {
    let s = label(path).to_lowercase();
    normalize(if jy { &s } else { s.strip_prefix("app-")? })
}
fn update_dir(name: &str) -> bool {
    [
        "update",
        "upgrade",
        "patch",
        "pending",
        "installer",
        "setup",
    ]
    .iter()
    .any(|s| name.contains(s))
}

impl ContextData {
    pub(super) fn installed(&self, app: &App) -> Option<Comparable> {
        app.version.clone().or_else(|| {
            let exe = app.icon.as_deref()?;
            self.folders.guard(exe, false).ok()?;
            binary_version(exe)
        })
    }

    pub(super) fn owner(&self, dir: &Path, name: &str) -> Option<&App> {
        let target = norm(dir);
        let direct = |a: &&App| norm(&a.root) == target;
        let mut matches = self.apps.iter().filter(direct).peekable();
        if matches.peek().is_some() {
            return matches.min_by_key(|a| &a.version);
        }
        let k = key(name);
        // Some uninstall entries include the DisplayVersion in DisplayName.
        // Only strip a suffix that agrees with that record's version.
        let mut named = self.apps.iter().filter(|a| {
            key(&a.name) == k
                || key(label(&a.root)) == k
                || a.name.rsplit_once(' ').is_some_and(|(base, suffix)| {
                    a.version.is_some() && valid(suffix) == a.version && key(base) == k
                })
        });
        let first = named.next()?;
        named
            .all(|a| norm(&a.root) == norm(&first.root) && a.version == first.version)
            .then_some(first)
    }

    fn old(&self, root: &Path, path: &Path, package: bool, app: &App) -> bool {
        if norm(root) != norm(&app.root) {
            return false;
        }
        let Some(active) = &app.version else {
            return false;
        };
        let jy = !package
            && path
                .parent()
                .is_some_and(|p| label(p).eq_ignore_ascii_case("apps"));
        let Some(v) = (if package {
            filename_version(path)
        } else {
            history_version(path, jy)
        }) else {
            return false;
        };
        if v >= *active {
            return false;
        }
        let folder = if jy {
            root.join("Apps")
        } else {
            root.to_owned()
        };
        if self.folders.guard(&folder, false).is_err() {
            return false;
        }
        // Require a separately present, newer installation. Never offer the
        // highest local directory, even if the registry is ahead of the disk.
        let mut newer = false;
        for dir in entries(&folder) {
            let Some(other) = history_version(&dir, jy) else {
                continue;
            };
            if &other == active && self.folders.guard(&dir, false).is_ok() && dir.is_dir() {
                newer = true;
            }
            if other == v
                && (self.processes.iter().any(|p| p.starts_with(norm(&dir)))
                    || self.apps.iter().any(|a| {
                        a.icon
                            .as_ref()
                            .is_some_and(|p| norm(p).starts_with(norm(&dir)))
                    }))
            {
                return false;
            }
        }
        newer
    }
    pub(super) fn still_old(&self, item: &Item) -> bool {
        self.owner(&item.owner, &item.app)
            .is_some_and(|app| self.old(&item.owner, &item.path, item.kind == Kind::Squirrel, app))
    }

    pub(super) fn scan(
        &self,
        downloads: bool,
        cancel: &AtomicBool,
        progress: impl Fn(Progress),
    ) -> Result<Vec<Item>> {
        let f = &self.folders;
        let mut s = Scan {
            ctx: self,
            send: &progress,
            status: Progress {
                percent: 20,
                stage: "正在检查常用软件的更新目录",
                current_path: PathBuf::new(),
                scanned_dirs: 0,
            },
            last: Instant::now(),
            cancel,
            seen: HashSet::new(),
            items: vec![],
            icons: HashMap::new(),
            visited: HashMap::new(),
        };
        s.stage(20, "正在检查常用软件的更新目录");
        let mut roots = HashSet::new();
        for app in &self.apps {
            s.check()?;
            if roots.insert(norm(&app.root)) {
                s.rules(&app.root, &app.name)?;
            }
        }
        for parent in [&f.local, &f.roaming, &f.common] {
            if f.guard(parent, false).is_err() {
                continue;
            }
            for (suffix, name) in KNOWN {
                let dir = parent.join(suffix);
                if roots.insert(norm(&dir)) {
                    s.rules(&dir, name)?;
                }
            }
            for dir in entries(parent) {
                s.check()?;
                if roots.insert(norm(&dir)) {
                    let name = label(&dir);
                    let name = if name.to_lowercase().ends_with("-updater") {
                        &name[..name.len() - 8]
                    } else {
                        name
                    };
                    s.rules(&dir, name)?;
                }
            }
        }
        s.stage(55, "正在查找其他软件的安装包");
        for dir in [&f.local, &f.roaming, &f.temp, &f.common]
            .into_iter()
            .chain(self.apps.iter().map(|a| &a.root))
        {
            if f.guard(dir, false).is_ok() {
                s.hot(dir, 4, false)?;
            }
        }
        if downloads && f.guard(&f.downloads, true).is_ok() {
            s.stage(88, "正在检查下载文件夹中的旧安装包");
            s.downloads(&f.downloads, 1)?;
        }
        s.check()?;
        s.stage(100, "检查完成");
        s.items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
        Ok(s.items)
    }
}

struct Scan<'a> {
    send: &'a dyn Fn(Progress),
    status: Progress,
    last: Instant,
    ctx: &'a ContextData,
    cancel: &'a AtomicBool,
    seen: HashSet<PathBuf>,
    items: Vec<Item>,
    icons: HashMap<PathBuf, Option<String>>,
    visited: HashMap<PathBuf, u8>,
}
impl Scan<'_> {
    fn stage(&mut self, percent: u8, stage: &'static str) {
        self.status.percent = percent;
        self.status.stage = stage;
        (self.send)(self.status.clone());
        self.last = Instant::now();
    }
    fn visit(&mut self, dir: &Path) {
        self.status.scanned_dirs += 1;
        if self.status.current_path.as_os_str().is_empty()
            || self.last.elapsed() >= Duration::from_millis(100)
        {
            self.status.current_path = dir.to_owned();
            (self.send)(self.status.clone());
            self.last = Instant::now();
        }
    }

    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "扫描已取消");
        Ok(())
    }

    fn rules(&mut self, root: &Path, name: &str) -> Result<()> {
        let f = &self.ctx.folders;
        if f.guard(root, false).is_err() || !root.is_dir() {
            return Ok(());
        }
        self.visit(root);
        let electron = label(root).to_lowercase().ends_with("-updater");
        let jy = label(root).eq_ignore_ascii_case("jianyingpro") || name.contains("剪映");

        if electron {
            for path in entries(root) {
                self.check()?;
                if fragment(&path) {
                    self.add(&path, root, name, Kind::Fragment)?;
                } else if retained(&path)
                    || (package(&path, true)
                        && setup(&path)
                        && !helper(&label(&path).to_lowercase()))
                {
                    self.add(&path, root, name, Kind::Package)?;
                }
            }
        }
        for dir in [
            "Update",
            "Updates",
            "TempUpdate",
            "Upgrade",
            "Update/Download",
            "Update/Packages",
            "Updater/Download",
            "Update/Install",
            "pending",
            "Download",
            "packages",
            "Apps",
        ] {
            self.check()?;
            if (dir == "pending" && !electron) || (matches!(dir, "Download" | "Apps") && !jy) {
                continue;
            }
            // The root was checked above. Stop at the first missing or linked
            // component instead of probing all its ancestors for every rule.
            let mut folder = root.to_owned();
            if !dir.split('/').all(|part| {
                folder.push(part);
                fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir() && !platform::linked(&m))
                    && !f.blocked(&folder, false)
                    && fs::symlink_metadata(folder.join(".git"))
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            }) {
                continue;
            }
            self.visit(&folder);
            for path in entries(&folder) {
                self.check()?;
                match dir {
                    "packages" | "Apps" => {
                        let pkg = dir == "packages";
                        if (!pkg || ext(&path) == "nupkg")
                            && self
                                .ctx
                                .owner(root, name)
                                .is_some_and(|a| self.ctx.old(root, &path, pkg, a))
                        {
                            self.add(
                                &path,
                                root,
                                name,
                                if pkg { Kind::Squirrel } else { Kind::Old },
                            )?;
                        }
                    }
                    _ if fragment(&path) => self.add(&path, root, name, Kind::Fragment)?,
                    _ if package(&path, false) && ext(&path) != "nupkg" => {
                        let file = label(&path).to_ascii_lowercase();
                        let strong = electron && dir == "pending"
                            || setup(&path)
                            || (ext(&path) == "exe"
                                && filename_version(&path).is_some()
                                && [name, label(root)]
                                    .iter()
                                    .any(|s| !s.is_empty() && key(&file).starts_with(&key(s))))
                            || matches!(ext(&path).as_str(), "msi" | "msix" | "msixbundle" | "msp");
                        if strong && !helper(&file) {
                            self.add(&path, root, name, Kind::Package)?;
                        }
                    }
                    _ => {}
                }
            }
        }
        if fs::symlink_metadata(root.join("packages")).is_ok()
            && f.guard(&root.join("packages"), false).is_ok()
            && let Some(a) = self.ctx.owner(root, name)
        {
            for path in entries(root) {
                self.check()?;
                if self.ctx.old(root, &path, false, a) {
                    self.add(&path, root, name, Kind::Old)?;
                }
            }
        }
        Ok(())
    }

    fn hot(&mut self, dir: &Path, depth: u8, semantic: bool) -> Result<()> {
        self.check()?;
        let key = norm(dir);
        if self.visited.get(&key).is_some_and(|&done| done >= depth) {
            return Ok(());
        }
        let temp = key == norm(&self.ctx.folders.temp);
        self.visited.insert(key, depth);
        self.visit(dir);
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            self.check()?;
            if !semantic && !temp && entry.file_type().is_ok_and(|t| !t.is_dir()) {
                continue;
            }
            let path = entry.path();
            let name = label(&path).to_lowercase();
            if matches!(name.as_str(), "packages" | "apps" | "downloads")
                || name.starts_with("app-")
                || helper(&name)
            {
                continue;
            }
            let Ok(m) = entry.metadata() else {
                continue;
            };
            if platform::linked(&m) {
                continue;
            }
            if m.is_dir() && depth > 0 {
                if self.ctx.folders.blocked(&path, false)
                    || !fs::symlink_metadata(path.join(".git"))
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    continue;
                }
                self.hot(&path, depth - 1, semantic || update_dir(&name))?;
            } else if m.is_file()
                && (semantic || (temp && setup(&path)))
                && m.len() >= MIN
                && package(&path, false)
            {
                let owner = path
                    .ancestors()
                    .skip(1)
                    .find(|d| !update_dir(&label(d).to_lowercase()))
                    .unwrap_or(dir);
                self.add(
                    &path,
                    owner,
                    if temp { label(&path) } else { label(owner) },
                    Kind::Possible,
                )?;
            }
        }
        Ok(())
    }

    fn downloads(&mut self, dir: &Path, depth: u8) -> Result<()> {
        self.visit(dir);
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            self.check()?;
            let Ok(m) = entry.metadata() else { continue };
            if platform::linked(&m) || (m.is_file() && m.len() < MIN) {
                continue;
            }
            let path = entry.path();
            let f = &self.ctx.folders;
            if f.guard(&path, true).is_err() {
                continue;
            }
            if path.is_dir() && depth > 0 {
                self.downloads(&path, depth - 1)?;
            } else if package(&path, true) {
                self.add(&path, dir, label(&path), Kind::Download)?;
            }
        }
        Ok(())
    }

    fn add(&mut self, path: &Path, owner: &Path, name: &str, kind: Kind) -> Result<()> {
        self.check()?;
        let ctx = self.ctx;
        let key = norm(path);
        let dl = kind == Kind::Download;
        if self.seen.contains(&key)
            || ctx.ignored.contains(&key)
            || ctx.folders.guard(path, dl).is_err()
        {
            return Ok(());
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            return Ok(());
        };
        if (kind == Kind::Old) != meta.is_dir() || ctx.is_target(path) {
            return Ok(());
        }
        let modified = meta.modified().map(seconds).unwrap_or(0);
        let age = if modified == 0 {
            0
        } else {
            seconds(SystemTime::now()).saturating_sub(modified)
        };
        if dl && (age <= WEEK || meta.len() < MIN) {
            return Ok(());
        }
        self.seen.insert(key);
        // Don't let the subsequent heuristic pass rediscover a fresh download.
        if kind == Kind::Fragment && !cold_fragment(age, meta.len()) {
            return Ok(());
        }
        let (stamp, inaccessible) = match ctx.folders.inspect(path, dl, self.cancel) {
            Ok(stamp) => (stamp, false),
            Err(e) if e.to_string() == BUSY => (
                Stamp {
                    bytes: meta.len(),
                    ..Default::default()
                },
                true,
            ),
            Err(_) => return Ok(()),
        };
        #[cfg(windows)]
        let info = if !inaccessible && kind != Kind::Old && ext(path) == "exe" {
            crate::version::pe::metadata(path).unwrap_or_default()
        } else {
            Default::default()
        };
        #[cfg(not(windows))]
        let info = crate::version::ProductInfo::default();
        let evidence = Evidence::new(name, path, &info);
        let (app, installation) = ctx.identify(owner, &evidence);
        let name = app
            .map(|a| a.name.as_str())
            .or(info.product_name.as_deref())
            .or(info.file_description.as_deref())
            .unwrap_or(name);
        let locked = inaccessible
            || busy(&ctx.processes, path, owner, name)
            || app
                .is_some_and(|a| a.root.is_absolute() && busy(&ctx.processes, path, &a.root, name));
        let installed = app.and_then(|a| ctx.installed(a));
        let package = if locked {
            filename_version(path)
        } else {
            package_version(path, kind, &ctx.folders, &info)
        };
        let relation = match (&package, &installed) {
            (Some(v), Some(active)) => match v.cmp(active) {
                std::cmp::Ordering::Less => Relation::Older,
                std::cmp::Ordering::Equal => Relation::Same,
                std::cmp::Ordering::Greater => Relation::Newer,
            },
            _ => Relation::Unknown,
        };
        let (tier, reason) = if locked {
            (Tier::Locked, BUSY.into())
        } else {
            classify(
                kind,
                path,
                relation,
                installation,
                age,
                modified != 0 && (installed.is_none() || relation == Relation::Newer),
            )
        };
        let mut checks = if locked { vec![] } else { vec![reason.clone()] };
        if modified != 0 {
            checks.push(format!("距上次修改 {} 天", age / DAY));
        }
        checks.push(
            if locked {
                BUSY
            } else {
                "未发现文件占用或正在进行的更新"
            }
            .into(),
        );
        let icon = app
            .and_then(|a| a.icon.as_ref())
            .filter(|p| ctx.folders.guard(p, false).is_ok())
            .and_then(|p| {
                self.icons
                    .entry(p.clone())
                    .or_insert_with(|| crate::icons::installed_icon(p))
                    .clone()
            })
            .or_else(|| {
                (!inaccessible && kind != Kind::Old && ext(path) == "exe")
                    .then(|| crate::icons::installed_icon(path))
                    .flatten()
            });
        self.items.push(Item {
            id: uuid::Uuid::new_v4().to_string(),
            app: name.into(),
            path: path.components().collect(),
            bytes: stamp.bytes,
            modified,
            tier,
            reason,
            installation,
            evidence,
            product_name: info.product_name,
            company_name: info
                .company_name
                .or_else(|| app.and_then(|a| a.publisher.clone())),
            file_description: info.file_description,
            checks,
            icon,
            stamp,
            owner: owner.into(),
            installed_version: installed.as_ref().map(|v| v.to_string()),
            package_version: package.map(|v| v.to_string()),
            relation,
            installed,
            kind,
        });
        Ok(())
    }
}

pub(super) fn classify(
    kind: Kind,
    path: &Path,
    relation: Relation,
    installation: Installation,
    age: u64,
    warn_pending: bool,
) -> (Tier, String) {
    let days = age / DAY;
    let pending = path
        .parent()
        .is_some_and(|p| label(p).eq_ignore_ascii_case("pending"));
    match kind {
        Kind::Old => (Tier::Review, "旧版本程序目录，请确认不再需要".into()),
        Kind::Possible => (Tier::Review, "疑似更新包，请核对用途".into()),
        Kind::Download => (Tier::Review, "位于个人下载目录，请确认非手动收藏".into()),
        Kind::Fragment => (Tier::Safe, "下载中断残片 · 可安心清理".into()),
        Kind::Package if retained(path) && age <= WEEK => (
            Tier::Review,
            "更新缓存尚未确认超过 7 天，建议暂时保留".into(),
        ),
        _ if relation == Relation::Older => (Tier::Safe, "旧版残留".into()),
        _ if relation == Relation::Same => (Tier::Safe, "与当前版一致".into()),
        Kind::Package
            if installation == Installation::Missing
                && age > 30 * DAY
                && matches!(
                    ext(path).as_str(),
                    "exe" | "msi" | "msix" | "msixbundle" | "msp"
                ) =>
        {
            let idle = if days < 60 {
                format!("{days} 天")
            } else {
                format!("{} 个月", days / 30)
            };
            (
                Tier::Safe,
                format!("未在本机找到该软件（疑似已卸载）· 闲置 {idle}"),
            )
        }
        Kind::Package if retained(path) && age > WEEK && relation != Relation::Newer => (
            Tier::Safe,
            format!("更新完成后的留底缓存（闲置 {days} 天）"),
        ),
        _ if pending && warn_pending && age <= WEEK => (Tier::Review, PENDING.into()),
        _ if !package(path, true) && ext(path) != "msp" => {
            (Tier::Review, "更新文件，请核对用途".into())
        }
        _ if age > WEEK => (
            Tier::Review,
            format!("已闲置 {days} 天 · 独立安装包，删除不影响软件使用"),
        ),
        _ => (Tier::Review, "独立安装包，请确认是否保留".into()),
    }
}
