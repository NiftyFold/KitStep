use super::*;
use std::time::Duration;

const MB: u64 = 1024 * 1024;

pub(crate) fn scan_during_check(store: StateStore) -> usize {
    let mut s = Sandbox::new();
    s.file("Local/orca-updater/installer.exe", 1, 1);
    store.settings().unwrap();
    store.rollback_records(i64::MAX).unwrap();
    store.all_skill_rollbacks(i64::MAX).unwrap();
    s.ctx.ignored = store
        .cleaner_ignored()
        .unwrap()
        .into_iter()
        .map(|i| i.path.into())
        .collect();
    s.scan(false).len()
}

#[test]
fn installer_metadata_and_version_relations_are_conservative() {
    let mut s = Sandbox::new();
    for (name, version, age) in [
        ("Orca", "2.1.0", 10),
        ("Cherry Studio", "2.0.0", 0),
        ("Termius", "1.9.0", 0),
        ("Blank", "0.0.0.0", 0),
        ("Cold", "0.0.0", 19),
    ] {
        s.app(&format!("Apps/{name}"), name);
        let base = format!("Local/{}-updater", name.replace(' ', "-"));
        s.file(&format!("{base}/installer.exe"), 1, age);
        let meta = s.file(&format!("{base}/pending/update-info.json"), 0, 0);
        fs::write(
            meta,
            serde_json::json!({"version":version,"fileName":"installer.exe"}).to_string(),
        )
        .unwrap();
    }
    let items = s.scan(false);
    let find = |name: &str| items.iter().find(|i| i.app == name).unwrap();
    assert_eq!(items.len(), 5);
    for i in &items {
        assert_eq!(i.installed_version.as_deref(), Some("2.0.0"));
    }
    assert_eq!(find("Orca").relation, Relation::Newer);
    assert_eq!(find("Orca").tier, Tier::Review);
    assert_eq!(find("Cherry Studio").relation, Relation::Same);
    assert_eq!(find("Cherry Studio").tier, Tier::Review);
    assert_eq!(find("Termius").relation, Relation::Older);
    assert_eq!(find("Termius").package_version.as_deref(), Some("1.9.0"));
    assert_eq!(find("Blank").package_version, None);
    assert_eq!(find("Blank").tier, Tier::Review);
    assert_eq!(find("Cold").tier, Tier::Safe);
    assert_eq!(find("Cold").relation, Relation::Unknown);
}

#[test]
fn progress_counts_directories_and_prunes_large_non_update_trees() {
    let s = Sandbox::new();
    for dir in [
        "steamapps",
        "indices",
        "npm-cache",
        "GPUCache",
        "IndexedDB",
        "extensions",
        "Media",
    ] {
        s.file(&format!("Local/Test/{dir}/Update/setup.exe"), 11, 11);
    }
    for n in 0..100 {
        s.file(&format!("Local/Test/dir{n}/a.txt"), 0, 1);
    }
    s.file("Local/Netease/CloudMusic/Update/setup.exe", 1, 8);
    s.file("Local/JianyingPro/Update/setup.exe", 1, 8);
    let events = std::cell::RefCell::new(Vec::new());
    let items = s
        .ctx
        .scan(false, &AtomicBool::new(false), |p| {
            events.borrow_mut().push(p)
        })
        .unwrap();
    assert_eq!(items.len(), 2);
    let events = events.into_inner();
    let last = events.last().unwrap();
    assert!(last.scanned_dirs >= 100 && last.percent == 100);
    assert!(events.iter().any(|p| p.current_path.starts_with(&s.root)));
    assert!(
        events
            .windows(2)
            .all(|e| e[1].scanned_dirs >= e[0].scanned_dirs)
    );
    assert!(events.len() < last.scanned_dirs);
}

#[test]
fn nsis_installer_and_uninstaller_use_the_same_multiframe_icon() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../../../src-tauri/tauri.conf.json")).unwrap();
    let nsis = &config["bundle"]["windows"]["nsis"];
    assert_eq!(nsis["installerIcon"], "icons/icon.ico");
    assert_eq!(nsis["uninstallerIcon"], nsis["installerIcon"]);
    let icon = include_bytes!("../../../../src-tauri/icons/icon.ico");
    assert_eq!(icon[4], 6);
}

