//! DSP: EQ grafico a 31 bande (1/3 d'ottava ISO, 20 Hz - 20 kHz, biquad peaking RBJ),
//! compressore stereo-linked con soft knee e volume master.
//! Catena: preamp -> EQ -> compressore -> volume -> clamp.

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub const N_BANDS: usize = 31;
pub const BANDS_HZ: [f32; N_BANDS] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];
pub const MAX_DB: f32 = 12.0;
/// Q per una banda di 1/3 d'ottava: 1 / (2 * sinh(ln2/2 * 1/3)).
const Q: f32 = 4.318;

// ---------------------------------------------------------------------------
// Atomici
// ---------------------------------------------------------------------------

pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
    /// Mantiene il massimo (per i meter): letto e azzerato da `take`.
    pub fn max_hold(&self, v: f32) {
        if v > self.get() {
            self.set(v);
        }
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0f32.to_bits(), Relaxed))
    }
}

// ---------------------------------------------------------------------------
// Impostazioni del compressore
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CompSettings {
    pub enabled: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub knee_db: f32,
    pub makeup_db: f32,
}

impl Default for CompSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.0,
            attack_ms: 10.0,
            release_ms: 120.0,
            knee_db: 6.0,
            makeup_db: 0.0,
        }
    }
}

impl CompSettings {
    fn clamped(mut self) -> Self {
        self.threshold_db = self.threshold_db.clamp(-60.0, 0.0);
        self.ratio = self.ratio.clamp(1.0, 20.0);
        self.attack_ms = self.attack_ms.clamp(0.1, 200.0);
        self.release_ms = self.release_ms.clamp(5.0, 2000.0);
        self.knee_db = self.knee_db.clamp(0.0, 24.0);
        self.makeup_db = self.makeup_db.clamp(0.0, 24.0);
        self
    }
}

struct CompParams {
    enabled: AtomicBool,
    threshold_db: AtomicF32,
    ratio: AtomicF32,
    attack_ms: AtomicF32,
    release_ms: AtomicF32,
    knee_db: AtomicF32,
    makeup_db: AtomicF32,
}

impl CompParams {
    fn new() -> Self {
        let d = CompSettings::default();
        Self {
            enabled: AtomicBool::new(d.enabled),
            threshold_db: AtomicF32::new(d.threshold_db),
            ratio: AtomicF32::new(d.ratio),
            attack_ms: AtomicF32::new(d.attack_ms),
            release_ms: AtomicF32::new(d.release_ms),
            knee_db: AtomicF32::new(d.knee_db),
            makeup_db: AtomicF32::new(d.makeup_db),
        }
    }
    fn get(&self) -> CompSettings {
        CompSettings {
            enabled: self.enabled.load(Relaxed),
            threshold_db: self.threshold_db.get(),
            ratio: self.ratio.get(),
            attack_ms: self.attack_ms.get(),
            release_ms: self.release_ms.get(),
            knee_db: self.knee_db.get(),
            makeup_db: self.makeup_db.get(),
        }
    }
    fn set(&self, s: CompSettings) {
        let s = s.clamped();
        self.enabled.store(s.enabled, Relaxed);
        self.threshold_db.set(s.threshold_db);
        self.ratio.set(s.ratio);
        self.attack_ms.set(s.attack_ms);
        self.release_ms.set(s.release_ms);
        self.knee_db.set(s.knee_db);
        self.makeup_db.set(s.makeup_db);
    }
}

// ---------------------------------------------------------------------------
// Stato condiviso UI <-> thread audio (solo atomici, nessun lock)
// ---------------------------------------------------------------------------

pub struct SharedState {
    gains: [AtomicF32; N_BANDS],
    pub bypass: AtomicBool,
    volume_db: AtomicF32,
    comp: CompParams,
    peak: AtomicF32,
    gain_reduction: AtomicF32,
}

