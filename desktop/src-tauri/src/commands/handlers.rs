//! The Tauri commands. Each is a thin wrapper around the engine.

use serde::Serialize;
use tauri::{Manager as _, State};

use super::views::{self, AlertView, LiveRow, SettingsView, UserView, VisitQuery, VisitView};
use crate::app::{AppState, StartupError};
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
    check_number: Option<String>,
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
            check_number: registration.check_number.clone(),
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

/// **Matches**. **Does not match** is `cancel_registration`.
#[tauri::command]
pub fn confirm_registration(state: State<'_, AppState>) -> Answer<()> {
    state.lock().engine.confirm_registration().map_err(explain)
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
pub fn has_simulator(app: tauri::AppHandle) -> bool {
    #[cfg(debug_assertions)]
    {
        app.try_state::<AppState>().is_some_and(|s| s.sim.is_some())
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = app;
        false
    }
}

#[tauri::command]
pub fn startup_error(app: tauri::AppHandle) -> Option<String> {
    app.try_state::<StartupError>().map(|e| e.0.clone())
}

/// Controls for the simulated phones, in development builds only.
#[cfg(debug_assertions)]
pub mod simulator {
    use serde::Serialize;
    use tauri::State;

    use super::Answer;
    use crate::app::AppState;
    use crate::protocol::to_hex;
    use crate::protocol::v2::Status;
    use crate::transport::Handle;
    use crate::transport::sim::SimTransport;

    fn sim<'a>(state: &'a State<'_, AppState>) -> Answer<&'a SimTransport> {
        let sim = state.sim.as_deref();
        sim.ok_or_else(|| "the simulator is not running".into())
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SimPhoneView {
        handle: String,
        device_id: String,
        rssi: i16,
        silent: bool,
        wrong_code: bool,
        clock_wrong: bool,
        copy: bool,
        check_number: Option<String>,
        status: Option<&'static str>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SimView {
        bluetooth_on: bool,
        phones: Vec<SimPhoneView>,
    }

    #[tauri::command]
    pub fn sim_get(state: State<'_, AppState>) -> Answer<SimView> {
        let phones = sim(&state)?
            .phones()
            .into_iter()
            .map(|(handle, p)| SimPhoneView {
                handle: handle.0,
                device_id: p.device_id.map(|id| to_hex(&id)).unwrap_or_default(),
                rssi: p.rssi,
                silent: p.silent,
                wrong_code: p.wrong_code,
                clock_wrong: p.clock_offset != 0,
                copy: p.copy,
                check_number: p.check_number,
                status: p.status.map(|s| match s {
                    Status::Active => "active",
                    Status::Replaced => "replaced",
                }),
            })
            .collect();
        Ok(SimView {
            bluetooth_on: sim(&state)?.bluetooth_on(),
            phones,
        })
    }

    /// A new simulated phone that scans the code now on screen.
    #[tauri::command]
    pub fn sim_add(state: State<'_, AppState>, device_id: String) -> Answer<()> {
        let qr = state
            .lock()
            .engine
            .registration()
            .filter(|r| r.device_id == device_id)
            .map(|r| r.qr_payload.clone());
        let qr = qr.ok_or("that registration is over")?;
        sim(&state)?
            .add_phone(&qr, chrono::Utc::now(), -60)
            .ok_or("the code could not be read")?;
        Ok(())
    }

    #[tauri::command]
    pub fn sim_update(
        state: State<'_, AppState>,
        handle: String,
        rssi: i16,
        silent: bool,
        wrong_code: bool,
        clock_wrong: bool,
    ) -> Answer<()> {
        let sim = sim(&state)?;
        let handle = Handle(handle);
        sim.set_signal(&handle, rssi.clamp(-100, -20));
        sim.update(&handle, |f| {
            f.silent = silent;
            f.wrong_code = wrong_code;
            // An hour behind, as a phone whose clock was set by hand.
            f.clock_offset = if clock_wrong { -3600 } else { 0 };
        });
        Ok(())
    }

    /// Repeats what a phone is sending now, from somewhere else.
    #[tauri::command]
    pub fn sim_copy(state: State<'_, AppState>, handle: String) -> Answer<()> {
        sim(&state)?.copy(&Handle(handle), chrono::Utc::now());
        Ok(())
    }

    #[tauri::command]
    pub fn sim_bluetooth(state: State<'_, AppState>, on: bool) -> Answer<()> {
        sim(&state)?.set_bluetooth(on);
        Ok(())
    }
}
