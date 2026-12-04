//! Effetti in cascata. Ogni effetto ha: checkbox (attivo), priorità 1..N (1 = applicato per primo)
//! e una scheda di parametri. Il catalogo qui sotto è l'unica fonte di verità: l'interfaccia
//! genera le schede leggendolo (comando `fx_catalog`), quindi nome, intervalli e default
//! non vanno duplicati nel frontend.
//!
//! Catena globale: preamp -> EQ -> EFFETTI (ordinati per priorità) -> compressore -> volume.

use crate::eq::AtomicF32;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::OnceLock;

pub const N_FX: usize = 11;
pub const MAX_P: usize = 8;

// Indici degli effetti (ordine del catalogo).
const WAH: usize = 0;
const DIST: usize = 1;
const AUTOTUNE: usize = 2;
const CHORUS: usize = 3;
const FLANGER: usize = 4;
const PHASER: usize = 5;
const TREMOLO: usize = 6;
const BITCRUSH: usize = 7;
const RINGMOD: usize = 8;
const DELAY: usize = 9;
const REVERB: usize = 10;

// ---------------------------------------------------------------------------
// Catalogo (metadati)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
pub struct ParamSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    pub unit: &'static str,
    /// Se non vuoto il parametro è una scelta (menu a tendina): il valore è l'indice.
    pub choices: &'static [&'static str],
}

#[derive(Serialize, Clone)]
pub struct EffectSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub default_priority: u32,
    pub params: Vec<ParamSpec>,
}

fn num(
    key: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    step: f32,
    default: f32,
    unit: &'static str,
) -> ParamSpec {
    ParamSpec { key, label, min, max, step, default, unit, choices: &[] }
}

fn choice(
    key: &'static str,
    label: &'static str,
    choices: &'static [&'static str],
    default: usize,
) -> ParamSpec {
    ParamSpec {
        key,
        label,
        min: 0.0,
        max: (choices.len() - 1) as f32,
        step: 1.0,
        default: default as f32,
        unit: "",
        choices,
    }
}

pub fn catalog() -> &'static Vec<EffectSpec> {
    static CATALOG: OnceLock<Vec<EffectSpec>> = OnceLock::new();
    CATALOG.get_or_init(build_catalog)
}

