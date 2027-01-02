#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod window_layout;
#[cfg(target_os = "windows")]
mod window_theme;

use anyhow::{Result, ensure};
use kitstep_core::{
    InstallMode, ai,
    cleaner::{Cleaner, Ignored, Item, Mode, Receipt},
    desktop::{Binding, Bootstrap, Desktop, Details, Progress, Response, Row, ScanResult, Target},
    scanner,
    source::Quota,
    storage::{AppPaths, Settings},
    updater::{
        self,
        cache::{self, CacheStatus, CleanResult},
        rollback::{self, RollbackResult},
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

type Ipc<T> = std::result::Result<T, String>;
type UpdateLock = tokio::sync::Mutex<()>;

#[derive(Default)]
struct RollbackActive(std::sync::atomic::AtomicBool);
struct RollbackGuard<'a>(&'a RollbackActive);
impl RollbackActive {
    fn begin(&self) -> RollbackGuard<'_> {
        self.0.store(true, std::sync::atomic::Ordering::Release);
        RollbackGuard(self)
    }
}
impl Drop for RollbackGuard<'_> {
    fn drop(&mut self) {
        self.0.0.store(false, std::sync::atomic::Ordering::Release);
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "stage")]
enum CloseReason {
    Download(updater::DownloadInfo),
    Installing,
    Rollback,
}
fn close_reason(active: Option<updater::DownloadInfo>, rollback: bool) -> CloseReason {
    match active {
        Some(info) => CloseReason::Download(info),
        None if rollback => CloseReason::Rollback,
        None => CloseReason::Installing,
    }
}

#[derive(Default)]
struct Cleanup {
    engine: std::sync::Mutex<Cleaner>,
    scanning: std::sync::atomic::AtomicBool,
    cancel: std::sync::atomic::AtomicBool,
}
impl Cleanup {
    fn engine(&self) -> Result<std::sync::MutexGuard<'_, Cleaner>> {
        self.engine
            .try_lock()
            .map_err(|_| anyhow::anyhow!("正在检查或清理文件，请稍候"))
    }
}

#[tauri::command]
fn cancel_cleaner_scan(state: State<'_, Cleanup>) {
    state
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
fn set_window_theme(
    window: tauri::WebviewWindow,
    theme: tauri::Theme,
    system: bool,
) -> tauri::Theme {
    #[cfg(target_os = "windows")]
    {
        window_theme::apply(&window, (!system).then_some(theme), theme)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, system);
        theme
    }
}

async fn execute(d: Desktop, app: AppHandle, targets: Vec<Target>) -> Result<Vec<Progress>> {
    let lock = app.state::<UpdateLock>();
    let _guard = lock
        .try_lock()
        .map_err(|_| anyhow::anyhow!("更新任务正在运行"))?;
    d.update(targets, |event| {
        let _ = app.emit("kitstep://update-progress", event);
    })
    .await
}

// The core combines network futures with synchronous Windows, archive and SQLite
// operations. Keep both off the WebView thread and the async runtime workers.
async fn background<T: Send + 'static>(
    job: impl Future<Output = Result<T>> + Send + 'static,
) -> Ipc<T> {
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || handle.block_on(job))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

macro_rules! command {
    ($name:ident($state:ident $(,$arg:ident:$ty:ty)*) -> $out:ty $body:block) => {
        #[tauri::command]
        async fn $name(state:State<'_,Desktop>,$($arg:$ty),*)->Ipc<$out>{
            let $state=state.inner().clone();
            background(async move $body).await
        }
    };
}

#[derive(Default)]
struct AiJobs(
    std::sync::Mutex<std::collections::HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
);

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum AiRequest {
    Cleaner { cleaner_id: String },
    Other(ai::Input),
}

fn ai_inputs(app: &AppHandle, requests: Vec<AiRequest>) -> Result<Vec<ai::Input>> {
    requests
        .into_iter()
        .map(|r| match r {
            AiRequest::Cleaner { cleaner_id } => {
                app.state::<Cleanup>().engine()?.ai_input(&cleaner_id)
            }
            AiRequest::Other(input) => Ok(input),
        })
        .collect()
}