struct Sandbox {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    ctx: ContextData,
}
impl Sandbox {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_owned();
        let folders = Folders {
            local: root.join("Local"),
            roaming: root.join("Roaming"),
            common: root.join("Common"),
            temp: root.join("Temp"),
            downloads: root.join("Local/relocated"),
            protected: vec![
                norm(&root.join("Local/custom")),
                norm(&root.join("Local/own-home")),
                norm(&root.join("Local/backup14")),
                norm(&root.join("Local/kit-install")),
                norm(&root.join("Roaming/orca")),
            ],
        };
        Self {
            _tmp: tmp,
            root,
            ctx: ContextData {
                folders,
                apps: vec![],
                hints: vec![],
                index_complete: true,
                processes: vec![],
                ignored: HashSet::new(),
            },
        }
    }
    fn app(&mut self, path: &str, name: &str) {
        self.ctx.apps.push(App {
            root: self.root.join(path),
            publisher: None,
            name: name.into(),
            version: normalize("2.0.0"),
            icon: None,
        });
    }
    fn file(&self, name: &str, mb: u64, days: u64) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let f = fs::File::create(&path).unwrap();
        f.set_len(mb * MB).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(days * 86400))
            .unwrap();
        path
    }
    fn scan(&self, downloads: bool) -> Vec<Item> {
        self.ctx
            .scan(downloads, &AtomicBool::new(false), |_| {})
            .unwrap()
    }
    fn engine(&self) -> Cleaner {
        Cleaner {
            items: self
                .scan(false)
                .into_iter()
                .map(|i| (i.id.clone(), i))
                .collect(),
        }
    }
}
fn tier(items: &[Item], name: &str) -> Tier {
    items
        .iter()
        .find(|i| label(&i.path) == name)
        .unwrap_or_else(|| panic!("missing {name} in {items:?}"))
        .tier
}

#[test]
fn cross_drive_index_versions_and_cooldown() {
    let mut s = Sandbox::new();
    s.app("Elsewhere/CloudMusic", "网易云音乐");
    s.app("Elsewhere/Orca", "Orca");
    for name in ["setup-1.9.9.exe", "setup-2.0.0.exe", "setup-2.0.0.1.exe"] {
        s.file(&format!("Elsewhere/CloudMusic/Update/{name}"), 1, 10);
    }
    s.file("Local/orca-updater/pending/orca-2.1.0.exe", 1, 12);
    s.file("Local/orca-updater/installer.exe", 1, 6);
    s.file("Local/orca-updater/pending/old.exe", 1, 8);
    let items = s.scan(false);
    assert_eq!(items.len(), 6);
    for name in ["setup-1.9.9.exe", "setup-2.0.0.exe"] {
        assert_eq!(tier(&items, name), Tier::Safe);
    }
    for name in [
        "old.exe",
        "orca-2.1.0.exe",
        "setup-2.0.0.1.exe",
        "installer.exe",
    ] {
        assert_eq!(tier(&items, name), Tier::Review);
    }
}

#[test]
fn squirrel_protects_launcher_releases_current_latest_and_running() {
    let mut s = Sandbox::new();
    s.app("Local/Discord", "Discord");
    for name in [
        "Update.exe",
        "packages/RELEASES",
        "packages/Discord-1.0.0-full.nupkg",
        "packages/Discord-2.0.0-full.nupkg",
        "packages/Discord-3.0.0-full.nupkg",
        "app-1.0.0/old.exe",
        "app-1.5.0/run.exe",
        "app-2.0.0/Update/setup.exe",
        "app-3.0.0/new.exe",
    ] {
        s.file(&format!("Local/Discord/{name}"), 11, 10);
    }
    s.ctx
        .processes
        .push(norm(&s.root.join("Local/Discord/app-1.5.0/run.exe")));
    let items = s.scan(false);
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(tier(&items, "app-1.0.0"), Tier::Review);
    assert_eq!(tier(&items, "Discord-1.0.0-full.nupkg"), Tier::Safe);
    let mut engine = s.engine();
    s.ctx.apps[0].version = normalize("1.0.0");
    let receipt = engine
        .execute(
            &mut s.ctx,
            engine.items.keys().cloned().collect(),
            Mode::Permanent,
            || Ok(vec![]),
        )
        .unwrap();
    assert_eq!(receipt.skipped.len(), 2);
}

