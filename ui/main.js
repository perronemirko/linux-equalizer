const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

/* ======================= Preset predefiniti ======================= */
// Curve come punti [Hz, dB], interpolati in scala logaritmica sulle 31 bande.
const BUILTIN = [
  { name: "Flat",           curve: [[20, 0], [20000, 0]] },
  { name: "Bassi",          curve: [[20, 6], [63, 5], [125, 4], [250, 2], [500, 0], [20000, 0]] },
  { name: "Voce",           curve: [[20, -2], [63, -1], [125, 0], [250, 1], [500, 3], [1000, 4], [2000, 3], [4000, 1], [8000, 0], [20000, -1]] },
  { name: "Acuti",          curve: [[20, 0], [1000, 1], [2000, 2], [4000, 4], [8000, 5], [20000, 6]] },
  { name: "Loudness",       curve: [[20, 5], [63, 4], [125, 2], [250, 0], [500, -1], [1000, -1], [2000, 0], [4000, 2], [8000, 4], [20000, 5]] },
  { name: "Rock",           curve: [[20, 4], [63, 4], [125, 3], [250, 1], [500, -1], [1000, -1], [2000, 1], [4000, 3], [8000, 4], [20000, 4]] },
  { name: "Pop",            curve: [[20, -2], [63, -1], [125, 1], [250, 3], [500, 3], [1000, 2], [2000, 0], [4000, -1], [8000, -1], [20000, -2]] },
  { name: "Jazz",           curve: [[20, 3], [63, 3], [125, 2], [250, 1], [500, -1], [1000, -1], [2000, 0], [4000, 2], [8000, 3], [20000, 3]] },
  { name: "Classica",       curve: [[20, 2], [63, 2], [125, 1], [250, 0], [500, 0], [1000, 0], [2000, 0], [4000, 1], [8000, 2], [20000, 3]] },
  { name: "Elettronica",    curve: [[20, 6], [63, 5], [125, 3], [250, 0], [500, -2], [1000, -1], [2000, 1], [4000, 3], [8000, 5], [20000, 6]],
    comp: { enabled: true, threshold_db: -14, ratio: 2.5, attack_ms: 15, release_ms: 150, knee_db: 6, makeup_db: 2 } },
  { name: "Hip-Hop",        curve: [[20, 6], [63, 6], [125, 4], [250, 2], [500, 0], [1000, 0], [2000, 1], [4000, 0], [8000, 1], [20000, 2]] },
  { name: "Parlato / Podcast", curve: [[20, -12], [63, -10], [100, -6], [160, -2], [250, 0], [500, 0], [1000, 1], [2000, 3], [4000, 4], [6300, 2], [8000, 0], [12500, -2], [20000, -4]],
    comp: { enabled: true, threshold_db: -20, ratio: 3.5, attack_ms: 8, release_ms: 120, knee_db: 6, makeup_db: 3 } },
  { name: "Taglio bassi (laptop)", curve: [[20, -12], [63, -9], [100, -5], [160, -2], [250, 0], [20000, 0]] },
  { name: "Notte (volume costante)", curve: [[20, -3], [100, -1], [20000, 0]],
    comp: { enabled: true, threshold_db: -28, ratio: 6, attack_ms: 5, release_ms: 200, knee_db: 8, makeup_db: 8 } },
];

const COMP_DEFAULT = { enabled: false, threshold_db: -18, ratio: 3, attack_ms: 10, release_ms: 120, knee_db: 6, makeup_db: 0 };
const COMP_PARAMS = [
  { key: "threshold_db", label: "Soglia",     min: -60, max: 0,    step: 0.5, fmt: (v) => `${v.toFixed(1)} dB` },
  { key: "ratio",        label: "Rapporto",   min: 1,   max: 20,   step: 0.1, fmt: (v) => `${v.toFixed(1)} : 1` },
  { key: "attack_ms",    label: "Attacco",    min: 1,   max: 200,  step: 1,   fmt: (v) => `${v.toFixed(0)} ms` },
  { key: "release_ms",   label: "Rilascio",   min: 10,  max: 1000, step: 5,   fmt: (v) => `${v.toFixed(0)} ms` },
  { key: "knee_db",      label: "Ginocchio",  min: 0,   max: 24,   step: 0.5, fmt: (v) => `${v.toFixed(1)} dB` },
  { key: "makeup_db",    label: "Guadagno",   min: 0,   max: 24,   step: 0.5, fmt: (v) => `+${v.toFixed(1)} dB` },
];

