//! The window: opens the database, runs the engine and feeds it from the
//! transport. Development builds started with `--simulator` use simulated
//! phones instead of Bluetooth.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Emitter as _, Manager as _, RunEvent};

use crate::branding::branding;
use crate::commands::handlers;
use crate::engine::clock::SystemClock;
use crate::engine::{Action, Engine};
use crate::runtime::Runtime;
use crate::shell;
use crate::store::{DATABASE_FILE, Store};
use crate::transport::ble::BleTransport;
use crate::transport::{Transport, TransportEvent};

pub type Shared = Runtime<SystemClock>;

pub struct AppState {
    shared: Arc<Mutex<Shared>>,
    /// Set only when running on simulated phones.
    #[cfg(debug_assertions)]
    pub sim: Option<Arc<crate::transport::sim::SimTransport>>,
}

/// Why the app could not start, for the window to show.
pub struct StartupError(pub String);

impl AppState {
    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn run() {
    let app = tauri::Builder::default()
        // First, so that a second copy stops before it touches anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            shell::show_window(app);
        }))
        .on_window_event(shell::on_window_event)
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                window.set_title(&branding().app_name)?;
            }
            shell::set_up(app.handle());
            if let Err(error) = start(app.handle()) {
                eprintln!("could not start: {error}");
                app.manage(StartupError(error.to_string()));
            }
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
            handlers::startup_error,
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
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, event| match event {
        // Every way of quitting ends here.
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<AppState>() {
                state.lock().shutdown(chrono::Utc::now());
            }
        }
        // A click on the Dock icon while the window is hidden.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => shell::show_window(app),
        _ => {}
    });
}

fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let simulate = cfg!(debug_assertions) && std::env::args().any(|a| a == "--simulator");
    let mut folder = app.path().app_data_dir()?;
    // Simulated users and history never mix with real ones.
    if simulate {
        folder.push("simulator");
    }
    std::fs::create_dir_all(&folder)?;
    let store = Store::open(&folder.join(DATABASE_FILE))?;
    let shared = Arc::new(Mutex::new(Runtime::new(Engine::new(store, SystemClock)?)));

    #[cfg(debug_assertions)]
    if simulate {
        use crate::transport::sim::SimTransport;

        let mut sim = SimTransport::default();
        let events = sim.events().ok_or("the simulator has no events")?;
        let sim = Arc::new(sim);
        sim.set_bluetooth(true);
        app.manage(AppState {
            shared: shared.clone(),
            sim: Some(sim.clone()),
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
        return Ok(());
    }

    let (mut ble, radio) = BleTransport::new();
    let events = ble.events().ok_or("Bluetooth has no events")?;
    app.manage(AppState {
        shared: shared.clone(),
        #[cfg(debug_assertions)]
        sim: None,
    });
    tauri::async_runtime::spawn(radio);
    tauri::async_runtime::spawn(run_engine(app.clone(), shared, Arc::new(ble), events));
    Ok(())
}

/// Feeds the engine from a transport, delivers statuses and tells the screens
/// when to refresh.
async fn run_engine<T>(
    app: AppHandle,
    shared: Arc<Mutex<Shared>>,
    transport: Arc<T>,
    mut events: tokio::sync::mpsc::UnboundedReceiver<TransportEvent>,
) where
    T: Transport + Send + Sync + 'static,
{
    let mut every = tokio::time::interval(Duration::from_secs(1));
    // After a stall, carry on; do not replay the missed seconds.
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let (actions, ticked) = tokio::select! {
            Some(event) = events.recv() => {
                (lock(&shared).on_event(event, chrono::Utc::now()), false)
            }
            _ = every.tick() => (lock(&shared).tick(chrono::Utc::now()), true),
        };
        perform(&app, &shared, &transport, actions);
        if ticked {
            // A window that is not listening yet is not an error.
            let _ = app.emit("changed", ());
        }
    }
}

fn perform<T>(
    app: &AppHandle,
    shared: &Arc<Mutex<Shared>>,
    transport: &Arc<T>,
    actions: Vec<Action>,
) where
    T: Transport + Send + Sync + 'static,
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
