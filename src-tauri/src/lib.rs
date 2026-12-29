mod apo;
mod meter;

use apo::{ApoStatus, ApplyResult, CustomPreset, EqState};
use meter::{AudioTelemetry, LoopbackMeter};
use serde::Serialize;
use std::sync::Mutex;
use tauri::State;

struct AppState {
    eq: Mutex<EqState>,
    meter: LoopbackMeter,
}

#[derive(Serialize)]
struct InitialPayload {
    state: EqState,
    apo: ApoStatus,
    apply: ApplyResult,
    devices: Vec<String>,
    active_device: String,
}

#[tauri::command]
fn get_initial_state(app: State<AppState>) -> Result<InitialPayload, String> {
    let state = app.eq.lock().map_err(|e| e.to_string())?.clone();
    let apply = apo::write_apo_config(&state)?;
    let apo_status = apo::check_apo_status();
    let devices = meter::list_output_devices();
    let snap = app.meter.snapshot();
    Ok(InitialPayload {
        state,
        apo: apo_status,
        apply,
        devices,
        active_device: snap.active_device,
    })
}

#[tauri::command]
fn apply_eq(mut next_state: EqState, app: State<AppState>) -> Result<ApplyResult, String> {
    apo::sanitize_state(&mut next_state);
    let res = apo::write_apo_config(&next_state)?;
    apo::save_state(&next_state)?;
    let should_meter = !next_state.power_off && next_state.live_monitor;
    app.meter.set_enabled(should_meter);
    if let Ok(mut guard) = app.eq.lock() {
        *guard = next_state;
    }
    Ok(res)
}

#[tauri::command]
fn set_meter_active(active: bool, app: State<AppState>) {
    let allowed = app
        .eq
        .lock()
        .map(|s| !s.power_off && s.live_monitor)
        .unwrap_or(false);
    app.meter.set_enabled(active && allowed);
}

#[tauri::command]
fn unlink_apo(app: State<AppState>) -> Result<ApoStatus, String> {
    app.meter.set_enabled(false);
    apo::unlink_equalizer_apo()
}

#[tauri::command]
fn get_audio_telemetry(app: State<AppState>) -> AudioTelemetry {
    app.meter.snapshot()
}

#[tauri::command]
fn get_apo_status() -> ApoStatus {
    apo::check_apo_status()
}

#[tauri::command]
fn link_apo() -> Result<ApoStatus, String> {
    apo::link_equalizer_apo()
}

#[tauri::command]
fn open_apo_configurator() -> Result<(), String> {
    apo::open_apo_configurator()
}

#[tauri::command]
fn open_apo_website() -> Result<(), String> {
    apo::open_apo_website()
}

#[tauri::command]
fn list_output_devices() -> Vec<String> {
    meter::list_output_devices()
}

#[tauri::command]
fn save_custom_preset(preset: CustomPreset, app: State<AppState>) -> Result<Vec<CustomPreset>, String> {
    let mut guard = app.eq.lock().map_err(|e| e.to_string())?;
    if let Some(existing) = guard.custom_presets.iter_mut().find(|p| p.id == preset.id) {
        *existing = preset;
    } else {
        guard.custom_presets.push(preset);
    }
    apo::save_state(&guard)?;
    Ok(guard.custom_presets.clone())
}

#[tauri::command]
fn delete_custom_preset(id: String, app: State<AppState>) -> Result<Vec<CustomPreset>, String> {
    let mut guard = app.eq.lock().map_err(|e| e.to_string())?;
    guard.custom_presets.retain(|p| p.id != id);
    apo::save_state(&guard)?;
    Ok(guard.custom_presets.clone())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_state = apo::load_state();
    let _ = apo::write_apo_config(&initial_state);
    let start_meter = !initial_state.power_off && initial_state.live_monitor;
    let meter = LoopbackMeter::start(start_meter);

    tauri::Builder::default()
        .manage(AppState {
            eq: Mutex::new(initial_state),
            meter,
        })
        .invoke_handler(tauri::generate_handler![
            get_initial_state,
            apply_eq,
            set_meter_active,
            get_audio_telemetry,
            get_apo_status,
            link_apo,
            unlink_apo,
            open_apo_configurator,
            open_apo_website,
            list_output_devices,
            save_custom_preset,
            delete_custom_preset,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DJ Deck");
}