/* ======================= Stato ======================= */
let bandsHz = [];
let sliders = [];
let labels = [];
let running = false;
let fitSliders = () => {};
let compState = { ...COMP_DEFAULT };
let compInputs = {};
let compLabels = {};
let userPresets = [];
let builtins = [];

const fmtHz = (f) => (f >= 1000 ? `${f / 1000}k` : `${f}`);
const fmtDb = (v) => `${v > 0 ? "+" : ""}${Number.isInteger(v) ? v : v.toFixed(1)}`;

function curveToGains(points, bands) {
  return bands.map((f) => {
    const x = Math.log10(f);
    let v = points[points.length - 1][1];
    for (let i = 0; i < points.length - 1; i++) {
      const [f0, g0] = points[i];
      const [f1, g1] = points[i + 1];
      if (f >= f0 && f <= f1) {
        const t = (x - Math.log10(f0)) / (Math.log10(f1) - Math.log10(f0));
        v = g0 + (g1 - g0) * t;
        break;
      }
    }
    return Math.round(v * 2) / 2; // passo 0.5 dB
  });
}

function showError(msg) {
  const el = $("error");
  el.textContent = msg ?? "";
  el.hidden = !msg;
}

/* ======================= Salvataggio dello stato (debounce) ======================= */
let saveTimer = null;
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => invoke("save_state").catch(() => {}), 600);
}

/* ======================= Rotella del mouse ======================= */
// Una tacca della rotella = un passo dello slider (Shift = ×5). Accumula i delta,
// così anche i trackpad (molti eventi piccoli) restano controllabili.
function enableWheel(target, input) {
  let acc = 0;
  target.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const dy = e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
      acc += dy;
      const n = Math.trunc(acc / 100);
      if (n === 0) return;
      acc -= n * 100;
      const step = parseFloat(input.step) || 1;
      const min = parseFloat(input.min);
      const max = parseFloat(input.max);
      let v = parseFloat(input.value) - n * step * (e.shiftKey ? 5 : 1); // rotella in su = aumenta
      v = clamp(Math.round(v / step) * step, min, max);
      input.value = String(+v.toFixed(4));
      input.dispatchEvent(new Event("input", { bubbles: true }));
    },
    { passive: false }
  );
}

// Rotella sui menu a tendina: una tacca = voce successiva (giù) o precedente (su).
// Salta le voci vuote/disabilitate (es. il segnaposto «— scegli —») e genera "change".
function enableSelectWheel(sel) {
  let acc = 0;
  sel.addEventListener(
    "wheel",
    (e) => {
      if (sel.disabled) return;
      e.preventDefault();
      const dy = e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
      acc += dy;
      const n = Math.trunc(acc / 100);
      if (n === 0) return;
      acc -= n * 100;

      const valid = [...sel.options].map((o, i) => (!o.disabled && o.value !== "" ? i : -1)).filter((i) => i >= 0);
      if (valid.length === 0) return;
      let pos = valid.indexOf(sel.selectedIndex);
      if (pos < 0) pos = n > 0 ? -1 : valid.length; // nessuna voce valida selezionata: parti dal bordo
      const next = clamp(pos + n, 0, valid.length - 1);
      if (valid[next] === sel.selectedIndex) return;
      sel.selectedIndex = valid[next];
      sel.dispatchEvent(new Event("change", { bubbles: true }));
    },
    { passive: false }
  );
}

/* ======================= Stato di esecuzione ======================= */
function lockControls(locked) {
  ["output", "input", "latency", "system-mode", "refresh"].forEach((id) => ($(id).disabled = locked));
}

function setRunning(r) {
  running = r;
  $("led").classList.toggle("on", r);
  $("status-text").textContent = r ? "In esecuzione" : "Fermo";
  const btn = $("toggle");
  btn.textContent = r ? "Ferma" : "Avvia";
  btn.classList.toggle("running", r);
  lockControls(r);
}

/* ======================= Volume ======================= */
function setVolumeLabel(v) {
  $("volume-val").textContent = v <= -59.9 ? "Muto" : `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`;
}

function initVolume(db) {
  const input = $("volume");
  input.value = db;
  setVolumeLabel(db);
  input.addEventListener("input", () => {
    const v = parseFloat(input.value);
    setVolumeLabel(v);
    invoke("set_volume", { db: v });
    scheduleSave();
  });
  input.addEventListener("dblclick", () => {
    input.value = 0;
    input.dispatchEvent(new Event("input"));
  });
  enableWheel(document.querySelector(".volume"), input);
}

