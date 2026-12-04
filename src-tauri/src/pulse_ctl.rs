//! Gestione dei dispositivi tramite `pactl` (presente con PulseAudio e con pipewire-pulse).

use serde::Serialize;
use std::process::Command;

pub const VSINK: &str = "eq_in";
pub const VSOURCE: &str = "eq_in.monitor";

#[derive(Serialize, Clone)]
pub struct Dev {
    pub name: String,
    pub description: String,
}

fn pactl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("pactl")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| {
            format!("impossibile eseguire pactl ({e}). Installa pulseaudio-utils o pipewire-pulse")
        })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// `kind` = "sinks" | "sources"
pub fn list(kind: &str) -> Result<Vec<Dev>, String> {
    if let Ok(out) = pactl(&["--format=json", "list", kind]) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&out) {
            if let Some(arr) = v.as_array() {
                return Ok(arr
                    .iter()
                    .filter_map(|d| {
                        let name = d.get("name")?.as_str()?.to_string();
                        let description = d
                            .get("description")
                            .and_then(|x| x.as_str())
                            .unwrap_or(&name)
                            .to_string();
                        Some(Dev { name, description })
                    })
                    .collect());
            }
        }
    }
    // Fallback per pactl vecchi (< 16): formato tabulato senza descrizione.
    let out = pactl(&["list", "short", kind])?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            p.next()?;
            let name = p.next()?.to_string();
            Some(Dev { description: name.clone(), name })
        })
        .collect())
}

pub fn default_sink() -> Option<String> {
    if let Ok(s) = pactl(&["get-default-sink"]) {
        let s = s.trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    pactl(&["info"]).ok()?.lines().find_map(|l| {
        l.strip_prefix("Default Sink:").map(|x| x.trim().to_string())
    })
}

/// Crea la sink virtuale "Equalizer" (se manca) e la imposta come predefinita.
pub fn create_virtual_sink() -> Result<(), String> {
    let exists = list("sinks")?.iter().any(|d| d.name == VSINK);
    if !exists {
        pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={VSINK}"),
            "sink_properties=device.description=Equalizer",
        ])?;
    }
    pactl(&["set-default-sink", VSINK])?;
    Ok(())
}

/// Ripristina la sink predefinita e scarica la sink virtuale.
pub fn remove_virtual_sink(restore: Option<&str>) {
    if let Some(s) = restore {
        let _ = pactl(&["set-default-sink", s]);
    }
    if let Ok(out) = pactl(&["list", "short", "modules"]) {
        let wanted = format!("sink_name={VSINK}");
        for line in out.lines() {
            let mut p = line.split('\t');
            let id = p.next();
            let name = p.next();
            let args = p.next().unwrap_or("");
            if name == Some("module-null-sink") && args.split_whitespace().any(|a| a == wanted) {
                if let Some(id) = id {
                    let _ = pactl(&["unload-module", id]);
                }
            }
        }
    }
}
