//! Persistenza in ~/.config/linux-equalizer/ (o $XDG_CONFIG_HOME/linux-equalizer/):
//!   presets/<nome>.json   preset dell'utente (EQ + compressore)
//!   state.json            ultimo stato, ricaricato all'avvio

use crate::eq::{CompSettings, SharedState, N_BANDS};
use crate::fx::{FxSaved, FxShared};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
pub struct Preset {
    pub name: String,
    pub gains: Vec<f32>,
    #[serde(default)]
    pub compressor: CompSettings,
    /// Effetti (EQ escluso): salvati solo se almeno uno è attivo.
    #[serde(default)]
    pub fx: Option<std::collections::BTreeMap<String, FxSaved>>,
}

#[derive(Serialize, Deserialize)]
pub struct SavedState {
    #[serde(default)]
    pub gains: Vec<f32>,
    #[serde(default)]
    pub volume_db: f32,
    #[serde(default)]
    pub bypass: bool,
    #[serde(default)]
    pub compressor: CompSettings,
    #[serde(default)]
    pub fx: std::collections::BTreeMap<String, FxSaved>,
}

pub fn config_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("impossibile determinare la cartella di configurazione")?;
    Ok(base.join("linux-equalizer"))
}

pub fn presets_dir() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("presets"))
}

/// Nome file sicuro: niente separatori di percorso né caratteri strani.
fn sanitize(name: &str) -> Result<String, String> {
    let s: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .take(64)
        .collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        Err("nome del preset non valido".into())
    } else {
        Ok(s)
    }
}

fn write_atomic(path: &Path, contents: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents).map_err(|e| format!("scrittura {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rinomina {}: {e}", path.display()))
}

pub fn list_presets() -> Vec<Preset> {
    let Ok(dir) = presets_dir() else { return vec![] };
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            if let Ok(txt) = fs::read_to_string(&path) {
                if let Ok(mut p) = serde_json::from_str::<Preset>(&txt) {
                    p.gains.resize(N_BANDS, 0.0);
                    out.push(p);
                }
            }
        }
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

pub fn save_preset(
    name: &str,
    gains: &[f32],
    comp: &CompSettings,
    fx: Option<&std::collections::BTreeMap<String, FxSaved>>,
) -> Result<(), String> {
    let name: String = name.trim().chars().take(64).collect();
    let file = sanitize(&name)?;
    let dir = presets_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("creazione {}: {e}", dir.display()))?;
    let preset = Preset { name, gains: gains.to_vec(), compressor: *comp, fx: fx.cloned() };
    let json = serde_json::to_string_pretty(&preset).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(format!("{file}.json")), &json)
}

pub fn delete_preset(name: &str) -> Result<(), String> {
    let file = sanitize(name)?;
    let path = presets_dir()?.join(format!("{file}.json"));
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("eliminazione {}: {e}", path.display())),
    }
}

pub fn load_state() -> Option<SavedState> {
    let txt = fs::read_to_string(config_dir().ok()?.join("state.json")).ok()?;
    serde_json::from_str(&txt).ok()
}

pub fn save_state(shared: &SharedState, fx: &FxShared) -> Result<(), String> {
    let dir = config_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("creazione {}: {e}", dir.display()))?;
    let st = SavedState {
        gains: shared.gains().to_vec(),
        volume_db: shared.volume_db(),
        bypass: shared.bypass.load(std::sync::atomic::Ordering::Relaxed),
        compressor: shared.comp(),
        fx: fx.export(),
    };
    let json = serde_json::to_string_pretty(&st).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("state.json"), &json)
}
