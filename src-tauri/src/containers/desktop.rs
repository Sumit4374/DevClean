use super::{Discovery, Endpoint, Inventory, Result, discover, inspect, open};
use crate::{
    desktop::App,
    session::{Sessions, Update},
};
use gio::{
    DBusCallFlags, DBusConnection, DBusConnectionFlags, DBusError,
    glib::{
        Variant,
        variant::{ObjectPath, ToVariant},
    },
};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[derive(Default)]
pub(crate) struct Jobs {
    sessions: Sessions,
    endpoint: Option<Endpoint>,
    reports: BTreeMap<Endpoint, Arc<Inventory>>,
}

#[derive(Serialize)]
pub(crate) struct Status {
    endpoint: Endpoint,
    update: Update,
}

#[tauri::command]
pub(crate) async fn container_endpoints() -> Result<Vec<Discovery>> {
    tokio::task::spawn_blocking(discover)
        .await
        .map_err(|_| "Endpoint discovery failed.".into())
}

#[tauri::command]
pub(crate) async fn start_inventory(
    app: AppHandle,
    state: State<'_, App>,
    endpoint: Endpoint,
) -> Result<Update> {
    let jobs = state.inventory.clone();
    let control = {
        let mut current = jobs.lock().unwrap();
        if current.sessions.active() {
            return Err("An inventory request is already running.".into());
        }
        let control = current.sessions.start()?;
        current.endpoint = Some(endpoint);
        control
    };
    let started = control.status();
    tokio::spawn(async move {
        let worker = control.clone();
        let result = tokio::task::spawn_blocking(move || {
            let socket = open(endpoint).map_err(|_| "The local socket is missing or inaccessible.")?;
            let message = format!(
                "Read {} storage metadata from {}?\n\nDevClean will request images, containers, volumes and available build cache information. Access to an engine socket can grant broad privileges. Only continue for a trusted local engine.",
                endpoint.engine(), endpoint.path().display()
            );
            if !app.dialog().message(message).title("Approve local engine access")
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::YesNo).blocking_show() {
                let _ = worker.cancel();
                return Err("Approval declined.".into());
            }
            worker.checkpoint(false)?;
            let guard = ActivationGuard::new(endpoint)?;
            inspect(endpoint, &socket, &worker, Duration::from_secs(20), || guard.check())
        }).await.unwrap_or_else(|_| Err("The inventory worker failed.".into()));
        let mut current = jobs.lock().unwrap();
        let result = result.and_then(|report| {
            control.checkpoint(true)?;
            let timestamp = report.refreshed as i64;
            current.reports.insert(endpoint, Arc::new(report));
            Ok(timestamp)
        });
        control.complete(result);
    });
    Ok(started)
}

#[tauri::command]
pub(crate) fn inventory_status(state: State<'_, App>) -> Option<Status> {
    let jobs = state.inventory.lock().unwrap();
    Some(Status {
        endpoint: jobs.endpoint?,
        update: jobs.sessions.current()?,
    })
}

#[tauri::command]
pub(crate) fn cancel_inventory(state: State<'_, App>, session: String) -> Result<Update> {
    state
        .inventory
        .lock()
        .unwrap()
        .sessions
        .get(&session)?
        .cancel()
}

#[tauri::command]
pub(crate) async fn container_inventory(
    state: State<'_, App>,
    endpoint: Endpoint,
) -> Result<Option<Arc<Inventory>>> {
    Ok(state
        .inventory
        .lock()
        .unwrap()
        .reports
        .get(&endpoint)
        .cloned())
}

// Connecting to a systemd listening socket can activate an idle service.
// Only consult local, fixed bus paths. GetUnit never loads or starts a unit.
const UNVERIFIED: &str =
    "Cannot verify the engine service state. Check that it is already running.";
const INACTIVE: &str = "The engine service is inactive. DevClean will not activate its socket.";
const SYSTEMD: &str = "org.freedesktop.systemd1";

struct ActivationGuard {
    bus: Option<DBusConnection>,
    engine: &'static str,
}

impl ActivationGuard {
    fn new(endpoint: Endpoint) -> Result<Self> {
        let engine = match endpoint {
            Endpoint::Docker | Endpoint::DockerRootless => "docker",
            Endpoint::Podman | Endpoint::PodmanRootless => "podman",
        };
        let (manager, address) = if endpoint.rootless() {
            let user = format!("/run/user/{}", rustix::process::geteuid().as_raw());
            (
                format!("{user}/systemd/private"),
                format!("unix:path={user}/bus"),
            )
        } else {
            (
                "/run/systemd/system".into(),
                "unix:path=/run/dbus/system_bus_socket".into(),
            )
        };
        let bus = if Path::new(&manager).exists() {
            let cancel = gio::Cancellable::new();
            let (done, wait) = std::sync::mpsc::channel();
            let timer = cancel.clone();
            std::thread::spawn(move || {
                if wait.recv_timeout(Duration::from_secs(2)).is_err() {
                    gio::prelude::CancellableExt::cancel(&timer);
                }
            });
            let bus = DBusConnection::for_address_sync(
                &address,
                DBusConnectionFlags::AUTHENTICATION_CLIENT
                    | DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                None,
                Some(&cancel),
            )
            .map_err(|_| UNVERIFIED)?;
            let _ = done.send(());
            Some(bus)
        } else {
            None
        };
        Ok(Self { bus, engine })
    }

    fn unit(bus: &DBusConnection, name: &str) -> Result<Option<ObjectPath>> {
        let result = bus.call_sync(
            Some(SYSTEMD),
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "GetUnit",
            Some(&(name,).to_variant()),
            None,
            DBusCallFlags::NO_AUTO_START,
            1000,
            None::<&gio::Cancellable>,
        );
        match result {
            Ok(value) => value
                .get::<(ObjectPath,)>()
                .map(|(path,)| Some(path))
                .ok_or_else(|| UNVERIFIED.into()),
            Err(e)
                if DBusError::remote_error(&e).as_deref()
                    == Some("org.freedesktop.systemd1.NoSuchUnit") =>
            {
                Ok(None)
            }
            Err(_) => Err(UNVERIFIED.into()),
        }
    }

    fn check(&self) -> Result<()> {
        let Some(bus) = &self.bus else { return Ok(()) };
        if Self::unit(bus, &format!("{}.socket", self.engine))?.is_none() {
            return Ok(());
        }
        let path = Self::unit(bus, &format!("{}.service", self.engine))?.ok_or(INACTIVE)?;
        let reply = bus
            .call_sync(
                Some(SYSTEMD),
                &path,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(&("org.freedesktop.systemd1.Unit", "ActiveState").to_variant()),
                None,
                DBusCallFlags::NO_AUTO_START,
                1000,
                None::<&gio::Cancellable>,
            )
            .map_err(|_| UNVERIFIED)?;
        let state = reply.get::<(Variant,)>().ok_or(UNVERIFIED)?.0;
        if state.str() == Some("active") {
            Ok(())
        } else {
            Err(INACTIVE.into())
        }
    }
}