impl SharedState {
    pub fn new() -> Self {
        Self {
            gains: std::array::from_fn(|_| AtomicF32::new(0.0)),
            bypass: AtomicBool::new(false),
            volume_db: AtomicF32::new(0.0),
            comp: CompParams::new(),
            peak: AtomicF32::new(0.0),
            gain_reduction: AtomicF32::new(0.0),
        }
    }
    pub fn gain(&self, i: usize) -> f32 {
        self.gains[i].get()
    }
    pub fn set_gain(&self, i: usize, db: f32) {
        if i < N_BANDS {
            self.gains[i].set(db.clamp(-MAX_DB, MAX_DB));
        }
    }
    pub fn gains(&self) -> [f32; N_BANDS] {
        std::array::from_fn(|i| self.gain(i))
    }
    pub fn volume_db(&self) -> f32 {
        self.volume_db.get()
    }
    pub fn set_volume(&self, db: f32) {
        self.volume_db.set(db.clamp(-60.0, 6.0));
    }
    pub fn comp(&self) -> CompSettings {
        self.comp.get()
    }
    pub fn set_comp(&self, s: CompSettings) {
        self.comp.set(s);
    }
    pub fn take_peak(&self) -> f32 {
        self.peak.take()
    }
    pub fn take_gain_reduction(&self) -> f32 {
        self.gain_reduction.take()
    }
}

// ---------------------------------------------------------------------------
// Biquad
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

fn peaking(fs: f32, f0: f32, gain_db: f32) -> Coeffs {
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * f0 / fs;
    let (sin, cos) = w0.sin_cos();
    let alpha = sin / (2.0 * Q);
    let a0 = 1.0 + alpha / a;
    Coeffs {
        b0: (1.0 + alpha * a) / a0,
        b1: (-2.0 * cos) / a0,
        b2: (1.0 - alpha * a) / a0,
        a1: (-2.0 * cos) / a0,
        a2: (1.0 - alpha / a) / a0,
    }
}

/// Modulo quadro della risposta in frequenza del biquad alla pulsazione `w` (rad/campione).
fn mag_sq(c: &Coeffs, w: f32) -> f32 {
    let (s1, c1) = w.sin_cos();
    let (s2, c2) = (2.0 * w).sin_cos();
    let nr = c.b0 + c.b1 * c1 + c.b2 * c2;
    let ni = -(c.b1 * s1 + c.b2 * s2);
    let dr = 1.0 + c.a1 * c1 + c.a2 * c2;
    let di = -(c.a1 * s1 + c.a2 * s2);
    (nr * nr + ni * ni) / (dr * dr + di * di)
}

#[derive(Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    /// Direct Form II Transposed.
    #[inline]
    fn run(&mut self, c: &Coeffs, x: f32) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

// ---------------------------------------------------------------------------
// Compressore
// ---------------------------------------------------------------------------

struct Compressor {
    /// Riduzione di guadagno corrente in dB (<= 0), già smussata.
    gr_db: f32,
}

impl Compressor {
    fn process(
        &mut self,
        data: &mut [f32],
        channels: usize,
        fs: f32,
        p: &CompSettings,
        sh: &SharedState,
    ) {
        let att = (-1.0 / (p.attack_ms * 0.001 * fs)).exp();
        let rel = (-1.0 / (p.release_ms * 0.001 * fs)).exp();
        let (t, r, w) = (p.threshold_db, p.ratio, p.knee_db);
        let mut max_gr = 0.0f32;

        for frame in data.chunks_exact_mut(channels) {
            // Rilevatore stereo-linked: picco tra i canali.
            let level = frame.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let x = 20.0 * level.max(1e-6).log10();
            let over = x - t;

            // Curva statica con soft knee (Giannoulis et al.).
            let y = if w < 0.01 {
                if over <= 0.0 { x } else { t + over / r }
            } else if 2.0 * over < -w {
                x
            } else if 2.0 * over.abs() <= w {
                let d = over + w / 2.0;
                x + (1.0 / r - 1.0) * d * d / (2.0 * w)
            } else {
                t + over / r
            };

            let target = y - x; // <= 0
            let coef = if target < self.gr_db { att } else { rel };
            self.gr_db = coef * self.gr_db + (1.0 - coef) * target;

            let g = 10f32.powf((self.gr_db + p.makeup_db) / 20.0);
            for s in frame.iter_mut() {
                *s *= g;
            }
            max_gr = max_gr.max(-self.gr_db);
        }
        sh.gain_reduction.max_hold(max_gr);
    }
}