command!(ai_status(d)->ai::Status{ai::status(&d)});
command!(ai_save(d,config:ai::Config,key:String)->ai::Status{ai::save(&d,config,key)});
command!(ai_list_models(d,base_url:String,key:String)->Vec<String>{ai::list_models(&d,base_url,key).await});
command!(ai_test(d,config:ai::Config,key:String)->u128{ai::test(&d,config,key).await});
command!(ai_clear_key(d)->ai::Status{d.secrets.delete_ai_key()?;ai::status(&d)});
command!(ai_clear_cache(d)->ai::Status{d.store.clear_ai_cache()?;ai::status(&d)});
command!(ai_cached(d,app:AppHandle,requests:Vec<AiRequest>)->Vec<ai::Outcome>{ai::cached(&d.store,&ai_inputs(&app,requests)?)});
#[tauri::command]
async fn ai_cancel(jobs: State<'_, AiJobs>, job: String) -> Ipc<()> {
    if let Some(token) = jobs.0.lock().unwrap().get(&job) {
        token.store(true, std::sync::atomic::Ordering::Release);
    }
    Ok(())
}

#[tauri::command]
async fn ai_run(
    state: State<'_, Desktop>,
    app: AppHandle,
    requests: Vec<AiRequest>,
    job: String,
    force: bool,
) -> Ipc<Vec<ai::Outcome>> {
    let d = state.inner().clone();
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let jobs = app.state::<AiJobs>();
    {
        let mut active = jobs.0.lock().unwrap();
        if active.contains_key(&job) {
            return Err("任务正在运行".into());
        }
        active.insert(job.clone(), cancel.clone());
    }
    let window = app.clone();
    let id = job.clone();
    let result = background(async move {
        let inputs = ai_inputs(&window, requests)?;
        ai::run(&d, &inputs, force, &cancel, |progress| {
            let _ = window.emit("kitstep://ai-progress", (&id, progress));
        })
        .await
    })
    .await;
    jobs.0.lock().unwrap().remove(&job);
    result
}

