//! The window: opens the database, runs the engine and feeds it from the
//! transport. Development builds use the simulator; real Bluetooth is
//! milestone 4.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Emitter as _, Manager as _};

use crate::branding::branding;
use crate::commands::handlers;
use crate::engine::clock::SystemClock;
use crate::engine::{Action, Engine};
use crate::store::{DATABASE_FILE, Store};
use crate::transport::{StopReason, TransportEvent};

#[derive(Debug, Clone, Copy)]
pub enum ScanState {
    Scanning,
    BluetoothOff,
    PermissionMissing,
    AdapterError,
    Stopped,
}

impl ScanState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scanning => "scanning",
            Self::BluetoothOff => "bluetoothOff",
            Self::PermissionMissing => "permissionMissing",
            Self::AdapterError => "adapterError",
            Self::Stopped => "stopped",
        }
    }
}

pub struct Shared {
    pub engine: Engine<SystemClock>,
    pub scan: ScanState,
}

pub struct AppState {
    shared: Arc<Mutex<Shared>>,
    #[cfg(debug_assertions)]
    pub sim: Arc<crate::transport::sim::SimTransport>,
}

impl AppState {
    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                window.set_title(&branding().app_name)?;
            }
            start(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            handlers::get_live,
            handlers::list_users,
            handlers::add_user,
            handlers::rename_user,
            handlers::start_registration,
            handlers::current_registration,
            handlers::cancel_registration,
            handlers::block_user,
            handlers::get_visits,
            handlers::get_alerts,
            handlers::get_settings,
            handlers::set_settings,
            handlers::has_simulator,
            #[cfg(debug_assertions)]
            handlers::simulator::sim_get,
            #[cfg(debug_assertions)]
            handlers::simulator::sim_add,
            #[cfg(debug_assertions)]
            handlers::simulator::sim_update,
            #[cfg(debug_assertions)]
            handlers::simulator::sim_duplicate,
            #[cfg(debug_assertions)]
            handlers::simulator::sim_bluetooth,
        ])
        .run(tauri::generate_context!())
        .expect("the app could not start");
}

fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let mut folder = app.path().app_data_dir()?;
    // Simulated users and history never mix with real ones.
    if cfg!(debug_assertions) {
        folder.push("simulator");
    }
    std::fs::create_dir_all(&folder)?;
    let store = Store::open(&folder.join(DATABASE_FILE))?;
    let shared = Arc::new(Mutex::new(Shared {
        engine: Engine::new(store, SystemClock)?,
        scan: ScanState::Stopped,
    }));

    #[cfg(debug_assertions)]
    {
        use crate::transport::Transport as _;
        use crate::transport::sim::SimTransport;

        let mut sim = SimTransport::default();
        let events = sim.events().ok_or("the simulator has no events")?;
        let sim = Arc::new(sim);
        sim.set_bluetooth(true);
        app.manage(AppState {
            shared: shared.clone(),
            sim: sim.clone(),
        });
        let advertiser = sim.clone();
        tauri::async_runtime::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(1));
            loop {
                every.tick().await;
                advertiser.advertise(chrono::Utc::now());
            }
        });
        tauri::async_runtime::spawn(run_engine(app.clone(), shared, sim, events));
    }
    // No transport yet in release builds, so the screens say scanning stopped.
    #[cfg(not(debug_assertions))]
    app.manage(AppState { shared });
    Ok(())
}

/// Feeds the engine from a transport, delivers statuses and tells the screens
/// when to refresh.
#[cfg_attr(not(debug_assertions), expect(dead_code, reason = "no transport yet"))]
async fn run_engine<T>(
    app: AppHandle,
    shared: Arc<Mutex<Shared>>,
    transport: Arc<T>,
    mut events: tokio::sync::mpsc::UnboundedReceiver<TransportEvent>,
) where
    T: crate::transport::Transport + Send + Sync + 'static,
{
    let mut every = tokio::time::interval(Duration::from_secs(1));
    loop {
        let (result, ticked) = tokio::select! {
            Some(event) = events.recv() => (handle(&mut lock(&shared), event), false),
            _ = every.tick() => (lock(&shared).engine.tick(), true),
        };
        match result {
            Ok(actions) => perform(&app, &shared, &transport, actions),
            Err(error) => eprintln!("engine error: {error}"),
        }
        if ticked {
            // A window that is not listening yet is not an error.
            let _ = app.emit("changed", ());
        }
    }
}

fn handle(shared: &mut Shared, event: TransportEvent) -> crate::engine::Result<Vec<Action>> {
    match event {
        TransportEvent::Sighting(sighting) => shared.engine.sighting(&sighting),
        TransportEvent::ScanningStarted => {
            shared.engine.scanning_started()?;
            shared.scan = ScanState::Scanning;
            Ok(Vec::new())
        }
        TransportEvent::ScanningStopped(reason) => {
            shared.scan = match reason {
                StopReason::BluetoothOff => ScanState::BluetoothOff,
                StopReason::PermissionMissing => ScanState::PermissionMissing,
                StopReason::AdapterError => ScanState::AdapterError,
            };
            shared.engine.scanning_stopped()?;
            Ok(Vec::new())
        }
    }
}

fn perform<T>(
    app: &AppHandle,
    shared: &Arc<Mutex<Shared>>,
    transport: &Arc<T>,
    actions: Vec<Action>,
) where
    T: crate::transport::Transport + Send + Sync + 'static,
{
    for action in actions {
        match action {
            Action::SendStatus {
                device_id,
                instance_id,
                handle,
                status,
                attempt,
            } => {
                let (shared, transport) = (shared.clone(), transport.clone());
                tauri::async_runtime::spawn(async move {
                    let ok = transport.send_status(&handle, status).await.is_ok();
                    lock(&shared)
                        .engine
                        .status_sent(&device_id, &instance_id, status, attempt, ok);
                });
            }
            Action::Registered { user_id, .. } => {
                let _ = app.emit("registered", user_id);
            }
            Action::RegistrationExpired { device_id, .. } => {
                let _ = app.emit("registration-expired", device_id);
            }
        }
    }
}
