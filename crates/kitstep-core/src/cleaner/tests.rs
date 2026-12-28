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
                processes: vec![],
                ignored: HashSet::new(),
            },
        }
    }
    fn app(&mut self, path: &str, name: &str) {
        self.ctx.apps.push(App {
            root: self.root.join(path),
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
    for name in ["setup-1.9.9.exe", "setup-2.0.0.exe", "old.exe"] {
        assert_eq!(tier(&items, name), Tier::Safe);
    }
    for name in ["orca-2.1.0.exe", "setup-2.0.0.1.exe", "installer.exe"] {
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
    assert_eq!(tier(&items, "old.exe"), Tier::Safe);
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