#[test]
fn data_repositories_self_custom_cache_and_snapshots_are_out_of_bounds() {
    let s = Sandbox::new();
    for dir in [
        "JianyingPro/JianyingPro Drafts",
        "JianyingPro/User Data",
        "JianyingPro/Projects",
        "JianyingPro/Resources",
        "JianyingPro/Cache",
        "WeChat Files",
        "Tencent Files",
        "Netease/CloudMusic/Offline",
        "Netease/CloudMusic/Lyrics",
        "Netease/CloudMusic/Account",
        "Chrome/Profile 1",
        "KitStep",
        "kit-install",
        "own-home",
        "custom",
        "backup14",
        ".kitstep-cache/rollback",
        "Documents",
        "Pictures",
        "Desktop",
        "Windows",
        "WinSxS",
        "Videos",
        "project/node_modules",
        "project/target",
    ] {
        s.file(&format!("Local/{dir}/Update/setup.exe"), 10, 15);
    }
    s.file("Roaming/orca/Update/setup.exe", 10, 15);
    s.file("Local/source/.git/config", 0, 0);
    s.file("Local/source/Update/setup.exe", 10, 15);
    assert!(s.scan(false).is_empty());
}

#[test]
fn hotspot_deduplicates_and_requires_review() {
    let s = Sandbox::new();
    s.file("Local/orca-updater/pending/old.exe", 10, 12);
    s.file("Roaming/Other/AutoUpdater/a.zip", 10, 12);
    s.file("Roaming/Other/Patch/b.7z", 9, 12);
    s.file("Roaming/Other/Patch/movie.mp4", 11, 12);
    s.file("Temp/Setup-1.0.exe", 11, 12);
    s.file("Temp/unrelated.exe", 11, 12);
    s.file("Common/Other/a/b/c/patch/deep.zip", 11, 12);
    let items = s.scan(false);
    assert_eq!(items.len(), 3, "{items:?}");
    assert_eq!(tier(&items, "old.exe"), Tier::Review);
    assert_eq!(tier(&items, "a.zip"), Tier::Review);
    assert_eq!(tier(&items, "Setup-1.0.exe"), Tier::Review);
}

#[test]
fn redirected_downloads_are_opt_in_shallow_cold_and_review_only() {
    let s = Sandbox::new();
    for (name, mb, age) in [
        ("Update/setup.exe", 10, 8),
        ("driver.msi", 10, 20),
        ("Update/a/deep.exe", 10, 20),
        ("fresh.msix", 11, 6),
        ("small.exe", 9, 12),
        ("tools.zip", 12, 20),
    ] {
        s.file(&format!("Local/relocated/{name}"), mb, age);
    }
    assert!(s.scan(false).is_empty());
    let items = s.scan(true);
    assert_eq!(items.len(), 2);
    assert!(
        items
            .iter()
            .all(|i| i.tier == Tier::Review && i.kind == Kind::Download)
    );
}

#[test]
fn sqlite_ignore_filter_and_restore() {
    let mut s = Sandbox::new();
    s.file("Local/Foo/Update/setup.exe", 1, 8);
    let paths = AppPaths::new(s.root.join("data"));
    let store = StateStore::open(&paths).unwrap();
    let mut engine = s.engine();
    let id = engine.items.keys().next().unwrap().clone();
    engine.ignore(&store, &id).unwrap();
    let store = StateStore::open(&paths).unwrap();
    let entry = store.cleaner_ignored().unwrap().pop().unwrap();
    assert_eq!(entry.app, "Foo");
    assert!(entry.added_at > 0);
    s.ctx.ignored.insert(PathBuf::from(&entry.path));
    assert!(s.scan(false).is_empty());
    store.restore_cleaner(&entry.path).unwrap();
    assert!(store.cleaner_ignored().unwrap().is_empty());
    s.ctx.ignored.clear();
    assert_eq!(s.scan(false).len(), 1);
}