fn build_catalog() -> Vec<EffectSpec> {
    vec![
        EffectSpec {
            id: "wah",
            name: "Wah-Wah",
            description: "Filtro passa-banda risonante che si sposta in frequenza: in modo LFO oscilla da solo (auto-wah), in modo Envelope segue la dinamica del suono come un pedale suonato col tocco.",
            default_priority: 2,
            params: vec![
                choice("mode", "Modalità", &["LFO (auto-wah)", "Envelope (dinamico)"], 0),
                num("rate", "Velocità LFO", 0.1, 8.0, 0.1, 1.5, "Hz"),
                num("min_freq", "Freq. minima", 200.0, 1500.0, 10.0, 400.0, "Hz"),
                num("max_freq", "Freq. massima", 800.0, 4000.0, 10.0, 2200.0, "Hz"),
                num("resonance", "Risonanza (Q)", 1.0, 15.0, 0.5, 5.0, ""),
                num("sensitivity", "Sensibilità (env.)", 0.0, 100.0, 1.0, 50.0, "%"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 100.0, "%"),
            ],
        },
        EffectSpec {
            id: "distortion",
            name: "Distorsore",
            description: "Saturazione con quattro caratteri: morbida (tanh), taglio netto, fold-back e valvolare asimmetrica. Il filtro Tono addolcisce le alte frequenze dopo la distorsione.",
            default_priority: 3,
            params: vec![
                choice("type", "Tipo", &["Soft (tanh)", "Hard clip", "Fold-back", "Valvolare"], 0),
                num("drive", "Drive", 0.0, 40.0, 0.5, 18.0, "dB"),
                num("tone", "Tono", 500.0, 16000.0, 100.0, 6000.0, "Hz"),
                num("level", "Livello", -24.0, 6.0, 0.5, -6.0, "dB"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 100.0, "%"),
            ],
        },
        EffectSpec {
            id: "autotune",
            name: "Auto-Tune",
            description: "Correzione dell'intonazione in tempo reale: rileva la nota (algoritmo YIN) e la sposta sulla più vicina della tonalità scelta. Pensato per UNA voce monofonica: per cantare scegli come ingresso il microfono (modalità manuale). Su musica polifonica non ha senso. Velocità 0 ms = effetto «robotico».",
            default_priority: 1,
            params: vec![
                choice(
                    "key",
                    "Tonalità",
                    &["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"],
                    0,
                ),
                choice(
                    "scale",
                    "Scala",
                    &["Cromatica", "Maggiore", "Minore naturale", "Pentatonica maggiore", "Pentatonica minore", "Blues"],
                    1,
                ),
                num("speed", "Velocità correzione", 0.0, 400.0, 5.0, 40.0, "ms"),
                num("amount", "Intensità", 0.0, 100.0, 1.0, 100.0, "%"),
                num("ref", "Diapason (La4)", 420.0, 460.0, 1.0, 440.0, "Hz"),
                choice("register", "Registro voce", &["Basso (65–400 Hz)", "Medio (80–600 Hz)", "Alto (150–1000 Hz)"], 1),
                num("gate", "Soglia voce", -60.0, -20.0, 1.0, -45.0, "dB"),
            ],
        },
        EffectSpec {
            id: "chorus",
            name: "Chorus",
            description: "Due copie leggermente ritardate e modulate: ispessisce il suono e lo rende più largo.",
            default_priority: 6,
            params: vec![
                num("rate", "Velocità", 0.1, 5.0, 0.1, 0.8, "Hz"),
                num("depth", "Profondità", 0.0, 10.0, 0.1, 3.0, "ms"),
                num("delay", "Ritardo base", 5.0, 30.0, 0.5, 15.0, "ms"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 50.0, "%"),
            ],
        },
        EffectSpec {
            id: "flanger",
            name: "Flanger",
            description: "Ritardo cortissimo modulato con feedback: il caratteristico «risucchio a getto d'aereo».",
            default_priority: 7,
            params: vec![
                num("rate", "Velocità", 0.05, 5.0, 0.05, 0.3, "Hz"),
                num("depth", "Profondità", 0.1, 5.0, 0.1, 2.0, "ms"),
                num("delay", "Ritardo base", 0.5, 5.0, 0.1, 1.5, "ms"),
                num("feedback", "Feedback", -90.0, 90.0, 1.0, 50.0, "%"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 50.0, "%"),
            ],
        },
        EffectSpec {
            id: "phaser",
            name: "Phaser",
            description: "Catena di filtri passa-tutto modulati che crea notch mobili nello spettro.",
            default_priority: 8,
            params: vec![
                num("rate", "Velocità", 0.05, 5.0, 0.05, 0.5, "Hz"),
                num("depth", "Profondità", 0.0, 100.0, 1.0, 80.0, "%"),
                num("stages", "Stadi", 2.0, 12.0, 2.0, 6.0, ""),
                num("feedback", "Feedback", -90.0, 90.0, 1.0, 40.0, "%"),
                num("min_freq", "Freq. minima", 100.0, 1000.0, 10.0, 300.0, "Hz"),
                num("max_freq", "Freq. massima", 1000.0, 8000.0, 50.0, 3000.0, "Hz"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 50.0, "%"),
            ],
        },
        EffectSpec {
            id: "tremolo",
            name: "Tremolo",
            description: "Modulazione periodica del volume. Con Fase stereo > 0 i due canali oscillano sfasati (auto-pan).",
            default_priority: 9,
            params: vec![
                num("rate", "Velocità", 0.5, 20.0, 0.1, 5.0, "Hz"),
                num("depth", "Profondità", 0.0, 100.0, 1.0, 60.0, "%"),
                choice("shape", "Forma d'onda", &["Sinusoide", "Triangolare", "Quadra morbida"], 0),
                num("stereo", "Fase stereo", 0.0, 180.0, 5.0, 0.0, "°"),
            ],
        },
        EffectSpec {
            id: "bitcrusher",
            name: "Bitcrusher",
            description: "Riduce profondità di bit e frequenza di campionamento per un suono lo-fi da console retro.",
            default_priority: 4,
            params: vec![
                num("bits", "Bit", 1.0, 16.0, 1.0, 8.0, ""),
                num("downsample", "Riduzione campionamento", 1.0, 40.0, 1.0, 4.0, "×"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 100.0, "%"),
            ],
        },
        EffectSpec {
            id: "ringmod",
            name: "Ring mod (Robot)",
            description: "Moltiplica il segnale per una portante: voci metalliche da robot e suoni inarmonici.",
            default_priority: 5,
            params: vec![
                num("freq", "Frequenza portante", 20.0, 2000.0, 5.0, 300.0, "Hz"),
                choice("shape", "Forma d'onda", &["Sinusoide", "Quadra", "Triangolare"], 0),
                num("mix", "Mix", 0.0, 100.0, 1.0, 100.0, "%"),
            ],
        },
        EffectSpec {
            id: "delay",
            name: "Delay / Eco",
            description: "Eco con feedback e filtro passa-basso nel ritorno (le ripetizioni si scuriscono). Il modo Ping-pong rimbalza tra sinistra e destra.",
            default_priority: 10,
            params: vec![
                num("time", "Tempo", 20.0, 1500.0, 10.0, 350.0, "ms"),
                num("feedback", "Feedback", 0.0, 95.0, 1.0, 40.0, "%"),
                num("tone", "Tono ripetizioni", 500.0, 12000.0, 100.0, 5000.0, "Hz"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 30.0, "%"),
                choice("mode", "Modo", &["Normale", "Ping-pong"], 0),
            ],
        },
        EffectSpec {
            id: "reverb",
            name: "Riverbero",
            description: "Riverbero stereo a pettini e passa-tutto (stile Freeverb): dalla stanza piccola alla sala.",
            default_priority: 11,
            params: vec![
                num("room", "Dimensione stanza", 0.0, 100.0, 1.0, 60.0, "%"),
                num("damping", "Smorzamento", 0.0, 100.0, 1.0, 40.0, "%"),
                num("predelay", "Pre-delay", 0.0, 100.0, 1.0, 0.0, "ms"),
                num("width", "Larghezza stereo", 0.0, 100.0, 1.0, 100.0, "%"),
                num("mix", "Mix", 0.0, 100.0, 1.0, 25.0, "%"),
            ],
        },
    ]
}

// ---------------------------------------------------------------------------
// Stato condiviso UI <-> thread audio (solo atomici)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct FxState {
    pub enabled: bool,
    pub priority: u32,
    pub params: Vec<f32>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct FxSaved {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub priority: u32,
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
}

pub struct FxShared {
    enabled: [AtomicBool; N_FX],
    priority: [AtomicU32; N_FX],
    params: [[AtomicF32; MAX_P]; N_FX],
    /// Nota MIDI rilevata / di destinazione dell'Auto-Tune (0 = nessuna voce), per l'interfaccia.
    pub at_detected: AtomicF32,
    pub at_target: AtomicF32,
}

