//! A separate unit-test application with a sealed, synthetic workspace.
//! Neither the handler nor the executor is compiled into the desktop binary.
use super::{
    CleanupOperation, CleanupPlanStatus, PlanRequest, PlanState, PlanView, executor::Fixture,
};
use crate::{
    model::{Config, Summary},
    session::{Sessions, Update},
    storage::History,
};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

type Result<T> = std::result::Result<T, String>;

struct Harness {
    fixture: Arc<Fixture>,
    scans: Mutex<Sessions>,
}

#[derive(Serialize)]
struct Configuration {
    #[serde(flatten)]
    config: Config,
    fixture: bool,
}

#[tauri::command]
fn configuration(state: State<'_, Harness>) -> Result<Configuration> {
    Ok(Configuration {
        config: state.fixture.db.lock().unwrap().config()?,
        fixture: true,
    })
}

#[tauri::command]
fn scan_status(state: State<'_, Harness>) -> Option<Update> {
    state.scans.lock().unwrap().current()
}

#[tauri::command]
fn pause_scan(state: State<'_, Harness>, session: String, paused: bool) -> Result<Update> {
    state.scans.lock().unwrap().get(&session)?.pause(paused)
}

#[tauri::command]
fn cancel_scan(state: State<'_, Harness>, session: String) -> Result<Update> {
    state.scans.lock().unwrap().get(&session)?.cancel()
}

#[tauri::command]
async fn start_scan(app: AppHandle, state: State<'_, Harness>) -> Result<Update> {
    let fixture = state.fixture.clone();
    let control = state.scans.lock().unwrap().start()?;
    let started = control.status();
    tauri::async_runtime::spawn_blocking(move || {
        let result = fixture.scan_with(&control, |progress| {
            if let Some(update) = control.progress(progress) {
                let _ = app.emit("scan-progress", update);
            }
        });
        let _ = app.emit("scan-progress", control.complete(result));
    });
    Ok(started)
}

#[tauri::command]
fn snapshot(state: State<'_, Harness>, scan: Option<i64>) -> Result<Option<Summary>> {
    state.fixture.db.lock().unwrap().summary(scan)
}

#[tauri::command]
fn history(state: State<'_, Harness>) -> Result<Vec<History>> {
    state.fixture.db.lock().unwrap().history()
}

#[tauri::command]
fn cleanup_history(state: State<'_, Harness>) -> Result<Vec<CleanupOperation>> {
    state.fixture.db.lock().unwrap().cleanup_history()
}

#[tauri::command]
async fn create_cleanup_plan(
    app: AppHandle,
    state: State<'_, Harness>,
    request: PlanRequest,
) -> Result<PlanView> {
    let fixture = state.fixture.clone();
    tokio::task::spawn_blocking(move || {
        fixture.plan_with(request, |event| {
            let _ = app.emit("cleanup-plan-progress", event);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cleanup_plan_status(state: State<'_, Harness>, id: String) -> Result<PlanState> {
    let view = state.fixture.view(&id)?;
    Ok(PlanState {
        status: view.status,
        reason: view.reason,
    })
}

#[tauri::command]
fn cancel_cleanup_plan(state: State<'_, Harness>, id: String) -> Result<CleanupPlanStatus> {
    state.fixture.cancel_plan(&id)?;
    Ok(state.fixture.view(&id)?.status)
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "camelCase")]
enum Request {
    Move {
        #[serde(rename = "planId")]
        plan_id: String,
    },
    Restore {
        #[serde(rename = "operationId")]
        operation_id: String,
        #[serde(rename = "candidateId")]
        candidate_id: usize,
    },
}

fn confirm(app: &AppHandle, fixture: &Fixture, request: Request) -> Result<CleanupOperation> {
    let (op, token, action, message) = match request {
        Request::Move { plan_id } => {
            let (op, token) = fixture.prepare(&plan_id)?;
            let Some(token) = token else { return Ok(op) };
            let paths = op
                .items
                .iter()
                .map(|item| {
                    format!(
                        "{}\n→ {}\n{} allocated bytes",
                        item.path.as_deref().unwrap(),
                        item.destination.as_deref().unwrap(),
                        item.estimate.observed.allocated
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            let message = format!(
                "Move {} synthetic Cargo target(s) into quarantine?\n\n{}\n\nThe data stays on disk. Restore requires vacant original paths. Approval expires in 60 seconds.",
                op.items.len(),
                paths
            );
            let action = op.id.clone();
            (op, token, action, message)
        }
        Request::Restore {
            operation_id,
            candidate_id,
        } => {
            let (op, token) = fixture.prepare_restore(&operation_id, candidate_id)?;
            let Some(token) = token else { return Ok(op) };
            let attempt = op.restores.last().unwrap();
            let message = format!(
                "Restore this synthetic Cargo target?\n\n{}\n→ {}\n\nThe original path must be vacant. Approval expires in 60 seconds.",
                attempt.recovery_path, attempt.original_path
            );
            let action = attempt.id.clone();
            (op, token, action, message)
        }
    };
    let _ = app.emit("fixture-progress", &op);
    let answer = app
        .dialog()
        .message(message)
        .title("DevClean · Synthetic workspace only")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::YesNo)
        .blocking_show_with_result();
    if !matches!(answer, MessageDialogResult::Yes) {
        fixture.cancel(&action)?;
        return fixture.db.lock().unwrap().operation(&op.id);
    }
    fixture.execute(token, |current| {
        let _ = app.emit("fixture-progress", current);
    })
}

#[tauri::command]
async fn fixture_operation(
    app: AppHandle,
    state: State<'_, Harness>,
    request: Request,
) -> Result<CleanupOperation> {
    let fixture = state.fixture.clone();
    tokio::task::spawn_blocking(move || confirm(&app, &fixture, request))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel_fixture_operation(state: State<'_, Harness>, id: String) -> Result<()> {
    state.fixture.cancel(&id)
}

#[tauri::command]
fn reopen_fixture(state: State<'_, Harness>) -> Result<()> {
    state.fixture.reopen()
}

#[test]
#[ignore = "interactive isolated desktop, run explicitly with --features custom-protocol"]
fn recovery_desktop() {
    let fixture = Arc::new(Fixture::seeded(2).unwrap());
    let harness = Harness {
        fixture,
        scans: Mutex::new(Sessions::default()),
    };
    tauri::Builder::default()
        .any_thread()
        .plugin(tauri_plugin_dialog::init())
        .manage(harness)
        .setup(|app| {
            app.get_webview_window("main")
                .unwrap()
                .set_title("DevClean · Synthetic recovery fixture")?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            configuration,
            snapshot,
            history,
            cleanup_history,
            start_scan,
            scan_status,
            pause_scan,
            cancel_scan,
            create_cleanup_plan,
            cleanup_plan_status,
            cancel_cleanup_plan,
            fixture_operation,
            cancel_fixture_operation,
            reopen_fixture
        ])
        .run(tauri::generate_context!())
        .expect("Could not launch the isolated fixture");
}
