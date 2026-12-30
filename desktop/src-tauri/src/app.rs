//! The window: opens the database, runs the engine and feeds it from the
//! transport. Development builds started with `--simulator` use simulated
//! phones instead of Bluetooth.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Emitter as _, Manager as _, RunEvent};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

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
            log_to_file(app.handle());
            if let Some(window) = app.get_webview_window("main") {
                window.set_title(&branding().app_name)?;
            }
            shell::set_up(app.handle());
            if let Err(error) = start(app.handle()) {
                // Printed too, as the log may be what could not be opened.
                eprintln!("could not start: {error}");
                log::error!("could not start: {error}");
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
            handlers::confirm_registration,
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
            handlers::simulator::sim_copy,
            #[cfg(debug_assertions)]
            handlers::simulator::sim_bluetooth,
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, event| match event {
        // Every way of quitting ends here.
        RunEvent::Exit => {
            log::info!("quitting");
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

fn simulate() -> bool {
    cfg!(debug_assertions) && std::env::args().any(|a| a == "--simulator")
}

/// Simulated users and history never mix with real ones.
fn data_folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    let folder = app.path().app_data_dir()?;
    Ok(if simulate() {
        folder.join("simulator")
    } else {
        folder
    })
}

/// Logs to the terminal and to a file of at most 1 MB in the data folder. Only
/// this app's own lines: the libraries' could describe devices nearby.
fn log_to_file(app: &AppHandle) {
    let plugin = |targets: Vec<Target>| {
        tauri_plugin_log::Builder::new()
            .targets(targets)
            .level(log::LevelFilter::Debug)
            .filter(|line| line.target().starts_with("proximity_master"))
            .max_file_size(1_000_000)
            .rotation_strategy(RotationStrategy::KeepOne)
            .build()
    };
    let file = data_folder(app).map(|folder| {
        Target::new(TargetKind::Folder {
            path: folder.join("logs"),
            file_name: Some("app".into()),
        })
    });
    let terminal = || Target::new(TargetKind::Stdout);
    let added = file.and_then(|file| app.plugin(plugin(vec![terminal(), file])));
    if let Err(error) = added {
        eprintln!("no log file: {error}");
        if let Err(error) = app.plugin(plugin(vec![terminal()])) {
            eprintln!("no log: {error}");
        }
    }
}

fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let folder = data_folder(app)?;
    std::fs::create_dir_all(&folder)?;
    let store = Store::open(&folder.join(DATABASE_FILE))?;
    let engine = Engine::new(store, SystemClock)?;
    // Checked to be in range when loaded.
    let device_limit = engine.settings().device_limit as usize;
    let shared = Arc::new(Mutex::new(Runtime::new(engine)));

    #[cfg(debug_assertions)]
    if simulate() {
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

    let (mut ble, radio) = BleTransport::new(device_limit);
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
                handle,
                status,
                value,
                attempt,
            } => {
                let (shared, transport) = (shared.clone(), transport.clone());
                tauri::async_runtime::spawn(async move {
                    let what = format!("{status:?} to {device_id}, attempt {attempt}");
                    log::info!("sending {what}");
                    let sent = transport.send_status(&handle, value).await;
                    match &sent {
                        Ok(()) => log::info!("sent {what}"),
                        Err(error) => log::warn!("{what}: {error}"),
                    }
                    let ok = sent.is_ok();
                    lock(&shared).status_sent(&device_id, status, attempt, ok, chrono::Utc::now());
                });
            }
            Action::Pair {
                handle,
                offer,
                attempt,
            } => {
                let (app, shared, transport) = (app.clone(), shared.clone(), transport.clone());
                tauri::async_runtime::spawn(async move {
                    log::info!("exchanging keys, attempt {attempt}");
                    let read = transport.pair(&handle, offer).await;
                    if let Err(error) = &read {
                        log::warn!("key exchange, attempt {attempt}: {error}");
                    }
                    let actions = lock(&shared).paired(attempt, read.ok(), chrono::Utc::now());
                    // Never another `Pair`, so this cannot go round.
                    for action in actions {
                        announce(&app, action);
                    }
                });
            }
            other => announce(app, other),
        }
    }
}

/// Tells the screens what happened.
fn announce(app: &AppHandle, action: Action) {
    match action {
        Action::CheckNumber { user_id } => {
            let _ = app.emit("check-number", user_id);
        }
        Action::Registered { user_id, device_id } => {
            log::info!("registered {device_id}");
            let _ = app.emit("registered", user_id);
        }
        Action::RegistrationExpired { device_id, .. } => {
            let _ = app.emit("registration-expired", device_id);
        }
        Action::SendStatus { .. } | Action::Pair { .. } => {}
    }
}