/* ======================= Equalizzatore ======================= */
function buildBands(snap) {
  const host = $("bands");
  host.innerHTML = "";
  sliders = [];
  labels = [];
  bandsHz = snap.bands;
  $("scale-max").textContent = `+${snap.max_db}`;
  $("scale-min").textContent = `−${snap.max_db}`;

  snap.bands.forEach((hz, i) => {
    const band = document.createElement("div");
    band.className = "band";

    const db = document.createElement("div");
    db.className = "db";
    db.textContent = fmtDb(snap.gains[i]);

    const wrap = document.createElement("div");
    wrap.className = "slider-wrap";
    const input = document.createElement("input");
    input.type = "range";
    input.min = -snap.max_db;
    input.max = snap.max_db;
    input.step = 0.5;
    input.value = snap.gains[i];
    input.addEventListener("input", () => {
      const v = parseFloat(input.value);
      db.textContent = fmtDb(v);
      invoke("set_gain", { band: i, db: v });
      scheduleSave();
    });
    input.addEventListener("dblclick", () => {
      input.value = 0;
      input.dispatchEvent(new Event("input"));
    });
    wrap.appendChild(input);

    const hzEl = document.createElement("div");
    hzEl.className = "hz";
    hzEl.textContent = fmtHz(hz);

    band.append(db, wrap, hzEl);
    enableWheel(band, input); // la rotella funziona su tutta la colonna della banda
    host.appendChild(band);
    sliders.push(input);
    labels.push(db);
  });

  // Lunghezza dello slider ruotato = altezza disponibile del contenitore.
  fitSliders = () => {
    const h = sliders[0]?.parentElement.clientHeight || 220;
    const len = `${Math.max(140, h - 8)}px`;
    sliders.forEach((s) => s.style.setProperty("--len", len));
  };
  fitSliders();
  window.addEventListener("resize", fitSliders);
}

function applyGains(gains) {
  gains.forEach((g, i) => {
    sliders[i].value = g;
    labels[i].textContent = fmtDb(g);
  });
  invoke("set_all_gains", { gains });
  scheduleSave();
}

/* ======================= Compressore ======================= */
function compOut(x, s) {
  const t = s.threshold_db, r = s.ratio, w = s.knee_db;
  const over = x - t;
  if (w < 0.01) return over <= 0 ? x : t + over / r;
  if (2 * over < -w) return x;
  if (2 * Math.abs(over) <= w) {
    const d = over + w / 2;
    return x + ((1 / r - 1) * d * d) / (2 * w);
  }
  return t + over / r;
}

function drawCurve() {
  const c = $("curve");
  if (!c || c.offsetParent === null) return; // scheda nascosta
  const ctx = c.getContext("2d");
  const W = c.width, H = c.height, pad = 30;
  const css = getComputedStyle(document.documentElement);
  const col = (n) => css.getPropertyValue(n).trim();
  const X = (db) => pad + ((db + 60) / 60) * (W - pad * 2);
  const Y = (db) => H - pad - ((db + 60) / 60) * (H - pad * 2);

  ctx.clearRect(0, 0, W, H);
  ctx.font = "10px system-ui, sans-serif";
  ctx.fillStyle = col("--muted");
  ctx.strokeStyle = col("--border");
  ctx.lineWidth = 1;
  for (let db = -60; db <= 0; db += 12) {
    ctx.beginPath(); ctx.moveTo(X(db), Y(-60)); ctx.lineTo(X(db), Y(0)); ctx.stroke();
    ctx.beginPath(); ctx.moveTo(X(-60), Y(db)); ctx.lineTo(X(0), Y(db)); ctx.stroke();
    ctx.fillText(String(db), X(db) - 8, H - 12);
    ctx.fillText(String(db), 4, Y(db) + 3);
  }

  // Diagonale 1:1
  ctx.strokeStyle = col("--muted");
  ctx.setLineDash([4, 4]);
  ctx.beginPath(); ctx.moveTo(X(-60), Y(-60)); ctx.lineTo(X(0), Y(0)); ctx.stroke();

  // Soglia
  ctx.strokeStyle = col("--danger");
  ctx.beginPath(); ctx.moveTo(X(compState.threshold_db), Y(-60)); ctx.lineTo(X(compState.threshold_db), Y(0)); ctx.stroke();
  ctx.setLineDash([]);

  // Curva (con makeup se attivo)
  const makeup = compState.enabled ? compState.makeup_db : 0;
  ctx.strokeStyle = compState.enabled ? col("--accent") : col("--muted");
  ctx.lineWidth = 2.5;
  ctx.beginPath();
  for (let x = -60; x <= 0; x += 0.5) {
    const y = compState.enabled ? compOut(x, compState) + makeup : x;
    const px = X(x), py = Y(clamp(y, -60, 0));
    x === -60 ? ctx.moveTo(px, py) : ctx.lineTo(px, py);
  }
  ctx.stroke();
}

