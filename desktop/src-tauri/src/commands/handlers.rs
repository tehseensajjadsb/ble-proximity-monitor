//! The Tauri commands. Each is a thin wrapper around the engine.

use serde::Serialize;
use tauri::State;

use super::views::{self, AlertView, LiveRow, SettingsView, UserView, VisitQuery, VisitView};
use crate::app::AppState;
use crate::engine::{EngineError, Registration};
use crate::store::format_time;

type Answer<T> = Result<T, String>;

fn explain(error: EngineError) -> String {
    error.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationView {
    user_id: String,
    device_id: String,
    qr_svg: String,
    expires_at: String,
}

impl RegistrationView {
    fn new(registration: &Registration) -> Answer<Self> {
        let code = qrcode::QrCode::new(registration.qr_payload.as_bytes())
            .map_err(|e| format!("could not draw the code: {e}"))?;
        let qr_svg = code
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(280, 280)
            .build();
        Ok(Self {
            user_id: registration.user_id.clone(),
            device_id: registration.device_id.clone(),
            qr_svg,
            expires_at: format_time(registration.expires_at),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveScreen {
    scan: &'static str,
    /// The engine's last recent failure, such as a database that cannot be written.
    error: Option<String>,
    rows: Vec<LiveRow>,
}

#[tauri::command]
pub fn get_live(state: State<'_, AppState>) -> Answer<LiveScreen> {
    let shared = state.lock();
    Ok(LiveScreen {
        scan: shared.scan().as_str(),
        error: shared.error(chrono::Utc::now()).map(String::from),
        rows: views::live(&shared.engine).map_err(explain)?,
    })
}

#[tauri::command]
pub fn list_users(state: State<'_, AppState>) -> Answer<Vec<UserView>> {
    views::users(&state.lock().engine).map_err(explain)
}

#[tauri::command]
pub fn add_user(state: State<'_, AppState>, name: String) -> Answer<String> {
    state.lock().engine.add_user(&name).map_err(explain)
}

#[tauri::command]
pub fn rename_user(state: State<'_, AppState>, user_id: String, name: String) -> Answer<()> {
    let mut shared = state.lock();
    shared.engine.rename_user(&user_id, &name).map_err(explain)
}

#[tauri::command]
pub fn start_registration(state: State<'_, AppState>, user_id: String) -> Answer<RegistrationView> {
    let mut shared = state.lock();
    let registration = shared
        .engine
        .start_registration(&user_id)
        .map_err(explain)?;
    RegistrationView::new(&registration)
}

#[tauri::command]
pub fn current_registration(state: State<'_, AppState>) -> Answer<Option<RegistrationView>> {
    let shared = state.lock();
    shared
        .engine
        .registration()
        .map(RegistrationView::new)
        .transpose()
}

#[tauri::command]
pub fn cancel_registration(state: State<'_, AppState>) -> Answer<()> {
    state.lock().engine.cancel_registration().map_err(explain)
}

#[tauri::command]
pub fn block_user(state: State<'_, AppState>, user_id: String) -> Answer<()> {
    state.lock().engine.block(&user_id).map_err(explain)
}

#[tauri::command]
pub fn get_visits(state: State<'_, AppState>, query: VisitQuery) -> Answer<Vec<VisitView>> {
    views::visits(&state.lock().engine, query).map_err(explain)
}

#[tauri::command]
pub fn get_alerts(state: State<'_, AppState>, limit: u32, offset: u32) -> Answer<Vec<AlertView>> {
    views::alerts(&state.lock().engine, limit, offset).map_err(explain)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    state.lock().engine.settings().into()
}

#[tauri::command]
pub fn set_settings(state: State<'_, AppState>, settings: SettingsView) -> Answer<()> {
    let mut shared = state.lock();
    shared.engine.set_settings(settings.into()).map_err(explain)
}

#[tauri::command]
pub fn has_simulator() -> bool {
    cfg!(debug_assertions)
}

/// Controls for the simulated phones, in development builds only.
#[cfg(debug_assertions)]
pub mod simulator {
    use serde::Serialize;
    use tauri::State;

    use super::Answer;
    use crate::app::AppState;
    use crate::protocol::{parse_device_id, to_hex};
    use crate::transport::Handle;

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SimPhoneView {
        handle: String,
        device_id: String,
        instance_id: String,
        rssi: i16,
        silent: bool,
        status: Option<&'static str>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SimView {
        bluetooth_on: bool,
        phones: Vec<SimPhoneView>,
    }

    #[tauri::command]
    pub fn sim_get(state: State<'_, AppState>) -> SimView {
        let phones = state
            .sim
            .phones()
            .into_iter()
            .map(|(handle, p)| SimPhoneView {
                handle: handle.0,
                device_id: to_hex(&p.frame.device_id),
                instance_id: to_hex(&p.frame.instance_id),
                rssi: p.rssi,
                silent: p.silent,
                status: p.status.map(|s| match s {
                    crate::protocol::Status::Active => "active",
                    crate::protocol::Status::Conflict => "conflict",
                    crate::protocol::Status::Replaced => "replaced",
                }),
            })
            .collect();
        SimView {
            bluetooth_on: state.sim.bluetooth_on(),
            phones,
        }
    }

    /// A new simulated phone holding this ID, as if it had scanned the code.
    #[tauri::command]
    pub fn sim_add(state: State<'_, AppState>, device_id: String) -> Answer<()> {
        let id = parse_device_id(&device_id).ok_or("a device ID is 12 lowercase hex characters")?;
        let mut instance = [0u8; 4];
        getrandom::fill(&mut instance).map_err(|e| e.to_string())?;
        state.sim.add_phone(id, instance, -60);
        Ok(())
    }

    #[tauri::command]
    pub fn sim_update(state: State<'_, AppState>, handle: String, rssi: i16, silent: bool) {
        state.sim.update(&Handle(handle), |p| {
            p.rssi = rssi.clamp(-100, -20);
            p.silent = silent;
        });
    }

    #[tauri::command]
    pub fn sim_duplicate(state: State<'_, AppState>, handle: String) {
        state.sim.duplicate(&Handle(handle));
    }

    #[tauri::command]
    pub fn sim_bluetooth(state: State<'_, AppState>, on: bool) {
        state.sim.set_bluetooth(on);
    }
}
