# Linux Equalizer (Rust + Tauri v2)

Equalizzatore grafico a **31 bande a 1/3 d'ottava** (ISO, 20 Hz – 20 kHz, ±12 dB) con DSP in Rust
(filtri peaking biquad con Q≈4.3, preamp automatico calcolato sulla risposta combinata)
e interfaccia Tauri. Funziona con **PipeWire** (via `pipewire-pulse`) e PulseAudio, quindi
anche con le **cuffie Bluetooth**.

```
ui/                      frontend (HTML/CSS/JS, nessun bundler)
src-tauri/src/eq.rs      DSP: biquad + stato condiviso lock-free (atomici)
src-tauri/src/audio.rs   libpulse-simple: sorgente → EQ → sink (thread unico, I/O bloccante)
src-tauri/src/pulse_ctl.rs  elenco dispositivi e sink virtuale tramite `pactl`
src-tauri/src/store.rs   preset e stato su disco (~/.config/linux-equalizer/)
src-tauri/src/main.rs    comandi Tauri
```

## Dipendenze (Debian/Ubuntu)

```bash
sudo apt install build-essential pkg-config libpulse-dev libssl-dev pulseaudio-utils \
  libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev
cargo install tauri-cli --version "^2" --locked
```
`pactl` arriva da `pulseaudio-utils` (con PipeWire serve comunque, insieme a `pipewire-pulse`).
Fedora: `pulseaudio-libs-devel webkit2gtk4.1-devel openssl-devel`. Arch: `libpulse webkit2gtk-4.1`.

## Avvio

```bash
cargo tauri dev        # sviluppo
cargo tauri build      # pacchetti .deb / .AppImage in src-tauri/target/release/bundle
```

## Uso (consigliato: "Equalizza tutto l'audio del sistema")

1. Collega le cuffie Bluetooth e scegli **Uscita** = le tue cuffie (di solito è già selezionata).
2. Premi **Avvia**. L'app crea la sink virtuale «Equalizer», la imposta come predefinita e manda
   l'audio filtrato alle cuffie. Premendo **Ferma** (o chiudendo l'app) ripristina l'uscita di prima.
3. Muovi gli slider: doppio click su uno slider = 0 dB.

Il microfono delle cuffie non viene mai aperto, quindi restano in profilo A2DP (stereo, alta qualità).

## Preset, compressore, volume

- **Preset**: 14 predefiniti (Flat, Bassi, Voce, Acuti, Loudness, Rock, Pop, Jazz, Classica,
  Elettronica, Hip-Hop, Parlato/Podcast, Taglio bassi, Notte). Scrivi un nome e premi **Salva**
  per creare il tuo preset (EQ + impostazioni del compressore); scrivendo lo stesso nome lo
  sovrascrivi. **Elimina** chiede una seconda pressione di conferma.
- **Dove sono salvati**: `~/.config/linux-equalizer/presets/<nome>.json` (oppure
  `$XDG_CONFIG_HOME/linux-equalizer/`). Sono file JSON leggibili: li puoi copiare, versionare o
  modificare a mano. La cartella viene riletta a ogni avvio.
- **Ultimo stato**: EQ, compressore, volume e bypass vengono salvati in
  `~/.config/linux-equalizer/state.json` e ripristinati all'avvio.
- **Rotella del mouse**: su qualsiasi slider (bande, volume, compressore) una tacca = un passo;
  Shift = passo ×5. Doppio click = valore predefinito (0 dB per EQ e volume).
  La rotella funziona anche sui menu a tendina (preset, uscita, ingresso, buffer): una tacca = voce
  successiva/precedente, e il preset viene applicato subito.
- **Volume** (in alto): −60 … +6 dB, al minimo è muto. Resta attivo anche con il bypass.
- **Compressione**: soglia, rapporto, attacco, rilascio, ginocchio (soft knee) e guadagno di
  recupero, con curva di trasferimento e indicatore della riduzione di guadagno. Compressore
  stereo-linked, posto dopo l'EQ e prima del volume.

## Problemi comuni

- **Silenzio o errore «uscita …»**: premi ↻ e riseleziona le cuffie; devono essere connesse e in A2DP.
- **Gracchia / scatti**: aumenta *Buffer* (150–300 ms). Il Bluetooth ha già 100–250 ms di latenza
  propria; con video usa un buffer basso e prova di nuovo, oppure accetta lo sfasamento.
- **Dopo un crash non senti niente**: `pactl set-default-sink <tua_sink>` e, se vuoi,
  `pactl unload-module module-null-sink`.
- Modalità manuale (togli la spunta): scegli tu l'ingresso (anche un microfono) e l'uscita.