#[test]
fn stale_or_hard_linked_files_skip_and_continue() {
    let mut s = Sandbox::new();
    let shared = s.file("Local/Test/Update/setup.exe", 1, 12);
    let changed = s.file("Local/Test/Update/patch.zip", 1, 12);
    let good = s.file("Local/Test/Update/good.msi", 2, 12);
    let mut engine = s.engine();
    fs::hard_link(&shared, s.root.join("another.exe")).unwrap();
    fs::write(&changed, b"replaced").unwrap();
    let result = engine
        .execute(
            &mut s.ctx,
            engine.items.keys().cloned().collect(),
            Mode::Permanent,
            || Ok(vec![]),
        )
        .unwrap();
    assert_eq!(result.removed.len(), 1);
    assert_eq!(result.bytes, 2 * MB);
    assert_eq!(result.skipped.len(), 2);
    assert!(result.skipped.iter().any(|s| s.reason == LINK));
    assert!(shared.exists() && changed.exists() && !good.exists());
    assert!(s.scan(false).iter().all(|i| i.path != shared));
}

#[test]
fn old_jianying_directory_is_checked_recursively() {
    let mut s = Sandbox::new();
    s.app("Other/JianyingPro", "剪映专业版");
    let old = s.file("Other/JianyingPro/Apps/1.0.0/bin/file.exe", 1, 10);
    s.file("Other/JianyingPro/Apps/2.0.0/current.exe", 1, 10);
    let mut engine = s.engine();
    assert_eq!(engine.items.len(), 1);
    assert_eq!(engine.items.values().next().unwrap().tier, Tier::Review);
    fs::hard_link(&old, s.root.join("shared")).unwrap();
    let result = engine
        .execute(
            &mut s.ctx,
            engine.items.keys().cloned().collect(),
            Mode::Permanent,
            || Ok(vec![]),
        )
        .unwrap();
    assert_eq!(result.skipped[0].reason, LINK);
    assert!(old.exists());
}

#[test]
fn link_in_ancestor_cannot_redirect_cleanup() {
    let mut s = Sandbox::new();
    s.file("Local/Foo/Update/setup.exe", 1, 8);
    let mut engine = s.engine();
    let dir = &s.root.join("Local").join("Foo").join("Update");
    let real = s.root.join("real");
    fs::rename(dir, &real).unwrap();
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(dir)
            .arg(&real)
            .output()
            .unwrap()
            .status
            .success()
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, dir).unwrap();
    let result = engine
        .execute(
            &mut s.ctx,
            engine.items.keys().cloned().collect(),
            Mode::Permanent,
            || Ok(vec![]),
        )
        .unwrap();
    assert_eq!(result.skipped[0].reason, LINK);
    assert!(real.join("setup.exe").exists());
    assert!(s.scan(false).is_empty());
}

#[cfg(windows)]
#[test]
fn exclusive_open_and_running_updater_disable_items() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut s = Sandbox::new();
    let file = s.file("Local/Foo/Update/setup.exe", 1, 8);
    let held = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(file)
        .unwrap();
    assert_eq!(tier(&s.scan(false), "setup.exe"), Tier::Locked);
    drop(held);
    s.ctx
        .processes
        .push(norm(&s.root.join("Local/Foo/Updater.exe")));
    assert_eq!(tier(&s.scan(false), "setup.exe"), Tier::Locked);
}

#[test]
fn cancel_discards_partial_results() {
    let s = Sandbox::new();
    s.file("Local/Foo/Update/setup.exe", 1, 8);
    let cancel = AtomicBool::new(false);
    assert!(
        s.ctx
            .scan(false, &cancel, |p| {
                if p.percent >= 55 {
                    cancel.store(true, Ordering::Relaxed)
                }
            })
            .is_err()
    );
}

