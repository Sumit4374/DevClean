use crate::{
    cleanup::{CleanupPlanStatus, PlanRequest, PlanState, PlanView, Planner},
    model::*,
    policy, scanner,
    session::{Sessions, Update},
    storage::{ConfigChange, History, Page, PageRequest, PolicyKind, Store},
};
use gio::prelude::{AppInfoExt, FileExt};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

type Result<T> = std::result::Result<T, String>;
#[derive(Clone)]
pub(crate) struct App {
    db: Arc<Mutex<Store>>,
    active: Arc<Mutex<Sessions>>,
    planner: Arc<Planner>,
    discovery: Arc<Mutex<Option<crate::environment::Discovery>>>,
    models: Arc<Mutex<Option<crate::environment::Discovery>>>,
    pub(crate) inventory: Arc<Mutex<crate::containers::desktop::Jobs>>,
}
impl App {
    fn change(&self, generation: i64, change: ConfigChange) -> Result<Config> {
        let active = self.active.lock().unwrap();
        if active.active() {
            return Err("Wait for the scan to finish".into());
        }
        let config = self.db.lock().unwrap().update_config(generation, change)?;
        Ok(check_approvals(config))
    }
    async fn query<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || f(&db.lock().unwrap()))
            .await
            .map_err(|e| e.to_string())?
    }
}
#[tauri::command]
async fn create_cleanup_plan(
    app: tauri::AppHandle,
    state: State<'_, App>,
    request: PlanRequest,
) -> Result<PlanView> {
    request.validate()?;
    let db = state.db.clone();
    let planner = state.planner.clone();
    tokio::task::spawn_blocking(move || {
        planner.create(&db, request, |progress| {
            if let Err(error) = app.emit("cleanup-plan-progress", progress) {
                tracing::warn!(%error,"Could not deliver plan progress")
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn get_cleanup_plan(state: State<'_, App>, id: String) -> Result<PlanView> {
    let db = state.db.clone();
    let planner = state.planner.clone();
    tokio::task::spawn_blocking(move || planner.get(&db, &id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cleanup_plan_status(state: State<'_, App>, id: String) -> Result<PlanState> {
    let db = state.db.clone();
    let planner = state.planner.clone();
    tokio::task::spawn_blocking(move || planner.status(&db, &id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cancel_cleanup_plan(state: State<'_, App>, id: String) -> Result<CleanupPlanStatus> {
    let db = state.db.clone();
    let planner = state.planner.clone();
    tokio::task::spawn_blocking(move || planner.cancel(&db, &id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn configuration(state: State<'_, App>) -> Result<Config> {
    state.query(|db| db.config().map(check_approvals)).await
}
#[tauri::command]
async fn snapshot(state: State<'_, App>, scan: Option<i64>) -> Result<Option<Summary>> {
    state.query(move |db| db.summary(scan)).await
}
#[tauri::command]
async fn compare_cleanup(
    state: State<'_, App>,
    request: PlanRequest,
    current_scan: i64,
) -> Result<crate::cleanup::Comparison> {
    state
        .query(move |db| db.compare_cleanup(request, current_scan))
        .await
}
#[tauri::command]
async fn open_candidate(state: State<'_, App>, plan_id: String, candidate_id: usize) -> Result<()> {
    let db = state.db.clone();
    let planner = state.planner.clone();
    tokio::task::spawn_blocking(move || {
        let path = planner.location(&db, &plan_id, candidate_id)?;
        let manager = gio::AppInfo::default_for_type("inode/directory", false)
            .ok_or("No default file manager is configured.")?;
        manager
            .launch(&[gio::File::for_path(path)], gio::AppLaunchContext::NONE)
            .map_err(|e| format!("Could not open the folder: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cleanup_history(state: State<'_, App>) -> Result<Vec<crate::cleanup::CleanupOperation>> {
    state.query(Store::cleanup_history).await
}
#[tauri::command]
async fn history(state: State<'_, App>) -> Result<Vec<History>> {
    state.query(Store::history).await
}
#[tauri::command]
async fn children(
    state: State<'_, App>,
    scan: i64,
    parent: Option<usize>,
    request: PageRequest,
) -> Result<Page> {
    state
        .query(move |db| db.children(scan, parent, &request))
        .await
}
#[tauri::command]
async fn search_nodes(state: State<'_, App>, scan: i64, query: String) -> Result<Vec<Node>> {
    state.query(move |db| db.search(scan, &query)).await
}
#[tauri::command]
async fn ancestors(state: State<'_, App>, scan: i64, id: usize) -> Result<Vec<Node>> {
    state.query(move |db| db.ancestors(scan, id)).await
}
#[tauri::command]
async fn discover_environments(state: State<'_, App>) -> Result<crate::environment::Discovery> {
    let cache = state.discovery.clone();
    let config = state.query(Store::config).await?;
    tokio::task::spawn_blocking(move || {
        let mut latest = cache.lock().unwrap();
        *latest = None;
        let report = crate::environment::discover_local(&config)?;
        *latest = Some(report.clone());
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn discover_models(state: State<'_, App>) -> Result<crate::environment::Discovery> {
    let cache = state.models.clone();
    let config = state.query(Store::config).await?;
    tokio::task::spawn_blocking(move || {
        let mut latest = cache.lock().unwrap();
        *latest = None;
        let report = crate::models::discover_local(&config)?;
        *latest = Some(report.clone());
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn choose_model_directory(
    app: tauri::AppHandle,
    state: State<'_, App>,
    generation: i64,
    lm_studio: bool,
) -> Result<Config> {
    let chosen = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Select a local model directory")
            .set_can_create_directories(false)
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(chosen) = chosen else {
        return configuration(state).await;
    };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    let location = state
        .query(move |db| crate::models::custom(&db.config()?, &path, lm_studio))
        .await?;
    state.change(
        generation,
        ConfigChange::IncludeEnvironment(Box::new(location)),
    )
}

#[tauri::command]
async fn choose_environment(
    app: tauri::AppHandle,
    state: State<'_, App>,
    generation: i64,
    id: String,
) -> Result<Config> {
    let location = [&state.discovery, &state.models]
        .into_iter()
        .find_map(|cache| {
            cache
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|report| report.locations.iter().find(|l| l.id == id))
                .cloned()
        })
        .ok_or("Discover locations again before approval")?;
    if let Some(reason) = &location.blocked {
        return Err(reason.clone());
    }
    let path = location.path.clone();
    let chosen = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Approve this exact environment folder")
            .set_directory(path)
            .set_can_create_directories(false)
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(chosen) = chosen else {
        return configuration(state).await;
    };
    if chosen.into_path().map_err(|e| e.to_string())?.to_str() != Some(&location.path) {
        return Err(
            "The selected folder differs from the discovered location. Nothing was added.".into(),
        );
    }
    state.change(
        generation,
        ConfigChange::IncludeEnvironment(Box::new(location)),
    )
}

#[tauri::command]
fn remove_environment(state: State<'_, App>, generation: i64, id: String) -> Result<Config> {
    state.change(generation, ConfigChange::RemoveEnvironment(id))
}

#[tauri::command]
async fn choose_folders(
    app: tauri::AppHandle,
    state: State<'_, App>,
    generation: i64,
) -> Result<Config> {
    let chosen = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Select development folders")
            .set_can_create_directories(false)
            .blocking_pick_folders()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(paths) = chosen else {
        return configuration(state).await;
    };
    let paths = paths
        .into_iter()
        .map(|item| {
            let path = item.into_path().map_err(|e| e.to_string())?;
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| "Folder name must be UTF-8".into())
        })
        .collect::<Result<Vec<_>>>()?;
    state.change(generation, ConfigChange::Approve(paths))
}
fn check_approvals(mut config: Config) -> Config {
    config.reapproval = config
        .roots
        .iter()
        .filter(|path| {
            !config.grants.get(*path).is_some_and(|grant| {
                crate::identity::RootGrant::capture(path, grant.generation)
                    .is_ok_and(|actual| actual == *grant)
            })
        })
        .cloned()
        .collect();
    for (path, selection) in &config.environments {
        if !config.reapproval.contains(path)
            && crate::identity::RootGrant::capture(path, selection.grant.generation).as_ref()
                != Ok(&selection.grant)
        {
            config.reapproval.push(path.clone());
        }
    }
    config
}
#[tauri::command]
fn remove_folder(state: State<'_, App>, generation: i64, path: String) -> Result<Config> {
    state.change(generation, ConfigChange::RemoveRoot(path))
}
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Preference {
    Theme {
        theme: Theme,
    },
    Units {
        units: Units,
    },
    Scan {
        depth: u16,
        concurrency: usize,
        retention: usize,
        exclusions: Vec<String>,
    },
}
#[tauri::command]
fn settings(state: State<'_, App>, generation: i64, value: Preference) -> Result<Config> {
    let change = match value {
        Preference::Theme { theme } => ConfigChange::Theme(theme),
        Preference::Units { units } => ConfigChange::Units(units),
        Preference::Scan {
            depth,
            concurrency,
            retention,
            exclusions,
        } => ConfigChange::ScanSettings {
            depth,
            concurrency,
            retention,
            exclusions,
        },
    };
    state.change(generation, change)
}
#[tauri::command]
fn project_policy(
    state: State<'_, App>,
    generation: i64,
    scan: i64,
    id: usize,
    policy: PolicyKind,
    enabled: bool,
) -> Result<Config> {
    state.change(
        generation,
        ConfigChange::Project {
            scan,
            id,
            policy,
            enabled,
        },
    )
}
#[tauri::command]
fn remove_policy(
    state: State<'_, App>,
    generation: i64,
    policy: PolicyKind,
    path: String,
) -> Result<Config> {
    state.change(generation, ConfigChange::RemovePolicy { policy, path })
}
#[tauri::command]
async fn open_folder(state: State<'_, App>, scan: i64, id: usize) -> Result<()> {
    let node = state.query(move |db| db.node(scan, id)).await?;
    if !node.directory {
        return Err("Only folders can be opened".into());
    }
    let path = Path::new(&node.path);
    let config = state.query(Store::config).await?;
    let policy = policy::Policy::new(&config)?;
    if !policy.approved_folder(path) {
        return Err("Folder is outside the current scan scope".into());
    }
    let root = config
        .roots
        .iter()
        .find(|root| path.starts_with(root))
        .ok_or("Folder is outside the current scan scope")?;
    let grant = config
        .grants
        .get(root)
        .ok_or("Choose this folder again in Settings")?;
    if crate::identity::RootGrant::capture(root, grant.generation)? != *grant {
        return Err("Folder approval required. Choose this folder again in Settings.".into());
    }
    scanner::open_folder(path).map_err(|e| e.to_string())?;
    gio::AppInfo::launch_default_for_uri(
        &gio::File::for_path(path).uri(),
        gio::AppLaunchContext::NONE,
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
async fn start_scan(app: tauri::AppHandle, state: State<'_, App>) -> Result<Update> {
    let (config, control) = {
        let mut sessions = state.active.lock().unwrap();
        let config = state.db.lock().unwrap().config()?;
        (config, sessions.start()?)
    };
    let started = control.status();
    let db = state.db.clone();
    tauri::async_runtime::spawn(async move {
        let worker = control.clone();
        let emitter = app.clone();
        let result = tokio::task::spawn_blocking(move || {
            let report = scanner::scan(&config, &worker, |progress| {
                if let Some(update) = worker.progress(progress) {
                    publish(&emitter, update)
                }
            })?;
            publish(&emitter, worker.status());
            let saved = db.lock().unwrap().save_scan(report)?;
            tracing::info!(
                files = saved.files,
                directories = saved.directories,
                "Scan finished"
            );
            Ok(saved.id)
        })
        .await
        .unwrap_or_else(|error| Err(error.to_string()));
        publish(&app, control.complete(result));
    });
    Ok(started)
}
fn publish(app: &tauri::AppHandle, update: Update) {
    if let Err(error) = app.emit("scan-progress", update) {
        tracing::warn!(%error,"Could not deliver scan update")
    }
}
#[tauri::command]
fn scan_status(state: State<'_, App>) -> Option<Update> {
    state.active.lock().unwrap().current()
}
#[tauri::command]
fn pause_scan(state: State<'_, App>, session: String, paused: bool) -> Result<Update> {
    state.active.lock().unwrap().get(&session)?.pause(paused)
}
#[tauri::command]
fn cancel_scan(state: State<'_, App>, session: String) -> Result<Update> {
    state.active.lock().unwrap().get(&session)?.cancel()
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            let paths = [
                dir.clone(),
                app.path().app_data_dir()?,
                app.path().app_config_dir()?,
                app.path().app_cache_dir()?,
                app.path().app_log_dir()?,
            ];
            let paths = paths
                .into_iter()
                .map(|p| {
                    p.into_os_string()
                        .into_string()
                        .map_err(|_| "Application path must be UTF-8".to_owned())
                })
                .collect::<Result<Vec<_>>>()?;
            let db = Store::open_with_paths(&dir.join("devclean.sqlite"), paths)?;
            app.manage(App {
                db: Arc::new(Mutex::new(db)),
                active: Default::default(),
                planner: Default::default(),
                discovery: Default::default(),
                models: Default::default(),
                inventory: Default::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            configuration,
            cleanup_history,
            compare_cleanup,
            open_candidate,
            create_cleanup_plan,
            get_cleanup_plan,
            cleanup_plan_status,
            cancel_cleanup_plan,
            choose_folders,
            discover_environments,
            discover_models,
            choose_model_directory,
            crate::containers::desktop::container_endpoints,
            crate::containers::desktop::start_inventory,
            crate::containers::desktop::inventory_status,
            crate::containers::desktop::cancel_inventory,
            crate::containers::desktop::container_inventory,
            choose_environment,
            remove_environment,
            remove_folder,
            settings,
            project_policy,
            remove_policy,
            open_folder,
            start_scan,
            scan_status,
            pause_scan,
            cancel_scan,
            snapshot,
            children,
            search_nodes,
            ancestors,
            history
        ])
        .run(tauri::generate_context!())
        .expect("failed to launch DevClean");
}