function setCompUI() {
  COMP_PARAMS.forEach((p) => {
    compInputs[p.key].value = compState[p.key];
    compLabels[p.key].textContent = p.fmt(compState[p.key]);
  });
  $("comp-enabled").checked = compState.enabled;
  drawCurve();
}

function pushComp() {
  invoke("set_compressor", { settings: compState });
  drawCurve();
  scheduleSave();
}

function applyComp(s) {
  compState = { ...COMP_DEFAULT, ...s };
  setCompUI();
  pushComp();
}

function buildComp() {
  const host = $("comp-params");
  COMP_PARAMS.forEach((p) => {
    const row = document.createElement("div");
    row.className = "row";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = p.label;
    const input = document.createElement("input");
    input.type = "range";
    input.min = p.min; input.max = p.max; input.step = p.step;
    const val = document.createElement("span");
    val.className = "val";
    input.addEventListener("input", () => {
      const v = parseFloat(input.value);
      compState[p.key] = v;
      val.textContent = p.fmt(v);
      pushComp();
    });
    input.addEventListener("dblclick", () => {
      input.value = COMP_DEFAULT[p.key];
      input.dispatchEvent(new Event("input"));
    });
    enableWheel(row, input);
    row.append(name, input, val);
    host.appendChild(row);
    compInputs[p.key] = input;
    compLabels[p.key] = val;
  });
  $("comp-enabled").addEventListener("change", (e) => {
    compState.enabled = e.target.checked;
    pushComp();
  });
}

/* ======================= Tab ======================= */
function showTab(name) {
  document.querySelectorAll(".tab-btn").forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
  document.querySelectorAll(".tab-panel").forEach((p) => (p.hidden = p.id !== `tab-${name}`));
  if (name === "eq") fitSliders();
  else drawCurve();
}

/* ======================= Preset ======================= */
let msgTimer = null;
function presetMsg(text, isErr = false) {
  const el = $("preset-msg");
  el.textContent = text;
  el.classList.toggle("err", isErr);
  clearTimeout(msgTimer);
  if (text) msgTimer = setTimeout(() => (el.textContent = ""), 4000);
}

function renderPresetSelect(selected = "") {
  const sel = $("preset-select");
  sel.innerHTML = "";
  sel.add(new Option("— scegli —", ""));
  const g1 = document.createElement("optgroup");
  g1.label = "Predefiniti";
  builtins.forEach((b) => g1.appendChild(new Option(b.name, `b:${b.name}`)));
  sel.appendChild(g1);
  if (userPresets.length) {
    const g2 = document.createElement("optgroup");
    g2.label = "Salvati";
    userPresets.forEach((p) => g2.appendChild(new Option(p.name, `u:${p.name}`)));
    sel.appendChild(g2);
  }
  sel.value = selected;
  updateDeleteButton();
}

function updateDeleteButton() {
  const isUser = $("preset-select").value.startsWith("u:");
  $("preset-delete").disabled = !isUser;
  resetDeleteArm();
}

function applyPreset(p) {
  applyGains(p.gains);
  if (p.compressor) applyComp(p.compressor);
}

async function savePreset() {
  const name = $("preset-name").value.trim();
  if (!name) return presetMsg("Scrivi un nome per il preset", true);
  try {
    userPresets = await invoke("save_preset", { name });
    renderPresetSelect(`u:${name}`);
    presetMsg(`Salvato «${name}»`);
  } catch (e) {
    presetMsg(String(e), true);
  }
}

let deleteTimer = null;
function resetDeleteArm() {
  clearTimeout(deleteTimer);
  deleteTimer = null;
  $("preset-delete").textContent = "Elimina";
}