// ---------------------------------------------------------------------------
// Catena completa
// ---------------------------------------------------------------------------

pub struct Equalizer {
    fs: f32,
    channels: usize,
    coeffs: [Coeffs; N_BANDS],
    active: [bool; N_BANDS],
    last: [f32; N_BANDS],
    state: Vec<[BiquadState; N_BANDS]>,
    preamp: f32,
    comp: Compressor,
}

impl Equalizer {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let mut eq = Self {
            fs: sample_rate as f32,
            channels,
            coeffs: [Coeffs::default(); N_BANDS],
            active: [false; N_BANDS],
            // NaN forza il ricalcolo alla prima chiamata
            last: [f32::NAN; N_BANDS],
            state: vec![[BiquadState::default(); N_BANDS]; channels],
            preamp: 1.0,
            comp: Compressor { gr_db: 0.0 },
        };
        eq.refresh(&[0.0; N_BANDS]);
        eq
    }

    fn refresh(&mut self, gains: &[f32; N_BANDS]) {
        let mut changed = false;
        for b in 0..N_BANDS {
            if gains[b] != self.last[b] {
                self.last[b] = gains[b];
                // Le bande troppo vicine a Nyquist (es. 20 kHz a 44.1 kHz) vengono saltate.
                self.active[b] = gains[b].abs() > 0.01 && BANDS_HZ[b] < self.fs * 0.49;
                self.coeffs[b] = peaking(self.fs, BANDS_HZ[b], gains[b]);
                changed = true;
            }
        }
        if changed {
            // Preamp automatico: con bande a 1/3 d'ottava i boost adiacenti si sommano,
            // quindi si misura la risposta combinata sul centro di ogni banda.
            let mut max_db = 0.0f32;
            for &f in BANDS_HZ.iter().filter(|&&f| f < self.fs * 0.49) {
                let w = 2.0 * PI * f / self.fs;
                let mut db = 0.0f32;
                for k in 0..N_BANDS {
                    if self.active[k] {
                        db += 10.0 * mag_sq(&self.coeffs[k], w).max(1e-12).log10();
                    }
                }
                max_db = max_db.max(db);
            }
            self.preamp = 10f32.powf(-max_db / 20.0);
        }
    }

    /// Preamp + EQ: prima parte della catena (gli effetti si inseriscono dopo).
    pub fn process_bands(&mut self, data: &mut [f32], shared: &SharedState) {
        let gains = shared.gains();
        self.refresh(&gains);

        if !shared.bypass.load(Relaxed) {
            for frame in data.chunks_exact_mut(self.channels) {
                for (ch, s) in frame.iter_mut().enumerate() {
                    let mut x = *s * self.preamp;
                    for b in 0..N_BANDS {
                        if self.active[b] {
                            x = self.state[ch][b].run(&self.coeffs[b], x);
                        }
                    }
                    *s = x;
                }
            }
        }
    }

    /// Compressore + volume master + clamp: ultima parte della catena.
    pub fn process_tail(&mut self, data: &mut [f32], shared: &SharedState) {
        let cs = shared.comp();
        if !shared.bypass.load(Relaxed) && cs.enabled {
            self.comp.process(data, self.channels, self.fs, &cs, shared);
        } else {
            self.comp.gr_db = 0.0;
        }

        // Volume master (sempre attivo, anche in bypass) e protezione dal clipping.
        let vdb = shared.volume_db();
        let vol = if vdb <= -59.9 { 0.0 } else { 10f32.powf(vdb / 20.0) };
        let mut peak = 0.0f32;
        for s in data.iter_mut() {
            *s = (*s * vol).clamp(-1.0, 1.0);
            peak = peak.max(s.abs());
        }
        shared.peak.max_hold(peak);
    }
}