command!(get_bootstrap_state(d)->Bootstrap{d.bootstrap().await});
// A scan owns a private result set. Publish it only on success, without
// holding any shared lock during registry access or disk traversal.
command!(scan_cleaner(d,app:AppHandle,downloads:bool)->Vec<Item>{
    use std::sync::atomic::Ordering;
    let state=app.state::<Cleanup>();
    ensure!(!state.scanning.swap(true,Ordering::AcqRel),"正在扫描，请稍候");
    struct Reset<'a>(&'a std::sync::atomic::AtomicBool);
    impl Drop for Reset<'_> {fn drop(&mut self){self.0.store(false,Ordering::Release);}}
    let _reset=Reset(&state.scanning);
    state.cancel.store(false,Ordering::Relaxed);
    *state.engine()?=Cleaner::default();
    let mut engine=Cleaner::default();
    let rows=engine.scan(&d.paths,&d.store,downloads,&state.cancel,|event|{
        let _=app.emit("kitstep://cleaner-progress",event);
    })?;
    *state.engine()?=engine;
    Ok(rows)
});
command!(cleaner_ignored(d)->Vec<Ignored>{d.store.cleaner_ignored()});
command!(ignore_cleaner(d,app:AppHandle,id:String)->(){app.state::<Cleanup>().engine()?.ignore(&d.store,&id)});
command!(restore_cleaner(d,path:String)->(){d.store.restore_cleaner(&path)});
command!(reveal_cleaner(_d,app:AppHandle,id:String)->(){app.state::<Cleanup>().engine()?.reveal(&id)});
command!(open_recycle_bin(_d)->(){
    std::process::Command::new("explorer.exe").arg("shell:RecycleBinFolder").spawn()?;
    Ok(())
});
command!(clean_selected(d,app:AppHandle,ids:Vec<String>,mode:Mode,confirmed:bool)->Receipt{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    app.state::<Cleanup>().engine()?.clean(&d.paths,&d.store,ids,mode,confirmed)
});
command!(list_managed_apps(d)->Vec<Row>{d.list().await});
command!(get_app_detail(d,id:String)->Details{d.detail(&id).await});
command!(scan_local_apps(d)->ScanResult{d.scan().await});
command!(watch_missing_app(d,id:String)->(){d.watch_missing(&id)});
command!(rebind_npm(d,id:String,dir:PathBuf)->(){d.rebind_npm(&id,dir)});
command!(set_public_web(d,repositories:Vec<String>,enabled:bool)->(){d.set_public_web(repositories,enabled)});
command!(verify_apps(d,ids:Vec<String>)->(){d.store.verify(&ids)});
command!(detect_installation(_d,path:PathBuf)->(PathBuf,InstallMode){Ok(scanner::selected(&path,None)?)});
command!(add_manual_app(d,binding:Binding)->String{d.save(None,binding).await});
command!(subscribe_release(d,url:String,notes:String)->String{d.subscribe(&url,notes)});
command!(mark_watch_seen(d,id:String)->(){d.store.mark_watch_seen(&id)});
command!(inspect_github_install(d,url:String)->kitstep_core::github_install::GitHubInstallPreview{d.inspect_github_install(&url).await});
command!(install_from_github_release(d,app:AppHandle,request:kitstep_core::github_install::InstallRequest)->kitstep_core::github_install::InstallResult{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    d.install_from_github_release(request,&|event|{
        let _=app.emit("kitstep://install-progress",event);
    }).await
});
command!(update_app_config(d,id:String,binding:Binding)->String{d.save(Some(id),binding).await});
command!(remove_managed_app(d,id:String)->bool{d.store.cancel_install(&d.paths, &id)?; d.store.remove(&id)});
command!(ignore_app(d,path:String)->(){d.ignore(path)});
command!(unignore_app(d,path:String)->(){d.store.set_ignored(&path,false)});
command!(review_packages(d,ids:Vec<String>)->Response<Row>{d.review_packages(ids).await});
command!(check_updates(d,force:Option<bool>)->Response<Row>{d.check(None,force.unwrap_or_default()).await});
command!(check_app_update(d,id:String,force:Option<bool>)->Response<Row>{d.check(Some(id),force.unwrap_or_default()).await});
command!(get_app_icon(d,id:String)->Option<String>{Ok(kitstep_core::icons::get(&d,&d.get(&id)?).await)});
command!(check_self_update(d)->updater::self_update::SelfUpdate{d.check_self_update().await});
command!(install_self_update(d,app:AppHandle,version:String)->(){
 let lock=app.state::<UpdateLock>();
 let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
 let installer=d.self_installer(&version).await?;
 let mut command=std::process::Command::new(installer);
 #[cfg(windows)] {
 use std::os::windows::process::CommandExt;
 command.creation_flags(0x00000008 | 0x00000200);
 }
 use std::process::Stdio;
 command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
 app.exit(0);
 Ok(())
});
command!(control_download(d,app:AppHandle,transfer:String,action:updater::DownloadAction)->u64{
    let bytes=d.store.control_download(&transfer,action).await?;
    if action==updater::DownloadAction::Close {
        // The job has retired its files and stopped the remaining batch. Wait
        // for the owning command to release the update lock before exiting.
        let lock=app.state::<UpdateLock>();
        let _guard=lock.lock().await;
        app.exit(0);
    }
    Ok(bytes)
});
command!(resolve_install(d,app:AppHandle,id:String,mode:Option<kitstep_core::storage::InstallerExecutionMode>)->Progress{
    let lock = app.state::<UpdateLock>();
    let _guard = lock.try_lock().map_err(|_| anyhow::anyhow!("更新任务正在运行"))?;
    d.resolve_install(id, mode, |event| {
        let _ = app.emit("kitstep://update-progress", event);
    }).await
});
command!(start_update(d,app:AppHandle,target:Target)->Vec<Progress>{execute(d,app,vec![target]).await});
command!(start_batch_update(d,app:AppHandle,targets:Vec<Target>)->Vec<Progress>{execute(d,app,targets).await});
command!(start_rollback(d,app:AppHandle,id:String,generation:String,confirmation:Option<String>)->RollbackResult{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    let rollback=app.state::<RollbackActive>();
    let _rollback=rollback.begin();
    let target = d.get(&id)?;
    let client = if matches!(target.mode, InstallMode::SystemInstaller | InstallMode::UserInstaller)
        && confirmation.is_none() { Some(d.github()?) } else { None };
    updater::Engine::new(&d.paths,&d.store,&updater::NativeLauncher)?
        .rollback(&target,&generation,confirmation.as_deref(),client.as_ref(),&|event| {
            let _=app.emit("kitstep://rollback-progress",Progress{id:id.clone(),event});
        }).await
});
command!(rollback_usage(d)->rollback::Usage{rollback::usage(&d.store)});
command!(clear_rollback_backups(d)->(){
    rollback::cleanup(&d.paths,&d.store,true)
});
command!(get_settings(d)->Settings{d.store.settings()});
command!(save_settings(d,settings:Settings)->(){d.store.set_settings(&settings)});
command!(save_github_token(d,token:String)->(){d.save_pat_token(&token)});
command!(clear_github_token(d)->(){d.clear_github_auth()});
command!(github_oauth_available(_d)->bool{Ok(kitstep_core::oauth::client_id().is_some())});
command!(start_github_device_flow(d)->kitstep_core::oauth::DeviceCode{d.start_github_device_flow().await});
command!(poll_github_device_flow(d,device_code:String,interval:u64)->kitstep_core::oauth::PollResult{d.poll_github_device_flow(&device_code,interval).await});
command!(test_github_connection(d)->Quota{d.github()?.test_connection().await.map_err(anyhow::Error::msg)});
command!(github_quota(d)->Quota{Ok(d.github()?.quota())});
command!(get_download_cache_status(d)->CacheStatus{cache::status(&d.paths,&d.store)});
command!(save_download_cache_settings(d,dir:Option<String>,auto_clean:bool)->CacheStatus{cache::save(&d.paths,&d.store,dir,auto_clean)});
command!(clean_download_cache_now(d)->CleanResult{cache::clean(&d.paths,&d.store)});
command!(open_download_cache_dir(d,app:AppHandle)->(){
    let path=cache::open_dir(&d.paths,&d.store)?;
    app.opener().open_path(path.to_string_lossy().into_owned(),None::<&str>)?;
    Ok(())
});
command!(inspect_npm_package(d,input:String)->kitstep_core::npm::NpmInspectPreview{d.inspect_npm(&input).await});
command!(add_npm_package(d,app:AppHandle,input:String,manager:Option<String>,watch_only:bool)->String{
    d.add_npm_package(&input,manager,watch_only,&|line|{
        let _=app.emit("kitstep://npm-log",kitstep_core::npm::NpmLogEvent{id:"__add__".into(),line});
    }).await
});
command!(upgrade_npm_cli(d,app:AppHandle,id:String,target_version:String)->kitstep_core::npm::NpmUpgradeResult{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    let log_id=id.clone();
    d.upgrade_npm(&id,&target_version,&|line|{
        let _=app.emit("kitstep://npm-log",kitstep_core::npm::NpmLogEvent{id:log_id.clone(),line});
    }).await
});
command!(rollback_npm_cli(d,app:AppHandle,id:String,generation:String)->String{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    let rollback=app.state::<RollbackActive>();
    let _rollback=rollback.begin();
    let log_id=id.clone();
    d.rollback_npm(&id,&generation,&|line|{
        let _=app.emit("kitstep://npm-log",kitstep_core::npm::NpmLogEvent{id:log_id.clone(),line});
    }).await
});
command!(cli_env_status(_d)->Vec<kitstep_core::npm::CliEnvItem>{Ok(kitstep_core::npm::env_status().await)});
command!(list_skill_presets(d)->Vec<kitstep_core::skills::SkillPresetDir>{Ok(kitstep_core::skills::preset_dirs(&d.store.settings()?))});
command!(scan_skills(d)->kitstep_core::skills::SkillScanResult{kitstep_core::skills::scan_and_persist(&d.store)});
command!(remove_missing_skill(d,id:String)->(){d.store.remove_missing_skill(&id)});
command!(list_skills(d)->Vec<kitstep_core::skills::SkillView>{kitstep_core::skills::list_views(&d.store)});
command!(check_skills(d)->Vec<kitstep_core::skills::SkillView>{
    let client=d.github()?;
    kitstep_core::skills::check_all(&d.store,&client).await
});
command!(check_skill(d,id:String)->kitstep_core::skills::SkillCheckRecord{
    let client=d.github()?;
    kitstep_core::skills::check_skill(&d.store,&client,&id).await
});
command!(update_skill(d,app:AppHandle,id:String,force_with_backup:bool)->kitstep_core::skills::SkillUpdateResult{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    kitstep_core::skills::update_skill(&d.paths,&d.store,&id,force_with_backup).await
});
command!(update_all_safe_skills(d,app:AppHandle)->Vec<kitstep_core::skills::SkillUpdateResult>{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    kitstep_core::skills::update_all_safe(&d.paths,&d.store).await
});
command!(skip_skill_update(d,id:String,remote_ref:String)->kitstep_core::skills::SkillView{
    kitstep_core::skills::skip_update(&d.store,&id,&remote_ref)
});
command!(bind_skill_github(d,id:String,url:String)->kitstep_core::skills::SkillView{
    kitstep_core::skills::bind_github_source(&d.store,&id,&url)
});
command!(rollback_skill(d,app:AppHandle,id:String,generation:String)->kitstep_core::skills::SkillView{
    let lock=app.state::<UpdateLock>();
    let _guard=lock.try_lock().map_err(|_|anyhow::anyhow!("更新任务正在运行"))?;
    let rollback=app.state::<RollbackActive>();
    let _rollback=rollback.begin();
    kitstep_core::skills::rollback_skill(&d.store,&id,&generation)
});
command!(export_config_file(d,path:PathBuf)->(){
    json_file(&path)?;
    fs::write(path,d.store.export()?)?;
    Ok(())
});
command!(import_config_file(d,path:PathBuf)->(){
    json_file(&path)?;
    ensure!(fs::metadata(&path)?.len()<16*1024*1024,"配置文件过大");
    d.store.import(&fs::read_to_string(path)?)
});
command!(open_path_in_explorer(d,app:AppHandle,location:String,id:Option<String>)->(){
    let dir=match location.as_str(){
        "logs"=>d.paths.logs,
        "data"=>d.paths.database.parent().unwrap().to_path_buf(),
        "install"=>d.get(&id.unwrap_or_default())?.install_path,
        "skill"=>kitstep_core::skills::strip_verbatim_prefix(
            &d.store
                .skill(&id.unwrap_or_default())?
                .ok_or_else(|| anyhow::anyhow!("找不到该技能，请重新扫描"))?
                .canonical_path,
        ),
        "rollback"=>rollback::installer_dir(&d.store,&id.unwrap_or_default())?,
        _=>anyhow::bail!("目录无效"),
    };
    ensure!(dir.is_absolute() && dir.is_dir(),"目录不存在");
    app.opener().open_path(dir.to_string_lossy().into_owned(),None::<&str>)?;
    Ok(())
});
fn json_file(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("json"))
            && !path.is_symlink(),
        "请选择本地 JSON 文件"
    );
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(UpdateLock::default())
        .manage(RollbackActive::default())
        .manage(Cleanup::default())
        .manage(AiJobs::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.state::<UpdateLock>().try_lock().is_err()
            {
                // Do not exit midway through a backup, install or rollback.
                api.prevent_close();
                let active = window.state::<Desktop>().store.current_download();
                let rollback = window
                    .state::<RollbackActive>()
                    .0
                    .load(std::sync::atomic::Ordering::Acquire);
                let _ = window.emit("kitstep://busy", close_reason(active, rollback));
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            #[cfg(windows)]
            let secrets = Arc::new(kitstep_core::storage::WindowsSecrets);
            #[cfg(not(windows))]
            let secrets = Arc::new(kitstep_core::storage::MemorySecrets::default());
            let paths = AppPaths::standard()?;
            let d = Desktop::new(paths, secrets)?;
            let paths = d.paths.clone();
            let webview = paths.webview.clone();
            let store = d.store.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = updater::sweep(&paths, &store) {
                    eprintln!("Startup cleanup deferred: {e}");
                }
            });
            app.manage(d);
            let builder =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                    .data_directory(webview);
            #[cfg(target_os = "windows")]
            let builder = builder.visible(false).on_page_load(|window, payload| {
                if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                    window_theme::show_on_startup(window);
                }
            });
            let window = builder.build()?;
            if let Some(icon) = app.default_window_icon() {
                window.set_icon(icon.clone())?;
            }
            #[cfg(windows)]
            if let Err(error) = window_layout::place(&window, &app.config().app.windows[0]) {
                eprintln!("Using configured window bounds: {error}");
            }
            #[cfg(windows)]
            if let Err(error) = window_layout::install_icons(&window) {
                eprintln!("Using default window icon: {error}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ai_status,
            ai_save,
            ai_test,
            ai_list_models,
            ai_clear_key,
            ai_clear_cache,
            ai_cached,
            ai_run,
            ai_cancel,
            set_window_theme,
            scan_cleaner,
            cancel_cleaner_scan,
            cleaner_ignored,
            ignore_cleaner,
            restore_cleaner,
            reveal_cleaner,
            open_recycle_bin,
            clean_selected,
            get_bootstrap_state,
            list_managed_apps,
            get_app_detail,
            scan_local_apps,
            watch_missing_app,
            rebind_npm,
            set_public_web,
            verify_apps,
            detect_installation,
            add_manual_app,
            subscribe_release,
            mark_watch_seen,
            inspect_github_install,
            install_from_github_release,
            update_app_config,
            remove_managed_app,
            ignore_app,
            unignore_app,
            review_packages,
            check_updates,
            check_app_update,
            get_app_icon,
            check_self_update,
            install_self_update,
            control_download,
            resolve_install,
            start_update,
            start_batch_update,
            start_rollback,
            rollback_usage,
            clear_rollback_backups,
            get_settings,
            save_settings,
            save_github_token,
            clear_github_token,
            github_oauth_available,
            start_github_device_flow,
            poll_github_device_flow,
            test_github_connection,
            github_quota,
            export_config_file,
            import_config_file,
            open_path_in_explorer,
            get_download_cache_status,
            save_download_cache_settings,
            clean_download_cache_now,
            open_download_cache_dir,
            inspect_npm_package,
            add_npm_package,
            upgrade_npm_cli,
            rollback_npm_cli,
            cli_env_status,
            list_skill_presets,
            scan_skills,
            remove_missing_skill,
            list_skills,
            check_skills,
            check_skill,
            update_skill,
            update_all_safe_skills,
            skip_skill_update,
            bind_skill_github,
            rollback_skill
        ])
        .run(tauri::generate_context!())
        .expect("KitStep startup failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_requests_follow_the_interruptible_phase() {
        let info = updater::DownloadInfo {
            transfer: "test".into(),
            name: "Demo".into(),
            downloaded_bytes: 10,
        };
        for rollback in [true, false] {
            let payload = serde_json::to_value(close_reason(Some(info.clone()), rollback)).unwrap();
            assert_eq!(payload["stage"], "Download");
            assert_eq!(payload["downloaded_bytes"], 10);
        }
        assert!(matches!(close_reason(None, true), CloseReason::Rollback));
        assert!(matches!(close_reason(None, false), CloseReason::Installing));
    }

    #[test]
    fn transfer_only_json() {
        let path = std::env::temp_dir();
        assert!(json_file(&path.join("kitstep.JSON")).is_ok());
        assert!(json_file(&path.join("kitstep.exe")).is_err());
        assert!(json_file(Path::new("relative.json")).is_err());
    }

    #[tokio::test]
    async fn background_executes_off_calling_thread_and_formats_errors() {
        let ok = background(async { Ok::<_, anyhow::Error>(42usize) }).await;
        assert_eq!(ok.unwrap(), 42);
        let err = background(async { anyhow::bail!("boom") as Result<()> }).await;
        assert_eq!(err.unwrap_err(), "boom");
    }
}