async function deletePreset() {
  const v = $("preset-select").value;
  if (!v.startsWith("u:")) return;
  if (!deleteTimer) {
    // primo click: chiede conferma (window.confirm non è affidabile nella webview)
    $("preset-delete").textContent = "Conferma?";
    deleteTimer = setTimeout(resetDeleteArm, 3000);
    return;
  }
  resetDeleteArm();
  const name = v.slice(2);
  try {
    userPresets = await invoke("delete_preset", { name });
    renderPresetSelect("");
    presetMsg(`Eliminato «${name}»`);
  } catch (e) {
    presetMsg(String(e), true);
  }
}

function onPresetChange() {
  const v = $("preset-select").value;
  updateDeleteButton();
  if (!v) return;
  const name = v.slice(2);
  if (v.startsWith("b:")) {
    const p = builtins.find((b) => b.name === name);
    if (p) applyPreset(p);
  } else {
    const p = userPresets.find((u) => u.name === name);
    if (p) {
      applyPreset(p);
      $("preset-name").value = p.name; // comodo per sovrascriverlo
    }
  }
}

/* ======================= Dispositivi ======================= */
function fillSelect(sel, list, preferred) {
  const prev = sel.value;
  sel.innerHTML = "";
  list.forEach((d) => sel.add(new Option(d.description, d.name)));
  const want = prev || preferred;
  if (want && list.some((d) => d.name === want)) sel.value = want;
}

async function loadDevices() {
  const dev = await invoke("list_devices");
  fillSelect($("output"), dev.sinks, dev.default_sink);
  fillSelect($("input"), dev.sources, null);
}

async function toggle() {
  showError(null);
  try {
    if (running) {
      await invoke("stop");
      setRunning(false);
    } else {
      await invoke("start", {
        systemMode: $("system-mode").checked,
        source: $("input").value || null,
        sink: $("output").value || null,
        latencyMs: parseInt($("latency").value, 10),
      });
      setRunning(true);
    }
  } catch (e) {
    showError(String(e));
    setRunning(false);
  }
  loadDevices().catch(() => {});
}

/* ======================= Polling meter ======================= */
async function poll() {
  try {
    const s = await invoke("snapshot");
    if (s.error) showError(s.error);
    if (s.running !== running) setRunning(s.running);
    // Meter in scala dB: −60 dB → 0%, 0 dB → 100%
    const db = s.peak > 0 ? 20 * Math.log10(s.peak) : -60;
    $("meter-bar").style.height = `${clamp(((db + 60) / 60) * 100, 0, 100)}%`;
    // Riduzione di guadagno: 0..24 dB
    $("gr-bar").style.width = `${clamp((s.gain_reduction / 24) * 100, 0, 100)}%`;
    $("gr-text").textContent = `−${s.gain_reduction.toFixed(1)} dB`;
  } catch (_) {}
}

/* ======================= Avvio ======================= */
window.addEventListener("DOMContentLoaded", async () => {
  try {
    const snap = await invoke("snapshot");
    buildBands(snap);
    buildComp();
    compState = { ...COMP_DEFAULT, ...snap.compressor };
    setCompUI();
    initVolume(snap.volume_db);
    $("bypass").checked = snap.bypass;
    setRunning(snap.running);

    builtins = BUILTIN.map((b) => ({
      name: b.name,
      gains: curveToGains(b.curve, bandsHz),
      compressor: b.comp ?? null,
    }));
    userPresets = await invoke("list_presets"); // preset salvati in ~/.config/linux-equalizer/presets
    renderPresetSelect("");
    $("preset-dir").textContent = await invoke("get_presets_dir");

    await loadDevices();
  } catch (e) {
    showError(String(e));
  }

  $("toggle").addEventListener("click", toggle);
  $("refresh").addEventListener("click", () => loadDevices().catch((e) => showError(String(e))));
  $("system-mode").addEventListener("change", (e) => ($("source-label").hidden = e.target.checked));
  $("bypass").addEventListener("change", (e) => {
    invoke("set_bypass", { bypass: e.target.checked });
    scheduleSave();
  });
  $("preset-select").addEventListener("change", onPresetChange);
  $("preset-save").addEventListener("click", savePreset);
  $("preset-name").addEventListener("keydown", (e) => e.key === "Enter" && savePreset());
  $("preset-delete").addEventListener("click", deletePreset);
  document.querySelectorAll(".tab-btn").forEach((b) => b.addEventListener("click", () => showTab(b.dataset.tab)));
  document.querySelectorAll("select").forEach(enableSelectWheel);
  setInterval(poll, 60);
});
