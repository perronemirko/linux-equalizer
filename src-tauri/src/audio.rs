//! Motore audio basato sull'API "simple" di PulseAudio (funziona anche su PipeWire
//! tramite pipewire-pulse): legge da una sorgente, applica la catena DSP, scrive su
//! una sink. Il server si occupa di resampling, conversione di formato e Bluetooth;
//! lettura e scrittura bloccanti in un unico thread danno il controllo di flusso
//! senza ring buffer.
//! Catena: preamp -> EQ -> EFFETTI (fx) -> compressore -> volume.

use crate::eq::{Equalizer, SharedState};
use crate::fx::{FxChain, FxShared};
use libpulse_binding::def::BufferAttr;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

const RATE: u32 = 48_000;
const CHANNELS: u8 = 2;
const CHUNK_MS: u32 = 10;

pub struct Engine {
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
}

impl Engine {
    pub fn start(
        shared: Arc<SharedState>,
        fx: Arc<FxShared>,
        source: String,
        sink: String,
        latency_ms: u32,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let error = Arc::new(Mutex::new(None));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        let (stop2, alive2, error2) = (stop.clone(), alive.clone(), error.clone());
        thread::spawn(move || {
            match open_streams(&source, &sink, latency_ms) {
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
                Ok((rec, play)) => {
                    let _ = ready_tx.send(Ok(()));
                    if let Err(e) = run(&rec, &play, &shared, &fx, &stop2) {
                        if let Ok(mut g) = error2.lock() {
                            *g = Some(e);
                        }
                    }
                }
            }
            alive2.store(false, Relaxed);
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self { stop, alive, error }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("il thread audio è terminato inaspettatamente".into()),
        }
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Relaxed)
    }

    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Il thread esce da solo al prossimo ciclo (≈10 ms).
        self.stop.store(true, Relaxed);
    }
}

fn open_streams(source: &str, sink: &str, latency_ms: u32) -> Result<(Simple, Simple), String> {
    let spec = Spec { format: Format::F32le, channels: CHANNELS, rate: RATE };
    if !spec.is_valid() {
        return Err("specifica audio non valida".into());
    }
    let bytes_per_ms = RATE / 1000 * CHANNELS as u32 * 4;

    let rec_attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: CHUNK_MS * bytes_per_ms,
    };
    let play_attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: latency_ms * bytes_per_ms,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: u32::MAX,
    };

    let rec = Simple::new(
        None,
        "Linux Equalizer",
        Direction::Record,
        Some(source),
        "EQ ingresso",
        &spec,
        None,
        Some(&rec_attr),
    )
    .map_err(|e| format!("ingresso «{source}»: {e}"))?;

    let play = Simple::new(
        None,
        "Linux Equalizer",
        Direction::Playback,
        Some(sink),
        "EQ uscita",
        &spec,
        None,
        Some(&play_attr),
    )
    .map_err(|e| format!("uscita «{sink}»: {e}"))?;

    Ok((rec, play))
}

fn run(
    rec: &Simple,
    play: &Simple,
    shared: &Arc<SharedState>,
    fx: &Arc<FxShared>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut eq = Equalizer::new(RATE, CHANNELS as usize);
    let mut chain = FxChain::new(RATE as f32, CHANNELS as usize);
    let n = (RATE / 1000 * CHUNK_MS) as usize * CHANNELS as usize;
    let mut bytes = vec![0u8; n * 4];
    let mut samples = vec![0f32; n];

    while !stop.load(Relaxed) {
        rec.read(&mut bytes).map_err(|e| format!("lettura: {e}"))?;
        for (s, b) in samples.iter_mut().zip(bytes.chunks_exact(4)) {
            *s = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
        eq.process_bands(&mut samples, shared);
        chain.process(&mut samples, fx);
        eq.process_tail(&mut samples, shared);
        for (s, b) in samples.iter().zip(bytes.chunks_exact_mut(4)) {
            b.copy_from_slice(&s.to_le_bytes());
        }
        play.write(&bytes).map_err(|e| format!("scrittura: {e}"))?;
    }
    Ok(())
}