#[test]
fn late_update_and_unrecognized_id_are_rejected() {
    let mut s = Sandbox::new();
    let file = s.file("Local/Test/Update/setup.exe", 1, 8);
    let mut engine = s.engine();
    let updater = norm(&s.root.join("Local/Test/Update.exe"));
    assert!(
        engine
            .execute(
                &mut s.ctx,
                vec![file.to_string_lossy().into()],
                Mode::Permanent,
                || Ok(vec![])
            )
            .is_err()
    );
    let result = engine
        .execute(
            &mut s.ctx,
            engine.items.keys().cloned().collect(),
            Mode::Permanent,
            || Ok(vec![updater.clone()]),
        )
        .unwrap();
    assert_eq!(result.skipped[0].reason, BUSY);
    assert!(file.exists());
}

#[test]
fn updater_binaries_and_unconfirmed_installations_are_never_selected() {
    let mut s = Sandbox::new();
    s.app("Local/Discord", "Discord");
    for name in [
        "app-1.0.0/Discord.exe",
        "app-1.5.0/Discord.exe",
        "packages/Discord-1.0.0-full.nupkg",
        "Update/AutoUpdater.exe",
        "Update/UpdateService.exe",
    ] {
        s.file(&format!("Local/Discord/{name}"), 11, 20);
    }
    assert!(s.scan(false).is_empty());
}

#[test]
fn file_symlink_cannot_replace_an_install_package() {
    let mut s = Sandbox::new();
    let package = s.file("Local/Test/Update/setup.exe", 1, 8);
    let real = s.file("keep.exe", 1, 8);
    let mut engine = s.engine();
    fs::remove_file(&package).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_file(&real, &package) {
        // On standard accounts exercise both forms of the Windows metadata
        // check even when creating a real file symlink is unavailable.
        use windows_sys::Win32::Storage::FileSystem::*;
        assert_eq!(e.raw_os_error(), Some(1314));
        assert!(platform::linked_attributes(
            FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_REPARSE_POINT
        ));
        assert!(platform::linked_attributes(
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT
        ));
        assert!(!platform::linked_attributes(FILE_ATTRIBUTE_ARCHIVE));
        eprintln!("Symlink creation unavailable for this account");
        return;
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &package).unwrap();
    let result = engine
        .execute(
            &mut s.ctx,
            engine.items.keys().cloned().collect(),
            Mode::Permanent,
            || Ok(vec![]),
        )
        .unwrap();
    assert_eq!(result.skipped[0].reason, LINK);
    assert!(real.exists() && package.is_symlink());
}

#[test]
fn installer_rows_keep_each_known_version_and_only_match_unambiguous_apps() {
    let mut s = Sandbox::new();
    s.app("Elsewhere/AntigravityApp", "Antigravity 2.43.1");
    s.ctx.apps[0].version = normalize("2.43.1");
    s.app("Elsewhere/Cherry", "Cherry Studio");
    s.app("Elsewhere/Orca", "Orca");
    s.app("Elsewhere/CloudMusic", "网易云音乐");
    for path in [
        "Local/antigravity-updater/installer.exe",
        "Local/orca-updater/installer.exe",
        "Local/Netease/CloudMusic/Update/orpheus_install.exe",
        "Local/cherry-studio-updater/pending/Cherry-Studio-1.9.13-x64-setup.exe",
        "Local/relocated/Cherry-Studio-1.9.13-x64-setup.exe",
    ] {
        s.file(path, 11, 10);
    }
    let items = s.scan(true);
    assert_eq!(items.len(), 5);
    for item in items {
        let version = if item.app.starts_with("Antigravity") {
            "2.43.1"
        } else {
            "2.0.0"
        };
        assert_eq!(item.installed_version.as_deref(), Some(version), "{item:?}");
        if label(&item.path).starts_with("Cherry-") {
            assert_eq!(item.package_version.as_deref(), Some("1.9.13"));
            if item.kind == Kind::Download {
                assert_eq!(item.relation, Relation::Older);
                assert_eq!(item.tier, Tier::Review);
            }
        } else {
            assert!(item.package_version.is_none());
        }
    }
    s.app("Other/Cherry", "Cherry Studio");
    assert!(
        s.scan(true)
            .iter()
            .filter(|item| item.kind == Kind::Download)
            .all(|item| item.installed_version.is_none())
    );
}

