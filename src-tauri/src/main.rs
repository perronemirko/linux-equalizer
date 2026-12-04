#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod eq;
mod pulse_ctl;
mod store;

use audio::Engine;
use eq::{CompSettings, SharedState, BANDS_HZ, MAX_DB, N_BANDS};
use pulse_ctl::{Dev, VSINK, VSOURCE};
use serde::Serialize;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use store::Preset;
use tauri::{Manager, State};

#[derive(Default)]
struct Session {
    engine: Option<Engine>,
    previous_default: Option<String>,
    virtual_active: bool,
}

struct AppState {
    shared: Arc<SharedState>,
    session: Mutex<Session>,
}

/// Ferma il motore e, se serve, ripristina l'uscita di sistema e rimuove la sink virtuale.
fn teardown(s: &mut Session) {
    s.engine = None;
    if s.virtual_active {
        pulse_ctl::remove_virtual_sink(s.previous_default.as_deref());
        s.virtual_active = false;
    }
    s.previous_default = None;
}

#[derive(Serialize)]
struct Devices {
    sinks: Vec<Dev>,
    sources: Vec<Dev>,
    default_sink: Option<String>,
}

#[derive(Serialize)]
struct Snapshot {
    bands: Vec<f32>,
    gains: Vec<f32>,
    max_db: f32,
    bypass: bool,
    volume_db: f32,
    compressor: CompSettings,
    running: bool,
    peak: f32,
    gain_reduction: f32,
    error: Option<String>,
}

// ----------------------------- dispositivi / motore -----------------------------

#[tauri::command]
fn list_devices(state: State<AppState>) -> Result<Devices, String> {
    let mut sinks = pulse_ctl::list("sinks")?;
    sinks.retain(|d| d.name != VSINK);
    let sources = pulse_ctl::list("sources")?;
    let s = state.session.lock().map_err(|e| e.to_string())?;
    let default_sink = if s.virtual_active {
        s.previous_default.clone()
    } else {
        pulse_ctl::default_sink().filter(|d| d != VSINK)
    };
    Ok(Devices { sinks, sources, default_sink })
}

#[tauri::command]
fn start(
    state: State<AppState>,
    system_mode: bool,
    source: Option<String>,
    sink: Option<String>,
    latency_ms: u32,
) -> Result<(), String> {
    let mut s = state.session.lock().map_err(|e| e.to_string())?;
    teardown(&mut s);

    let prev = pulse_ctl::default_sink().filter(|d| d != VSINK);
    let out_sink = sink
        .filter(|x| !x.is_empty() && x != VSINK)
        .or(prev.clone())
        .ok_or("nessuna uscita selezionata")?;

    let src = if system_mode {
        pulse_ctl::create_virtual_sink()?;
        s.previous_default = prev;
        s.virtual_active = true;
        VSOURCE.to_string()
    } else {
        source
            .filter(|x| !x.is_empty())
            .ok_or("seleziona un ingresso")?
    };

    match Engine::start(state.shared.clone(), src, out_sink, latency_ms.clamp(20, 1000)) {
        Ok(e) => {
            s.engine = Some(e);
            Ok(())
        }
        Err(e) => {
            teardown(&mut s);
            Err(e)
        }
    }
}

#[tauri::command]
fn stop(state: State<AppState>) -> Result<(), String> {
    let mut s = state.session.lock().map_err(|e| e.to_string())?;
    teardown(&mut s);
    Ok(())
}

// ----------------------------- parametri DSP -----------------------------

#[tauri::command]
fn set_gain(state: State<AppState>, band: usize, db: f32) {
    state.shared.set_gain(band, db);
}

#[tauri::command]
fn set_all_gains(state: State<AppState>, gains: Vec<f32>) {
    for (i, g) in gains.iter().take(N_BANDS).enumerate() {
        state.shared.set_gain(i, *g);
    }
}

#[tauri::command]
fn set_bypass(state: State<AppState>, bypass: bool) {
    state.shared.bypass.store(bypass, Relaxed);
}

#[tauri::command]
fn set_volume(state: State<AppState>, db: f32) {
    state.shared.set_volume(db);
}

#[tauri::command]
fn set_compressor(state: State<AppState>, settings: CompSettings) {
    state.shared.set_comp(settings);
}

#[tauri::command]
fn snapshot(state: State<AppState>) -> Snapshot {
    let mut running = false;
    let mut error = None;
    if let Ok(mut s) = state.session.lock() {
        if let Some(e) = &s.engine {
            running = e.is_alive();
            if !running {
                error = e.take_error();
            }
        }
        if s.engine.is_some() && !running {
            teardown(&mut s); // il motore è morto (es. cuffie spente): ripristina l'audio
        }
    }
    Snapshot {
        bands: BANDS_HZ.to_vec(),
        gains: state.shared.gains().to_vec(),
        max_db: MAX_DB,
        bypass: state.shared.bypass.load(Relaxed),
        volume_db: state.shared.volume_db(),
        compressor: state.shared.comp(),
        running,
        peak: state.shared.take_peak(),
        gain_reduction: state.shared.take_gain_reduction(),
        error,
    }
}

// ----------------------------- persistenza -----------------------------

#[tauri::command]
fn save_state(state: State<AppState>) -> Result<(), String> {
    store::save_state(&state.shared)
}

#[tauri::command]
fn get_presets_dir() -> String {
    store::presets_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

#[tauri::command]
fn list_presets() -> Vec<Preset> {
    store::list_presets()
}

/// Salva lo stato corrente (EQ + compressore) come preset.
#[tauri::command]
fn save_preset(state: State<AppState>, name: String) -> Result<Vec<Preset>, String> {
    store::save_preset(&name, &state.shared.gains(), &state.shared.comp())?;
    Ok(store::list_presets())
}

#[tauri::command]
fn delete_preset(name: String) -> Result<Vec<Preset>, String> {
    store::delete_preset(&name)?;
    Ok(store::list_presets())
}

fn main() {
    let shared = Arc::new(SharedState::new());

    // Ricarica l'ultimo stato salvato.
    if let Some(st) = store::load_state() {
        for (i, g) in st.gains.iter().take(N_BANDS).enumerate() {
            shared.set_gain(i, *g);
        }
        shared.set_volume(st.volume_db);
        shared.bypass.store(st.bypass, Relaxed);
        shared.set_comp(st.compressor);
    }

    tauri::Builder::default()
        .manage(AppState {
            shared,
            session: Mutex::new(Session::default()),
        })
        .invoke_handler(tauri::generate_handler![
            list_devices,
            start,
            stop,
            set_gain,
            set_all_gains,
            set_bypass,
            set_volume,
            set_compressor,
            snapshot,
            save_state,
            get_presets_dir,
            list_presets,
            save_preset,
            delete_preset
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let state = window.state::<AppState>();
                let _ = store::save_state(&state.shared);
                let guard = state.session.lock();
                if let Ok(mut s) = guard {
                    teardown(&mut s);
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("errore durante l'avvio di Tauri");
}