impl FxShared {
    pub fn new() -> Self {
        let cat = catalog();
        Self {
            enabled: std::array::from_fn(|_| AtomicBool::new(false)),
            priority: std::array::from_fn(|i| AtomicU32::new(cat[i].default_priority)),
            params: std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    AtomicF32::new(cat[i].params.get(j).map(|p| p.default).unwrap_or(0.0))
                })
            }),
            at_detected: AtomicF32::new(0.0),
            at_target: AtomicF32::new(0.0),
        }
    }

    pub fn set_enabled(&self, i: usize, on: bool) {
        if i < N_FX {
            self.enabled[i].store(on, Relaxed);
        }
    }

    pub fn set_priority(&self, i: usize, p: u32) {
        if i < N_FX {
            self.priority[i].store(p.clamp(1, N_FX as u32), Relaxed);
        }
    }

    pub fn set_priorities(&self, ps: &[u32]) {
        for (i, p) in ps.iter().take(N_FX).enumerate() {
            self.set_priority(i, *p);
        }
    }

    pub fn set_param(&self, i: usize, j: usize, v: f32) {
        if let Some(spec) = catalog().get(i).and_then(|e| e.params.get(j)) {
            if v.is_finite() {
                self.params[i][j].set(v.clamp(spec.min, spec.max));
            }
        }
    }

    pub fn reset_params(&self, i: usize) -> Vec<f32> {
        let mut out = Vec::new();
        if let Some(e) = catalog().get(i) {
            for (j, p) in e.params.iter().enumerate() {
                self.params[i][j].set(p.default);
                out.push(p.default);
            }
        }
        out
    }

    pub fn state(&self) -> Vec<FxState> {
        catalog()
            .iter()
            .enumerate()
            .map(|(i, e)| FxState {
                enabled: self.enabled[i].load(Relaxed),
                priority: self.priority[i].load(Relaxed),
                params: (0..e.params.len()).map(|j| self.params[i][j].get()).collect(),
            })
            .collect()
    }

    pub fn export(&self) -> BTreeMap<String, FxSaved> {
        let mut m = BTreeMap::new();
        for (i, spec) in catalog().iter().enumerate() {
            let mut params = BTreeMap::new();
            for (j, ps) in spec.params.iter().enumerate() {
                params.insert(ps.key.to_string(), self.params[i][j].get());
            }
            m.insert(
                spec.id.to_string(),
                FxSaved {
                    enabled: self.enabled[i].load(Relaxed),
                    priority: self.priority[i].load(Relaxed),
                    params,
                },
            );
        }
        m
    }

    pub fn import(&self, m: &BTreeMap<String, FxSaved>) {
        for (i, spec) in catalog().iter().enumerate() {
            if let Some(s) = m.get(spec.id) {
                self.enabled[i].store(s.enabled, Relaxed);
                if s.priority > 0 {
                    self.set_priority(i, s.priority);
                }
                for (j, ps) in spec.params.iter().enumerate() {
                    if let Some(v) = s.params.get(ps.key) {
                        self.set_param(i, j, *v);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Catena
// ---------------------------------------------------------------------------

trait Fx {
    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], sh: &FxShared);
    fn reset(&mut self);
}

pub struct FxChain {
    fs: f32,
    channels: usize,
    fx: Vec<Box<dyn Fx>>,
    was_on: [bool; N_FX],
}

impl FxChain {
    pub fn new(fs: f32, channels: usize) -> Self {
        // L'ordine deve coincidere con gli indici costanti / il catalogo.
        let fx: Vec<Box<dyn Fx>> = vec![
            Box::new(Wah::new(channels)),
            Box::new(Distortion::new(channels)),
            Box::new(AutoTune::new(channels, fs)),
            Box::new(Chorus::new(channels, fs)),
            Box::new(Flanger::new(channels, fs)),
            Box::new(Phaser::new(channels)),
            Box::new(Tremolo::new()),
            Box::new(Bitcrusher::new(channels)),
            Box::new(RingMod::new()),
            Box::new(Delay::new(channels, fs)),
            Box::new(Reverb::new(fs)),
        ];
        debug_assert_eq!(fx.len(), N_FX);
        let _ = (WAH, DIST, AUTOTUNE, CHORUS, FLANGER, PHASER, TREMOLO, BITCRUSH, RINGMOD, DELAY, REVERB);
        Self { fs, channels, fx, was_on: [false; N_FX] }
    }

    /// Applica in cascata gli effetti attivi, dalla priorità 1 in poi.
    pub fn process(&mut self, data: &mut [f32], sh: &FxShared) {
        let mut order = [(0u32, 0usize); N_FX];
        let mut n = 0;
        for i in 0..N_FX {
            let on = sh.enabled[i].load(Relaxed);
            if on {
                if !self.was_on[i] {
                    self.fx[i].reset(); // all'accensione parte da buffer puliti
                }
                order[n] = (sh.priority[i].load(Relaxed), i);
                n += 1;
            }
            self.was_on[i] = on;
        }
        order[..n].sort_unstable();
        for k in 0..n {
            let i = order[k].1;
            let mut p = [0.0f32; MAX_P];
            for j in 0..MAX_P {
                p[j] = sh.params[i][j].get();
            }
            self.fx[i].process(data, self.channels, self.fs, &p, sh);
        }
    }
}

// ---------------------------------------------------------------------------
// Utilità
// ---------------------------------------------------------------------------

#[inline]
fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
fn one_pole_coef(fc: f32, fs: f32) -> f32 {
    1.0 - (-2.0 * PI * fc / fs).exp()
}

#[inline]
fn advance(phase: &mut f32, inc: f32) {
    *phase += inc;
    if *phase >= 1.0 {
        *phase -= 1.0;
    }
}

/// Linea di ritardo circolare con lettura frazionaria (interpolazione lineare).
/// Dopo `write`, `read(0.0)` restituisce il campione appena scritto.
struct DelayLine {
    buf: Vec<f32>,
    w: usize,
}

impl DelayLine {
    fn new(max_samples: usize) -> Self {
        Self { buf: vec![0.0; max_samples.max(8) + 2], w: 0 }
    }
    fn clear(&mut self) {
        self.buf.iter_mut().for_each(|s| *s = 0.0);
        self.w = 0;
    }
    #[inline]
    fn write(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w += 1;
        if self.w >= self.buf.len() {
            self.w = 0;
        }
    }
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let len = self.buf.len();
        let d = delay.clamp(0.0, (len - 2) as f32);
        let mut pos = self.w as f32 - 1.0 - d;
        if pos < 0.0 {
            pos += len as f32;
        }
        let i0 = (pos.floor() as usize).min(len - 1);
        let frac = pos - i0 as f32;
        let i1 = if i0 + 1 >= len { 0 } else { i0 + 1 };
        self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac
    }
}

// ---------------------------------------------------------------------------
// 1. Wah-Wah  (filtro SVF TPT passa-banda)
// ---------------------------------------------------------------------------

struct Wah {
    lfo: f32,
    env: f32,
    ic1: Vec<f32>,
    ic2: Vec<f32>,
}

impl Wah {
    fn new(ch: usize) -> Self {
        Self { lfo: 0.0, env: 0.0, ic1: vec![0.0; ch], ic2: vec![0.0; ch] }
    }
}

impl Fx for Wah {
    fn reset(&mut self) {
        self.env = 0.0;
        self.ic1.iter_mut().for_each(|s| *s = 0.0);
        self.ic2.iter_mut().for_each(|s| *s = 0.0);
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let mode = p[0].round() as usize;
        let inc = p[1] / fs;
        let fmin = p[2];
        let fmax = p[3].max(fmin + 10.0);
        let q = p[4].max(0.5);
        let sens = p[5];
        let mix = p[6] / 100.0;

        let k = 1.0 / q;
        let comp = 1.0 + q.sqrt(); // compensa la perdita di volume del passa-banda stretto
        let a_att = 1.0 - (-1.0 / (0.005 * fs)).exp();
        let a_rel = 1.0 - (-1.0 / (0.08 * fs)).exp();
        let scale = 2.0 + sens / 100.0 * 30.0;
        let ratio = fmax / fmin;
        let f_lim = fs * 0.45;

        for frame in data.chunks_exact_mut(ch) {
            let pos = if mode == 0 {
                advance(&mut self.lfo, inc);
                0.5 - 0.5 * (2.0 * PI * self.lfo).cos()
            } else {
                let lvl = frame.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                let a = if lvl > self.env { a_att } else { a_rel };
                self.env += a * (lvl - self.env);
                (self.env * scale).min(1.0)
            };
            let fc = (fmin * ratio.powf(pos)).min(f_lim);
            let g = (PI * fc / fs).tan();
            let a1 = 1.0 / (1.0 + g * (g + k));
            let a2 = g * a1;
            let a3 = g * a2;

            for (c, s) in frame.iter_mut().enumerate() {
                let x = *s;
                let v3 = x - self.ic2[c];
                let v1 = a1 * self.ic1[c] + a2 * v3;
                let v2 = self.ic2[c] + a2 * self.ic1[c] + a3 * v3;
                self.ic1[c] = 2.0 * v1 - self.ic1[c];
                self.ic2[c] = 2.0 * v2 - self.ic2[c];
                let wet = v1 * k * comp;
                *s = x * (1.0 - mix) + wet * mix;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Distorsore
// ---------------------------------------------------------------------------

struct Distortion {
    lp1: Vec<f32>,
    lp2: Vec<f32>,
    dc_x: Vec<f32>,
    dc_y: Vec<f32>,
}

impl Distortion {
    fn new(ch: usize) -> Self {
        Self { lp1: vec![0.0; ch], lp2: vec![0.0; ch], dc_x: vec![0.0; ch], dc_y: vec![0.0; ch] }
    }
}

impl Fx for Distortion {
    fn reset(&mut self) {
        for v in [&mut self.lp1, &mut self.lp2, &mut self.dc_x, &mut self.dc_y] {
            v.iter_mut().for_each(|s| *s = 0.0);
        }
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let ty = p[0].round() as usize;
        let drive = db_to_lin(p[1]);
        let a = one_pole_coef(p[2].min(fs * 0.45), fs);
        let level = db_to_lin(p[3]);
        let mix = p[4] / 100.0;

        for frame in data.chunks_exact_mut(ch) {
            for (c, s) in frame.iter_mut().enumerate() {
                let x = *s;
                let d = x * drive;
                let y = match ty {
                    0 => d.tanh(),
                    1 => d.clamp(-1.0, 1.0),
                    2 => {
                        // fold-back triangolare in [-1, 1]
                        let t = (d + 1.0).rem_euclid(4.0);
                        if t < 2.0 { t - 1.0 } else { 3.0 - t }
                    }
                    _ => {
                        // valvolare: semionde asimmetriche
                        if d >= 0.0 { d.tanh() } else { (d * 0.7).tanh() / 0.7 * 0.9 }
                    }
                };
                // blocco DC (l'asimmetria introduce offset)
                let yd = y - self.dc_x[c] + 0.995 * self.dc_y[c];
                self.dc_x[c] = y;
                self.dc_y[c] = yd;
                // tono: passa-basso a 12 dB/ott.
                self.lp1[c] += a * (yd - self.lp1[c]);
                self.lp2[c] += a * (self.lp1[c] - self.lp2[c]);
                let wet = self.lp2[c] * level;
                *s = x * (1.0 - mix) + wet * mix;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Auto-Tune: rilevamento YIN + pitch shifter a linea di ritardo
// ---------------------------------------------------------------------------

const HIST: usize = 4096; // storico (campioni decimati x2)
const YIN_W: usize = 1024; // finestra di analisi (≈43 ms a 24 kHz)
const HOP: usize = 256; // ogni 256 campioni decimati (≈10.7 ms) una nuova stima

const SCALES: [&[i32]; 6] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], // cromatica
    &[0, 2, 4, 5, 7, 9, 11],                 // maggiore
    &[0, 2, 3, 5, 7, 8, 10],                 // minore naturale
    &[0, 2, 4, 7, 9],                        // pentatonica maggiore
    &[0, 3, 5, 7, 10],                       // pentatonica minore
    &[0, 3, 5, 6, 7, 10],                    // blues
];

struct AutoTune {
    hist: Vec<f32>,
    hist_w: usize,
    dec_acc: f32,
    dec_n: u8,
    since_hop: usize,
    scratch: Vec<f32>,
    diff: Vec<f32>,
    midi_hist: [f32; 3],
    midi_n: usize,
    hold: u32,
    target_corr: f32, // correzione desiderata in semitoni
    corr: f32,        // correzione smussata
    phi: f32,         // fase del pitch shifter
    lines: Vec<DelayLine>,
}

impl AutoTune {
    fn new(ch: usize, fs: f32) -> Self {
        Self {
            hist: vec![0.0; HIST],
            hist_w: 0,
            dec_acc: 0.0,
            dec_n: 0,
            since_hop: 0,
            scratch: vec![0.0; HIST],
            diff: vec![1.0; (fs * 0.5 / 65.0).ceil() as usize + 8],
            midi_hist: [0.0; 3],
            midi_n: 0,
            hold: 0,
            target_corr: 0.0,
            corr: 0.0,
            phi: 0.0,
            lines: (0..ch).map(|_| DelayLine::new((0.05 * fs) as usize + 8)).collect(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn detect(
        &mut self,
        fs_d: f32,
        tau_min: usize,
        tau_max: usize,
        gate_db: f32,
        key: i32,
        intervals: &[i32],
        aref: f32,
        sh: &FxShared,
    ) {
        let need = YIN_W + tau_max;
        for k in 0..need {
            self.scratch[k] = self.hist[(self.hist_w + HIST - need + k) % HIST];
        }

        // Gate sul livello: sotto soglia = nessuna voce.
        let mut e = 0.0f32;
        for k in 0..YIN_W {
            e += self.scratch[k] * self.scratch[k];
        }
        let level_db = 10.0 * (e / YIN_W as f32 + 1e-12).log10();

        let mut voiced: Option<f32> = None;
        if level_db > gate_db {
            // YIN: funzione differenza + normalizzazione a media cumulativa.
            self.diff[0] = 1.0;
            let mut cum = 0.0f32;
            for tau in 1..=tau_max {
                let mut s = 0.0f32;
                for j in 0..YIN_W {
                    let d = self.scratch[j] - self.scratch[j + tau];
                    s += d * d;
                }
                cum += s;
                self.diff[tau] = if cum > 1e-12 { s * tau as f32 / cum } else { 1.0 };
            }

            let thr = 0.2;
            let mut found = 0usize;
            let mut tau = tau_min;
            while tau <= tau_max {
                if self.diff[tau] < thr {
                    while tau + 1 <= tau_max && self.diff[tau + 1] < self.diff[tau] {
                        tau += 1;
                    }
                    found = tau;
                    break;
                }
                tau += 1;
            }

            if found > 0 {
                let mut t = found as f32;
                if found > 1 && found < tau_max {
                    let (a, b, c) = (self.diff[found - 1], self.diff[found], self.diff[found + 1]);
                    let den = a - 2.0 * b + c;
                    if den.abs() > 1e-9 {
                        t += (0.5 * (a - c) / den).clamp(-1.0, 1.0);
                    }
                }
                let f0 = fs_d / t;
                voiced = Some(69.0 + 12.0 * (f0 / aref).log2());
            }
        }

        match voiced {
            Some(m) => {
                self.midi_hist[self.midi_n % 3] = m;
                self.midi_n += 1;
                let mf = if self.midi_n >= 3 {
                    let mut a = self.midi_hist;
                    a.sort_by(|x, y| x.partial_cmp(y).unwrap_or(Ordering::Equal));
                    a[1] // mediana di 3: scarta i salti d'ottava isolati
                } else {
                    m
                };
                self.hold = 8;

                // Nota più vicina appartenente alla scala.
                let base = mf.round() as i32;
                let mut best = base;
                let mut best_d = f32::MAX;
                for n in (base - 6)..=(base + 6) {
                    if intervals.contains(&(n - key).rem_euclid(12)) {
                        let d = (n as f32 - mf).abs();
                        if d < best_d {
                            best_d = d;
                            best = n;
                        }
                    }
                }
                self.target_corr = best as f32 - mf;
                sh.at_detected.set(mf);
                sh.at_target.set(best as f32);
            }
            None => {
                if self.hold > 0 {
                    self.hold -= 1; // tiene l'ultima nota per qualche hop (consonanti, respiri)
                } else {
                    self.target_corr = 0.0;
                    self.midi_n = 0;
                    sh.at_detected.set(0.0);
                    sh.at_target.set(0.0);
                }
            }
        }
    }
}

impl Fx for AutoTune {
    fn reset(&mut self) {
        self.hist.iter_mut().for_each(|s| *s = 0.0);
        self.hist_w = 0;
        self.dec_acc = 0.0;
        self.dec_n = 0;
        self.since_hop = 0;
        self.midi_n = 0;
        self.hold = 0;
        self.target_corr = 0.0;
        self.corr = 0.0;
        self.phi = 0.0;
        self.lines.iter_mut().for_each(|l| l.clear());
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], sh: &FxShared) {
        let key = p[0].round() as i32;
        let scale = (p[1].round() as usize).min(SCALES.len() - 1);
        let speed = p[2];
        let amount = p[3] / 100.0;
        let aref = p[4];
        let reg = p[5].round() as usize;
        let gate_db = p[6];

        let (fmin, fmax) = match reg {
            0 => (65.0f32, 400.0f32),
            1 => (80.0, 600.0),
            _ => (150.0, 1000.0),
        };
        let fs_d = fs * 0.5;
        let tau_min = ((fs_d / fmax).floor() as usize).max(2);
        let tau_max = ((fs_d / fmin).ceil() as usize).min(self.diff.len() - 2);
        let coef = if speed <= 0.5 { 1.0 } else { 1.0 - (-1.0 / (speed * 0.001 * fs)).exp() };
        let l = 0.04 * fs; // finestra del pitch shifter (40 ms)
        let intervals = SCALES[scale];
        let ch_f = ch as f32;

        for frame in data.chunks_exact_mut(ch) {
            // 1. Rilevamento su segnale mono decimato x2.
            let mono = frame.iter().sum::<f32>() / ch_f;
            self.dec_acc += mono;
            self.dec_n += 1;
            if self.dec_n >= 2 {
                self.hist[self.hist_w] = self.dec_acc * 0.5;
                self.hist_w = (self.hist_w + 1) % HIST;
                self.dec_acc = 0.0;
                self.dec_n = 0;
                self.since_hop += 1;
                if self.since_hop >= HOP {
                    self.since_hop = 0;
                    self.detect(fs_d, tau_min, tau_max, gate_db, key, intervals, aref, sh);
                }
            }

            // 2. Correzione smussata (velocità di retune), in semitoni.
            self.corr += coef * (self.target_corr * amount - self.corr);
            let ratio = (self.corr / 12.0).exp2();

            // 3. Pitch shifter: due testine di lettura sfasate di mezza finestra.
            let mut dp = (1.0 - ratio) / l;
            if (ratio - 1.0).abs() < 0.002 {
                // a riposo riporta lentamente le testine su un punto a testina singola (no comb filter)
                let nearest = (self.phi * 2.0).round() / 2.0;
                let step = 0.001 / l;
                dp += (nearest - self.phi).clamp(-step, step);
            }
            self.phi = (self.phi + dp).rem_euclid(1.0);
            let phi2 = (self.phi + 0.5).fract();
            let d1 = 2.0 + self.phi * l;
            let d2 = 2.0 + phi2 * l;
            let s = (PI * self.phi).sin();
            let g1 = s * s; // g1 + g2 = 1
            let g2 = 1.0 - g1;

            for (c, x) in frame.iter_mut().enumerate() {
                let line = &mut self.lines[c];
                line.write(*x);
                *x = g1 * line.read(d1) + g2 * line.read(d2);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Chorus
// ---------------------------------------------------------------------------

struct Chorus {
    lines: Vec<DelayLine>,
    phase: f32,
}

impl Chorus {
    fn new(ch: usize, fs: f32) -> Self {
        Self { lines: (0..ch).map(|_| DelayLine::new((0.06 * fs) as usize)).collect(), phase: 0.0 }
    }
}

impl Fx for Chorus {
    fn reset(&mut self) {
        self.lines.iter_mut().for_each(|l| l.clear());
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let inc = p[0] / fs;
        let depth = p[1];
        let base = p[2];
        let mix = p[3] / 100.0;
        let ms = fs / 1000.0;

        for frame in data.chunks_exact_mut(ch) {
            advance(&mut self.phase, inc);
            for (c, s) in frame.iter_mut().enumerate() {
                let ph = (self.phase + c as f32 * 0.25).fract();
                let l1 = (2.0 * PI * ph).sin();
                let l2 = (2.0 * PI * (ph + 0.5)).sin();
                let d1 = (base + depth * l1).max(0.5) * ms;
                let d2 = (base + depth * l2).max(0.5) * ms;
                let x = *s;
                self.lines[c].write(x);
                let wet = 0.5 * (self.lines[c].read(d1) + self.lines[c].read(d2));
                *s = x * (1.0 - mix) + wet * mix;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Flanger
// ---------------------------------------------------------------------------

struct Flanger {
    lines: Vec<DelayLine>,
    phase: f32,
}

impl Flanger {
    fn new(ch: usize, fs: f32) -> Self {
        Self { lines: (0..ch).map(|_| DelayLine::new((0.02 * fs) as usize)).collect(), phase: 0.0 }
    }
}

impl Fx for Flanger {
    fn reset(&mut self) {
        self.lines.iter_mut().for_each(|l| l.clear());
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let inc = p[0] / fs;
        let depth = p[1];
        let base = p[2];
        let fb = (p[3] / 100.0).clamp(-0.9, 0.9);
        let mix = p[4] / 100.0;
        let ms = fs / 1000.0;

        for frame in data.chunks_exact_mut(ch) {
            advance(&mut self.phase, inc);
            for (c, s) in frame.iter_mut().enumerate() {
                let ph = (self.phase + c as f32 * 0.25).fract();
                let lfo = 0.5 + 0.5 * (2.0 * PI * ph).sin();
                let d = (base + depth * lfo) * ms;
                let x = *s;
                let wet = self.lines[c].read(d);
                self.lines[c].write(x + fb * wet);
                *s = x * (1.0 - 0.5 * mix) + wet * (0.5 * mix);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Phaser
// ---------------------------------------------------------------------------

struct Phaser {
    z: Vec<[f32; 12]>,
    fb: Vec<f32>,
    phase: f32,
}

impl Phaser {
    fn new(ch: usize) -> Self {
        Self { z: vec![[0.0; 12]; ch], fb: vec![0.0; ch], phase: 0.0 }
    }
}

impl Fx for Phaser {
    fn reset(&mut self) {
        self.z.iter_mut().for_each(|z| *z = [0.0; 12]);
        self.fb.iter_mut().for_each(|s| *s = 0.0);
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let inc = p[0] / fs;
        let depth = p[1] / 100.0;
        let stages = (p[2].round() as usize).clamp(2, 12);
        let fbk = (p[3] / 100.0).clamp(-0.9, 0.9);
        let fmin = p[4];
        let fmax = p[5].max(fmin + 50.0);
        let mix = p[6] / 100.0;
        let ratio = fmax / fmin;
        let f_lim = fs * 0.45;

        for frame in data.chunks_exact_mut(ch) {
            advance(&mut self.phase, inc);
            let lfo = 0.5 + 0.5 * (2.0 * PI * self.phase).sin();
            let pos = 0.5 + (lfo - 0.5) * depth;
            let f = (fmin * ratio.powf(pos)).min(f_lim);
            let t = (PI * f / fs).tan();
            let a = (t - 1.0) / (t + 1.0);

            for (c, s) in frame.iter_mut().enumerate() {
                let x = *s;
                let mut y = x + fbk * self.fb[c];
                for st in 0..stages {
                    let out = a * y + self.z[c][st];
                    self.z[c][st] = y - a * out;
                    y = out;
                }
                self.fb[c] = y;
                *s = x * (1.0 - 0.5 * mix) + y * (0.5 * mix);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 7. Tremolo / auto-pan
// ---------------------------------------------------------------------------

struct Tremolo {
    phase: f32,
}

impl Tremolo {
    fn new() -> Self {
        Self { phase: 0.0 }
    }
}

impl Fx for Tremolo {
    fn reset(&mut self) {
        self.phase = 0.0;
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let inc = p[0] / fs;
        let depth = p[1] / 100.0;
        let shape = p[2].round() as usize;
        let stereo = p[3] / 360.0;

        for frame in data.chunks_exact_mut(ch) {
            advance(&mut self.phase, inc);
            for (c, s) in frame.iter_mut().enumerate() {
                let ph = (self.phase + c as f32 * stereo).fract();
                let lfo = match shape {
                    0 => 0.5 - 0.5 * (2.0 * PI * ph).cos(),
                    1 => 1.0 - (2.0 * ph - 1.0).abs(),
                    _ => 0.5 + 0.5 * (4.0 * (2.0 * PI * ph).sin()).tanh(),
                };
                *s *= 1.0 - depth * (1.0 - lfo);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 8. Bitcrusher
// ---------------------------------------------------------------------------

struct Bitcrusher {
    held: Vec<f32>,
    cnt: u32,
}

impl Bitcrusher {
    fn new(ch: usize) -> Self {
        Self { held: vec![0.0; ch], cnt: 0 }
    }
}

impl Fx for Bitcrusher {
    fn reset(&mut self) {
        self.held.iter_mut().for_each(|s| *s = 0.0);
        self.cnt = 0;
    }

    fn process(&mut self, data: &mut [f32], ch: usize, _fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let bits = p[0].round().clamp(1.0, 16.0);
        let factor = (p[1].round() as u32).max(1);
        let mix = p[2] / 100.0;
        let levels = 2f32.powf(bits - 1.0);

        for frame in data.chunks_exact_mut(ch) {
            if self.cnt == 0 {
                for (c, s) in frame.iter().enumerate() {
                    self.held[c] = (*s * levels).round() / levels;
                }
            }
            self.cnt = (self.cnt + 1) % factor;
            for (c, s) in frame.iter_mut().enumerate() {
                *s = *s * (1.0 - mix) + self.held[c] * mix;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 9. Ring modulator (Robot)
// ---------------------------------------------------------------------------

struct RingMod {
    phase: f32,
}

impl RingMod {
    fn new() -> Self {
        Self { phase: 0.0 }
    }
}

impl Fx for RingMod {
    fn reset(&mut self) {
        self.phase = 0.0;
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let inc = p[0] / fs;
        let shape = p[1].round() as usize;
        let mix = p[2] / 100.0;

        for frame in data.chunks_exact_mut(ch) {
            advance(&mut self.phase, inc);
            let car = match shape {
                0 => (2.0 * PI * self.phase).sin(),
                1 => if self.phase < 0.5 { 1.0 } else { -1.0 },
                _ => 1.0 - 4.0 * (self.phase - 0.5).abs() * -1.0 - 2.0,
            };
            for s in frame.iter_mut() {
                let x = *s;
                *s = x * (1.0 - mix) + x * car * mix;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 10. Delay / eco
// ---------------------------------------------------------------------------

struct Delay {
    lines: Vec<DelayLine>,
    lp: Vec<f32>,
    cur: f32,
}

impl Delay {
    fn new(ch: usize, fs: f32) -> Self {
        Self {
            lines: (0..ch).map(|_| DelayLine::new((1.5 * fs) as usize + 8)).collect(),
            lp: vec![0.0; ch],
            cur: 0.0,
        }
    }
}

impl Fx for Delay {
    fn reset(&mut self) {
        self.lines.iter_mut().for_each(|l| l.clear());
        self.lp.iter_mut().for_each(|s| *s = 0.0);
        self.cur = 0.0;
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        let target = p[0] * fs / 1000.0;
        let fb = (p[1] / 100.0).clamp(0.0, 0.95);
        let a = one_pole_coef(p[2].min(fs * 0.45), fs);
        let mix = p[3] / 100.0;
        let n = ch.min(8);
        let ping_pong = p[4] > 0.5 && n >= 2;
        let smooth = 1.0 - (-1.0 / (0.05 * fs)).exp(); // evita glitch quando cambia il tempo

        if self.cur < 1.0 {
            self.cur = target;
        }

        for frame in data.chunks_exact_mut(ch) {
            self.cur += smooth * (target - self.cur);
            let mut wet = [0.0f32; 8];
            for c in 0..n {
                wet[c] = self.lines[c].read(self.cur);
            }
            for c in 0..n {
                let src = if ping_pong { wet[(c + 1) % n] } else { wet[c] };
                self.lp[c] += a * (src - self.lp[c]);
                let x = frame[c];
                self.lines[c].write(x + fb * self.lp[c]);
                frame[c] = x * (1.0 - mix) + wet[c] * mix;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 11. Riverbero (Freeverb)
// ---------------------------------------------------------------------------

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

struct Reverb {
    combs: Vec<Vec<Comb>>,
    aps: Vec<Vec<Allpass>>,
    pre: Vec<DelayLine>,
}

impl Reverb {
    fn new(fs: f32) -> Self {
        const COMB: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const AP: [usize; 4] = [556, 441, 341, 225];
        let scale = fs / 44100.0;
        let size = |n: usize, spread: usize| (((n + spread) as f32 * scale) as usize).max(8);
        let combs = (0..2)
            .map(|c| {
                COMB.iter()
                    .map(|&n| Comb { buf: vec![0.0; size(n, c * 23)], idx: 0, store: 0.0 })
                    .collect()
            })
            .collect();
        let aps = (0..2)
            .map(|c| AP.iter().map(|&n| Allpass { buf: vec![0.0; size(n, c * 23)], idx: 0 }).collect())
            .collect();
        let pre = (0..2).map(|_| DelayLine::new((0.11 * fs) as usize)).collect();
        Self { combs, aps, pre }
    }
}

impl Fx for Reverb {
    fn reset(&mut self) {
        for bank in &mut self.combs {
            for c in bank.iter_mut() {
                c.buf.iter_mut().for_each(|s| *s = 0.0);
                c.store = 0.0;
                c.idx = 0;
            }
        }
        for bank in &mut self.aps {
            for a in bank.iter_mut() {
                a.buf.iter_mut().for_each(|s| *s = 0.0);
                a.idx = 0;
            }
        }
        self.pre.iter_mut().for_each(|l| l.clear());
    }

    fn process(&mut self, data: &mut [f32], ch: usize, fs: f32, p: &[f32; MAX_P], _sh: &FxShared) {
        if ch != 2 {
            return; // il riverbero è stereo
        }
        let room = p[0] / 100.0;
        let damp = p[1] / 100.0;
        let pre_d = (p[2] * fs / 1000.0).max(1.0);
        let width = p[3] / 100.0;
        let mix = p[4] / 100.0;

        let fb = room * 0.28 + 0.7;
        let d1 = damp * 0.4;
        let d2 = 1.0 - d1;
        let wet1 = width * 0.5 + 0.5;
        let wet2 = (1.0 - width) * 0.5;

        for frame in data.chunks_exact_mut(2) {
            let l = frame[0];
            let r = frame[1];
            self.pre[0].write(l);
            self.pre[1].write(r);
            let input = (self.pre[0].read(pre_d) + self.pre[1].read(pre_d)) * 0.015;

            let mut out = [0.0f32; 2];
            for c in 0..2 {
                let mut sum = 0.0f32;
                for comb in self.combs[c].iter_mut() {
                    let o = comb.buf[comb.idx];
                    comb.store = o * d2 + comb.store * d1;
                    if comb.store.abs() < 1e-18 {
                        comb.store = 0.0; // evita i denormali
                    }
                    comb.buf[comb.idx] = input + comb.store * fb;
                    comb.idx += 1;
                    if comb.idx >= comb.buf.len() {
                        comb.idx = 0;
                    }
                    sum += o;
                }
                for ap in self.aps[c].iter_mut() {
                    let b = ap.buf[ap.idx];
                    let o = -sum + b;
                    ap.buf[ap.idx] = sum + b * 0.5;
                    ap.idx += 1;
                    if ap.idx >= ap.buf.len() {
                        ap.idx = 0;
                    }
                    sum = o;
                }
                out[c] = sum;
            }

            let wl = out[0] * wet1 + out[1] * wet2;
            let wr = out[1] * wet1 + out[0] * wet2;
            frame[0] = l * (1.0 - mix) + wl * 3.0 * mix;
            frame[1] = r * (1.0 - mix) + wr * 3.0 * mix;
        }
    }
}