#[test]
fn product_fields_drop_shell_noise_and_keep_localized_identity() {
    use crate::version::ProductInfo;
    for shell in [
        "Setup",
        "Installer",
        "NSIS",
        "Nullsoft",
        "Inno Setup",
        "Squirrel",
        "Electron",
        "Windows Installer",
        "Bootstrap",
        "安装程序",
        "Nullsoft Scriptable Install System",
    ] {
        let mut info = ProductInfo::default();
        info.fill(|_| Some(format!(" {shell} ")));
        assert!(
            info.product_name.is_none()
                && info.company_name.is_none()
                && info.file_description.is_none()
        );
    }
    let mut info = ProductInfo::default();
    info.fill(|k| {
        Some(
            match k {
                "ProductName" => " 粉笔学生端 ",
                "CompanyName" => "粉笔科技",
                "FileDescription" => "粉笔学生端 Setup",
                "FileVersion" => "2.1.3",
                _ => "0.0.0",
            }
            .into(),
        )
    });
    assert_eq!(info.product_name.as_deref(), Some("粉笔学生端"));
    assert_eq!(info.company_name.as_deref(), Some("粉笔科技"));
    assert_eq!(info.version.as_deref(), Some("2.1.3"));
    let mut s = Sandbox::new();
    s.app("Apps/Client", "粉笔学生端");
    s.ctx.apps[0].publisher = info.company_name.clone();
    let root = s.root.join("Local/fenbi-student-updater");
    let identify = |info: &ProductInfo| {
        let e = Evidence::new("fenbi-student", &root.join("installer.exe"), info);
        s.ctx.identify(&root, &e)
    };
    for _ in 0..2 {
        let (app, state) = identify(&info);
        assert_eq!(state, Installation::Installed);
        assert_eq!(app.unwrap().version, normalize("2.0.0"));
        info.product_name = None;
    }
    info.file_description = None;
    assert_eq!(identify(&info).1, Installation::Uncertain);
}

#[test]
fn fragments_are_limited_to_cold_large_first_layer_files() {
    let mut s = Sandbox::new();
    for (path, size, age) in [
        (
            "Local/kimi-desktop-updater/pending/temp-Kimi-Setup-3.1.3.exe",
            10,
            2,
        ),
        ("Local/App/Update/setup.exe.part", 11, 2),
        ("Local/App/Update/partial.crdownload", 11, 2),
        ("Local/App/Update/patch.partial", 11, 2),
        ("Local/App/Update/tmp-payload", 11, 2),
        ("Local/App/Update/cache.tmp", 11, 2),
        ("Local/App/Update/tiny.part", 9, 2),
        ("Local/App/Update/temp-fresh.exe", 10, 0),
        ("Local/App/Update/fresh.part", 10, 0),
        ("Local/App/AutoUpdater/temp-other.exe", 10, 40),
        ("Local/relocated/temp-user.exe", 10, 40),
    ] {
        s.file(path, size, age);
    }
    let items = s.scan(true);
    assert_eq!(items.len(), 8, "{items:?}");
    assert_eq!(
        items
            .iter()
            .filter(|i| i.tier == Tier::Safe && i.reason == "下载中断残片 · 可安心清理")
            .count(),
        6
    );
    assert_eq!(
        items
            .iter()
            .find(|i| i.app == "kimi-desktop")
            .unwrap()
            .package_version
            .as_deref(),
        Some("3.1.3")
    );
    assert_eq!(tier(&items, "temp-other.exe"), Tier::Review);
    assert_eq!(tier(&items, "temp-user.exe"), Tier::Review);
    s.ctx
        .processes
        .push(norm(&s.root.join("Local/App/Update.exe")));
    assert_eq!(tier(&s.scan(false), "setup.exe.part"), Tier::Locked);
}

#[test]
fn abandoned_packages_require_missing_installation_across_all_sources() {
    let mut s = Sandbox::new();
    s.file(
        "Local/edge-drop-updater/pending/Edge-Drop-Setup-0.3.0.exe",
        12,
        31,
    );
    s.file("Local/stone-exam-ui-updater/installer.exe", 12, 120);
    s.file("Local/Other/Update/Setup-4.1.exe", 12, 29);
    let items = s.scan(false);
    assert_eq!(items.len(), 3);
    assert_eq!(items.iter().filter(|i| i.tier == Tier::Safe).count(), 2);
    assert!(items.iter().any(|i| i.reason.ends_with("闲置 31 天")));
    assert!(items.iter().any(|i| i.reason.ends_with("闲置 4 个月")));
    assert_eq!(tier(&items, "Setup-4.1.exe"), Tier::Review);
    let mut engine = s.engine();
    let id = engine
        .items
        .values()
        .find(|i| i.app == "edge-drop")
        .unwrap()
        .id
        .clone();
    let target = s.file("Apps/Example/client.exe", 1, 90);
    identity::add_links(
        &s.ctx.folders,
        &mut s.ctx.hints,
        vec![("Edge Drop".into(), target)],
    );
    let check = |s: &Sandbox| {
        let item = s
            .scan(false)
            .into_iter()
            .find(|i| label(&i.path).starts_with("Edge-"))
            .unwrap();
        assert_eq!(item.installation, Installation::Installed);
        assert_eq!(item.tier, Tier::Review);
        assert!(!item.reason.contains("已卸载"));
    };
    check(&s);
    let result = engine
        .execute(&mut s.ctx, vec![id], Mode::Permanent, || Ok(vec![]))
        .unwrap();
    assert_eq!(result.skipped.len(), 1);
    s.ctx.hints.clear();
    s.file("Local/Programs/Edge Drop/client.exe", 1, 5);
    assert!(identity::programs(&s.ctx.folders, &mut s.ctx.hints));
    check(&s);
    s.ctx.hints.clear();
    s.ctx.index_complete = false;
    assert_eq!(
        tier(&s.scan(false), "Edge-Drop-Setup-0.3.0.exe"),
        Tier::Review
    );
    s.ctx.index_complete = true;
    s.app("Elsewhere/Client", "Edge Drop");
    s.ctx.apps[0].version = None;
    check(&s);
}

#[test]
fn root_caches_and_pending_packages_have_distinct_cooldowns() {
    let mut s = Sandbox::new();
    for (name, age) in [("early", 6), ("cold", 8), ("long", 40)] {
        s.file(&format!("Local/{name}-updater/installer.exe"), 1, age);
        s.file(
            &format!("Local/{name}-updater/pending/installer.exe"),
            1,
            age,
        );
    }
    s.app("Elsewhere/Other", "Edge Drop");
    s.file(
        "Local/slug-updater/pending/Edge-Drop-Setup-2.1.0.exe",
        11,
        3,
    );
    let items = s.scan(false);
    let find = |app: &str, pending: bool| {
        items
            .iter()
            .find(|i| i.app == app && i.path.ends_with("pending/installer.exe") == pending)
            .unwrap()
    };
    assert_eq!(find("early", false).tier, Tier::Review);
    assert_eq!(find("cold", false).tier, Tier::Safe);
    assert_eq!(
        find("cold", false).reason,
        "更新完成后的留底缓存（闲置 8 天）"
    );
    assert_eq!(
        find("cold", true).reason,
        "已闲置 8 天 · 独立安装包，删除不影响软件使用"
    );
    assert_eq!(find("long", true).tier, Tier::Safe);
    assert_eq!(
        find("early", true).reason,
        "近期下载，可能尚未安装，删除后该软件可能重新下载"
    );
    assert_eq!(
        items
            .iter()
            .filter(|i| i.reason.contains("可能尚未安装"))
            .count(),
        2
    );
    assert_eq!(find("Edge Drop", false).relation, Relation::Newer);
}

#[test]
fn exact_thresholds_are_protected() {
    use Installation::Missing;
    let day = 86400;
    assert!(!scan::cold_fragment(day, 10 * MB));
    assert!(scan::cold_fragment(day + 1, 10 * MB));
    let package = |path: &str, seconds| {
        scan::classify(
            Kind::Package,
            Path::new(path),
            Relation::Unknown,
            Missing,
            seconds,
            true,
        )
        .0
    };
    assert_eq!(package("a-updater/installer.exe", 7 * day), Tier::Review);
    assert_eq!(package("a-updater/installer.exe", 7 * day + 1), Tier::Safe);
    assert_eq!(package("pending/installer.exe", 30 * day), Tier::Review);
    assert_eq!(package("pending/installer.exe", 30 * day + 1), Tier::Safe);
}

#[cfg(windows)]
#[test]
fn installer_resources_supply_identity_version_and_icon_without_running_it() {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::*;
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }
    // Build a minimal VERSIONINFO tree with a Simplified Chinese translation.
    fn block(name: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0, 0];
        b.extend(((value.len() / if text { 2 } else { 1 }) as u16).to_le_bytes());
        b.extend((text as u16).to_le_bytes());
        b.extend(wide(name));
        for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
            b.resize(b.len().next_multiple_of(4), 0);
            b.extend(part);
        }
        let len = b.len() as u16;
        b[..2].copy_from_slice(&len.to_le_bytes());
        b
    }
    let table = block(
        "080404B0",
        true,
        &[],
        &[
            block("ProductName", true, &wide("粉笔学生端"), &[]),
            block("CompanyName", true, &wide("粉笔科技"), &[]),
            block("FileDescription", true, &wide("NSIS"), &[]),
            block("ProductVersion", true, &wide("1.2.3"), &[]),
        ],
    );
    let mut fixed = [0u8; 52];
    fixed[..4].copy_from_slice(&0xfeef04bdu32.to_le_bytes());
    let version = block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            block("StringFileInfo", true, &[], &[table]),
            block(
                "VarFileInfo",
                true,
                &[],
                &[block("Translation", false, &[4, 8, 176, 4], &[])],
            ),
        ],
    );
    let mut s = Sandbox::new();
    let file = s.file("Local/fenbi-student-updater/installer.exe", 0, 0);
    fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
    let path: Vec<_> = file.as_os_str().encode_wide().chain([0]).collect();
    let ico = include_bytes!("../../../../src-tauri/icons/icon.ico");
    let len = u32::from_le_bytes(ico[14..18].try_into().unwrap()) as usize;
    let offset = u32::from_le_bytes(ico[18..22].try_into().unwrap()) as usize;
    let mut group = vec![0, 0, 1, 0, 1, 0];
    group.extend(&ico[6..18]);
    group.extend([1, 0]);
    // Replace resources on the disposable copy only.
    unsafe {
        let handle = BeginUpdateResourceW(path.as_ptr(), 1);
        assert!(!handle.is_null());
        for (kind, data) in [
            (16, version.as_slice()),
            (3, &ico[offset..offset + len]),
            (14, group.as_slice()),
        ] {
            assert_ne!(
                UpdateResourceW(
                    handle,
                    kind as *const u16,
                    std::ptr::without_provenance(1),
                    0x0804,
                    data.as_ptr().cast(),
                    data.len() as u32
                ),
                0
            );
        }
        assert_ne!(EndUpdateResourceW(handle, 0), 0);
    }
    let item = s.scan(false).pop().unwrap();
    assert_eq!(item.app, "粉笔学生端");
    assert_eq!(item.company_name.as_deref(), Some("粉笔科技"));
    assert_eq!(item.file_description, None);
    assert_eq!(item.package_version.as_deref(), Some("1.2.3"));
    assert!(
        item.icon
            .as_deref()
            .is_some_and(|s| s.starts_with("data:image/png;base64,"))
    );
    s.app("Elsewhere/Student", "粉笔学生端");
    let item = s.scan(false).pop().unwrap();
    assert_eq!(item.installation, Installation::Installed);
    assert_eq!(item.installed_version.as_deref(), Some("2.0.0"));
    assert_eq!(item.relation, Relation::Older);
}
