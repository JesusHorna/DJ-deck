import { invoke } from "@tauri-apps/api/core";

const BAND_FREQS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const BAND_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

const BUILTIN_PRESETS = [
  {
    id: "flat",
    name: "Flat",
    preamp_db: 0,
    iso_low: 0,
    iso_mid: 0,
    iso_high: 0,
    bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  },
  {
    id: "kz_zs10",
    name: "KZ ZS10 Pro X",
    preamp_db: 2.0,
    iso_low: 1.5,
    iso_mid: 0.5,
    iso_high: -1.0,
    bands: [2.5, 2.0, 0.5, -1.2, 0.0, 1.2, 1.0, -2.2, -2.8, 0.5],
  },
  {
    id: "freebuds_6i",
    name: "FreeBuds 6i",
    preamp_db: 2.5,
    iso_low: 1.0,
    iso_mid: 0.0,
    iso_high: 1.5,
    bands: [2.0, 1.5, -0.5, -1.8, 0.5, 1.0, 1.8, 2.0, 2.5, 2.0],
  },
  {
    id: "club_3am",
    name: "Club 3AM",
    preamp_db: 1.5,
    iso_low: 3.5,
    iso_mid: -0.5,
    iso_high: 2.0,
    bands: [3.5, 4.5, 2.5, -1.0, -0.5, 0.5, 1.5, 2.0, 2.5, 2.0],
  },
  {
    id: "bass_monster",
    name: "Bass Monster",
    preamp_db: 2.0,
    iso_low: 6.0,
    iso_mid: -1.0,
    iso_high: 1.5,
    bands: [5.5, 6.0, 3.5, 0.0, -1.5, -0.5, 1.0, 1.5, 2.0, 1.5],
  },
  {
    id: "youtube_voz",
    name: "YouTube Voz",
    preamp_db: 2.5,
    iso_low: -2.0,
    iso_mid: 2.5,
    iso_high: 1.0,
    bands: [-4.0, -2.5, -1.0, -0.5, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0],
  },
  {
    id: "fps_pasos",
    name: "FPS / Pasos",
    preamp_db: 2.0,
    iso_low: -3.5,
    iso_mid: 1.5,
    iso_high: 2.5,
    bands: [-5.0, -4.0, -2.0, -1.0, 0.5, 2.0, 4.0, 4.5, 3.0, 1.0],
  },
  {
    id: "modo_noche",
    name: "Modo Noche",
    preamp_db: -2.0,
    iso_low: 2.0,
    iso_mid: -1.0,
    iso_high: 1.0,
    bands: [2.5, 2.0, 0.5, -1.0, -1.0, 0.0, 0.5, 1.0, 1.5, 1.0],
  },
];

let eqState = {
  power_off: false,
  live_monitor: true,
  bypass: false,
  auto_anti_clip: false,
  preamp_db: 0,
  iso_low: 0,
  iso_mid: 0,
  iso_high: 0,
  kill_low: false,
  kill_mid: false,
  kill_high: false,
  bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  active_preset: "flat",
  booth_theme: "bunker",
  device_filter: "all",
  custom_presets: [],
};

let apoStatus = null;
let liveSpectrum = new Array(32).fill(0);
let applyTimer = null;
let toastTimer = null;
let telemetryTimer = null;

// Control registry for fast synchronized DOM updates (dial + lever + readout)
const controlRefs = new Map();

const $ = (id) => document.getElementById(id);

function showToast(msg) {
  const el = $("toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add("hidden"), 2600);
}

function formatDb(v) {
  const rounded = Math.round(v * 10) / 10;
  const sign = rounded > 0.05 ? "+" : "";
  return `${sign}${rounded.toFixed(1)} dB`;
}

// SVG arc helper for the illuminated LED ring around each rotating DJ dial
function polarToCartesian(cx, cy, r, angleDeg) {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

function describeArc(cx, cy, r, startAngle, endAngle) {
  if (Math.abs(endAngle - startAngle) < 0.5) return "";
  const a0 = Math.min(startAngle, endAngle);
  const a1 = Math.max(startAngle, endAngle);
  const start = polarToCartesian(cx, cy, r, a1);
  const end = polarToCartesian(cx, cy, r, a0);
  const largeArc = a1 - a0 <= 180 ? "0" : "1";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} 0 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}

// Create a synchronized Rotary DJ Dial + Vertical OBS-Style Lever Fader pair
function createHybridControl({
  key,
  min,
  max,
  step = 0.5,
  mini = false,
  getValue,
  setValue,
  ariaLabel,
}) {
  const size = mini ? 34 : 54;
  const cx = size / 2;
  const cy = size / 2;
  const r = mini ? 14 : 23;

  // 1. Rotating DJ Dial
  const dial = document.createElement("div");
  dial.className = mini ? "dj-dial mini" : "dj-dial";
  dial.title = `${ariaLabel} (arrastra verticalmente, usa rueda o doble clic para 0 dB)`;

  const svgNS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(svgNS, "svg");
  svg.setAttribute("viewBox", `0 0 ${size} ${size}`);
  svg.classList.add("dial-ring-svg");

  const trackArc = document.createElementNS(svgNS, "path");
  trackArc.classList.add("dial-track-arc");
  trackArc.setAttribute("d", describeArc(cx, cy, r, -135, 135));
  svg.appendChild(trackArc);

  const activeArc = document.createElementNS(svgNS, "path");
  activeArc.classList.add("dial-active-arc");
  svg.appendChild(activeArc);

  const cap = document.createElement("div");
  cap.className = "dial-cap";
  const needle = document.createElement("div");
  needle.className = "dial-needle";
  cap.appendChild(needle);

  dial.appendChild(svg);
  dial.appendChild(cap);

  // 2. Vertical OBS-style Lever Fader
  const faderBox = document.createElement("div");
  faderBox.className = "fader-box";
  faderBox.setAttribute("role", "slider");
  faderBox.setAttribute("tabindex", "0");
  faderBox.setAttribute("aria-label", ariaLabel);
  faderBox.setAttribute("aria-valuemin", String(min));
  faderBox.setAttribute("aria-valuemax", String(max));
  faderBox.setAttribute("aria-valuenow", String(getValue()));

  const ticks = document.createElement("div");
  ticks.className = "fader-ticks";
  const tickValues = [max, max * 0.5, 0, min * 0.5, min];
  for (const tv of tickValues) {
    const pct = ((max - tv) / (max - min)) * 100;
    const t = document.createElement("div");
    t.className = tv === 0 ? "fader-tick zero" : "fader-tick";
    t.style.top = `${pct}%`;
    ticks.appendChild(t);
  }

  const rail = document.createElement("div");
  rail.className = "fader-rail";
  const fill = document.createElement("div");
  fill.className = "fader-fill";
  rail.appendChild(fill);

  const thumb = document.createElement("div");
  thumb.className = "fader-thumb";

  faderBox.appendChild(ticks);
  faderBox.appendChild(rail);
  faderBox.appendChild(thumb);

  // 3. Value readout
  const readout = document.createElement("span");
  readout.className = "db-readout";

  const clampSnap = (raw) => {
    const clamped = Math.max(min, Math.min(max, raw));
    const snapped = Math.round(clamped / step) * step;
    return Math.abs(snapped) < 0.05 ? 0 : Math.round(snapped * 10) / 10;
  };

  const renderControl = () => {
    const val = getValue();
    const zeroPct = ((max - 0) / (max - min)) * 100;
    const valPct = ((max - val) / (max - min)) * 100;

    // Lever thumb position (inset 10px top/bottom)
    const clampedPct = Math.max(0, Math.min(100, valPct));
    thumb.style.top = `calc(10px + (100% - 20px) * ${(clampedPct / 100).toFixed(4)})`;

    // Lever glow fill from 0 dB center to current value
    if (val >= 0) {
      fill.classList.remove("cut");
      fill.style.top = `${valPct}%`;
      fill.style.height = `${Math.max(0, zeroPct - valPct)}%`;
    } else {
      fill.classList.add("cut");
      fill.style.top = `${zeroPct}%`;
      fill.style.height = `${Math.max(0, valPct - zeroPct)}%`;
    }

    // Synchronized Rotating DJ Dial angle (-135° .. +135°, 0 dB = 0° straight up)
    let angle;
    if (val >= 0) {
      angle = (val / max) * 135;
    } else {
      angle = (val / Math.abs(min)) * 135;
    }
    cap.style.transform = `rotate(${angle.toFixed(1)}deg)`;
    activeArc.setAttribute("d", describeArc(cx, cy, r, 0, angle));
    if (val < -0.05) {
      activeArc.classList.add("cut");
    } else {
      activeArc.classList.remove("cut");
    }

    // Numeric dB readout
    readout.textContent = formatDb(val);
    readout.classList.toggle("pos", val > 0.05);
    readout.classList.toggle("neg", val < -0.05);
    faderBox.setAttribute("aria-valuenow", String(val));
  };

  const commit = (nextVal) => {
    const snapped = clampSnap(nextVal);
    if (snapped === getValue()) return;
    setValue(snapped);
    eqState.active_preset = "custom";
    renderControl();
    updatePresetHighlight();
    scheduleApplyEq();
    drawSpectrumAndCurve();
  };

  // Drag vertical lever directly (click & drag anywhere along the track!)
  const updateFromPointerY = (clientY) => {
    const rect = faderBox.getBoundingClientRect();
    const usableTop = rect.top + 10;
    const usableHeight = Math.max(20, rect.height - 20);
    const ratio = (clientY - usableTop) / usableHeight;
    const raw = max - ratio * (max - min);
    commit(raw);
  };

  faderBox.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    faderBox.setPointerCapture(e.pointerId);
    faderBox.focus();
    updateFromPointerY(e.clientY);
    const onMove = (ev) => updateFromPointerY(ev.clientY);
    const onUp = () => {
      faderBox.removeEventListener("pointermove", onMove);
      faderBox.removeEventListener("pointerup", onUp);
      faderBox.removeEventListener("pointercancel", onUp);
    };
    faderBox.addEventListener("pointermove", onMove);
    faderBox.addEventListener("pointerup", onUp);
    faderBox.addEventListener("pointercancel", onUp);
  });

  // Also allow vertical dragging directly on the DJ Dial!
  dial.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    dial.setPointerCapture(e.pointerId);
    const startY = e.clientY;
    const startVal = getValue();
    const sensitivity = (max - min) / 140;
    const onMove = (ev) => {
      const delta = (startY - ev.clientY) * sensitivity;
      commit(startVal + delta);
    };
    const onUp = () => {
      dial.removeEventListener("pointermove", onMove);
      dial.removeEventListener("pointerup", onUp);
      dial.removeEventListener("pointercancel", onUp);
    };
    dial.addEventListener("pointermove", onMove);
    dial.addEventListener("pointerup", onUp);
    dial.addEventListener("pointercancel", onUp);
  });

  // Wheel fine-tuning on BOTH dial and lever
  const onWheel = (e) => {
    e.preventDefault();
    const dir = e.deltaY < 0 ? 1 : -1;
    commit(getValue() + dir * step);
  };
  faderBox.addEventListener("wheel", onWheel, { passive: false });
  dial.addEventListener("wheel", onWheel, { passive: false });

  // Double-click resets cleanly to 0 dB
  const onDblClick = () => commit(0);
  faderBox.addEventListener("dblclick", onDblClick);
  dial.addEventListener("dblclick", onDblClick);

  // Keyboard support
  faderBox.addEventListener("keydown", (e) => {
    if (e.key === "ArrowUp" || e.key === "ArrowRight") {
      e.preventDefault();
      commit(getValue() + step);
    } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
      e.preventDefault();
      commit(getValue() - step);
    } else if (e.key === "Home") {
      e.preventDefault();
      commit(max);
    } else if (e.key === "End") {
      e.preventDefault();
      commit(min);
    } else if (e.key === "0" || e.key === "Backspace") {
      e.preventDefault();
      commit(0);
    }
  });

  controlRefs.set(key, { render: renderControl });
  renderControl();
  return { dial, faderBox, readout };
}

function buildIsolatorDeck() {
  const container = $("isolator-channels");
  container.innerHTML = "";

  const defs = [
    {
      key: "preamp",
      name: "Ganancia",
      sub: "Boost dB",
      min: -12,
      max: 20,
      killKey: null,
      get: () => eqState.preamp_db,
      set: (v) => (eqState.preamp_db = v),
    },
    {
      key: "iso_low",
      name: "Bajos",
      sub: "95 Hz",
      min: -12,
      max: 15,
      killKey: "kill_low",
      get: () => eqState.iso_low,
      set: (v) => (eqState.iso_low = v),
    },
    {
      key: "iso_mid",
      name: "Medios",
      sub: "1 kHz",
      min: -12,
      max: 15,
      killKey: "kill_mid",
      get: () => eqState.iso_mid,
      set: (v) => (eqState.iso_mid = v),
    },
    {
      key: "iso_high",
      name: "Agudos",
      sub: "8.5 kHz",
      min: -12,
      max: 15,
      killKey: "kill_high",
      get: () => eqState.iso_high,
      set: (v) => (eqState.iso_high = v),
    },
  ];

  for (const d of defs) {
    const strip = document.createElement("div");
    strip.className = "iso-strip";
    strip.dataset.isoKey = d.key;

    const title = document.createElement("span");
    title.className = "channel-name";
    title.textContent = d.name;

    const sub = document.createElement("span");
    sub.className = "channel-sub";
    sub.textContent = d.sub;

    const { dial, faderBox, readout } = createHybridControl({
      key: d.key,
      min: d.min,
      max: d.max,
      step: 0.5,
      mini: false,
      getValue: d.get,
      setValue: d.set,
      ariaLabel: `${d.name} (${d.sub})`,
    });

    strip.appendChild(title);
    strip.appendChild(sub);
    strip.appendChild(dial);
    strip.appendChild(faderBox);
    strip.appendChild(readout);

    if (d.killKey) {
      const killBtn = document.createElement("button");
      killBtn.type = "button";
      killBtn.className = "kill-btn";
      killBtn.textContent = "Kill";
      killBtn.dataset.killKey = d.killKey;
      killBtn.title = `Corte rápido DJ (-24 dB) en ${d.name}`;
      killBtn.addEventListener("click", () => {
        eqState[d.killKey] = !eqState[d.killKey];
        updateKillButtons();
        scheduleApplyEq();
        drawSpectrumAndCurve();
      });
      strip.appendChild(killBtn);
    } else {
      const spacer = document.createElement("div");
      spacer.className = "kill-spacer";
      strip.appendChild(spacer);
    }

    container.appendChild(strip);
  }
}

function buildBandsDeck() {
  const container = $("bands-channels");
  container.innerHTML = "";

  for (let i = 0; i < 10; i++) {
    const strip = document.createElement("div");
    strip.className = "band-strip";

    const freq = document.createElement("span");
    freq.className = "band-freq";
    freq.textContent = BAND_LABELS[i];

    const { dial, faderBox, readout } = createHybridControl({
      key: `band_${i}`,
      min: -12,
      max: 15,
      step: 0.5,
      mini: true,
      getValue: () => eqState.bands[i],
      setValue: (v) => (eqState.bands[i] = v),
      ariaLabel: `Banda ${BAND_LABELS[i]} Hz`,
    });

    strip.appendChild(freq);
    strip.appendChild(dial);
    strip.appendChild(faderBox);
    strip.appendChild(readout);
    container.appendChild(strip);
  }
}

function updateKillButtons() {
  document.querySelectorAll(".kill-btn").forEach((btn) => {
    const key = btn.dataset.killKey;
    const active = Boolean(eqState[key]);
    btn.classList.toggle("active", active);
    btn.closest(".iso-strip")?.classList.toggle("killed", active);
  });
}

function renderAllControls() {
  for (const ref of controlRefs.values()) {
    ref.render();
  }
  updateKillButtons();
  updateBypassUi();
  updatePowerUi();
  updateBoothThemeUi();
  $("chk-anticlip").checked = eqState.auto_anti_clip;
  $("chk-monitor").checked = eqState.live_monitor !== false;
  $("select-device-filter").value = eqState.device_filter || "all";
  updatePresetHighlight();
  drawSpectrumAndCurve();
}

function updateBypassUi() {
  const btn = $("btn-bypass");
  const label = $("bypass-label");
  const inactive = eqState.power_off || eqState.bypass;
  btn.classList.toggle("bypassed", inactive);
  btn.disabled = Boolean(eqState.power_off);
  btn.setAttribute("aria-pressed", String(eqState.bypass));
  label.textContent = eqState.power_off
    ? "Apagado"
    : eqState.bypass
      ? "Bypass (Sin EQ)"
      : "EQ Activo";
  document.body.classList.toggle("is-bypassed", eqState.bypass && !eqState.power_off);
}

function updatePowerUi() {
  const isOff = Boolean(eqState.power_off);
  const btn = $("btn-power");
  const label = $("power-label");
  const banner = $("power-banner");
  btn.classList.toggle("is-off", isOff);
  btn.setAttribute("aria-pressed", String(isOff));
  label.textContent = isOff ? "Encender" : "Apagar";
  banner.classList.toggle("hidden", !isOff);
  document.body.classList.toggle("is-powered-off", isOff);
  if (isOff) {
    resetLiveMetersVisual();
  }
}

function resetLiveMetersVisual() {
  liveSpectrum = new Array(32).fill(0);
  $("meter-fill-l").style.height = "0%";
  $("meter-fill-r").style.height = "0%";
  $("meter-hold-l").style.bottom = "0%";
  $("meter-hold-r").style.bottom = "0%";
  $("num-peak-l").textContent = "-60.0 dB";
  $("num-peak-r").textContent = "-60.0 dB";
  const clipBadge = $("clip-badge");
  clipBadge.textContent = eqState.power_off ? "OFF" : "OK";
  clipBadge.classList.remove("clipping");
  drawSpectrumAndCurve();
}

function normalizeBoothTheme(theme) {
  if (theme === "solomun") return "bunker";
  if (theme === "taleofus") return "afterglow";
  if (theme === "madonna") return "vinyl";
  if (theme === "bunker" || theme === "afterglow" || theme === "vinyl") return theme;
  return "bunker";
}

function updateBoothThemeUi() {
  const theme = normalizeBoothTheme(eqState.booth_theme);
  eqState.booth_theme = theme;
  document.body.setAttribute("data-booth", theme);
  document.querySelectorAll("[data-booth-btn]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.boothBtn === theme);
  });
}

function renderPresets() {
  const list = $("presets-list");
  list.innerHTML = "";

  const makePill = (p, isCustom) => {
    const pill = document.createElement("button");
    pill.type = "button";
    pill.className = "preset-pill";
    pill.dataset.presetId = p.id;
    pill.textContent = p.name;

    pill.addEventListener("click", () => {
      eqState.preamp_db = p.preamp_db;
      eqState.iso_low = p.iso_low;
      eqState.iso_mid = p.iso_mid;
      eqState.iso_high = p.iso_high;
      eqState.kill_low = false;
      eqState.kill_mid = false;
      eqState.kill_high = false;
      eqState.bands = [...p.bands];
      eqState.active_preset = p.id;
      renderAllControls();
      scheduleApplyEq(true);
      showToast(`Perfil activado: ${p.name}`);
    });

    if (isCustom) {
      const del = document.createElement("span");
      del.className = "preset-del";
      del.textContent = "×";
      del.title = "Eliminar preset";
      del.addEventListener("click", async (e) => {
        e.stopPropagation();
        if (!invoke) return;
        try {
          eqState.custom_presets = await invoke("delete_custom_preset", { id: p.id });
          if (eqState.active_preset === p.id) eqState.active_preset = "custom";
          renderPresets();
          showToast(`Preset eliminado: ${p.name}`);
        } catch (err) {
          showToast(String(err));
        }
      });
      pill.appendChild(del);
    }

    return pill;
  };

  for (const p of BUILTIN_PRESETS) {
    list.appendChild(makePill(p, false));
  }
  for (const p of eqState.custom_presets || []) {
    list.appendChild(makePill(p, true));
  }
  updatePresetHighlight();
}

function updatePresetHighlight() {
  document.querySelectorAll(".preset-pill").forEach((pill) => {
    pill.classList.toggle("active", pill.dataset.presetId === eqState.active_preset);
  });
}

// Debounced live write to Equalizer APO (instantaneous ~60fps responsiveness)
function scheduleApplyEq(immediate = false) {
  clearTimeout(applyTimer);
  const run = async () => {
    if (!invoke) return;
    try {
      const res = await invoke("apply_eq", { nextState: eqState });
      updateReadoutChips(res.peak_curve_db, res.effective_preamp_db);
    } catch (err) {
      console.error(err);
    }
  };
  if (immediate) {
    run();
  } else {
    applyTimer = setTimeout(run, 18);
  }
}

function updateReadoutChips(peakDb, effPreampDb) {
  $("readout-peak").textContent = `Pico curva: ${formatDb(peakDb)}`;
  $("readout-preamp").textContent = `Preamp efectivo: ${formatDb(effPreampDb)}`;
}

// =========================================================================
// MATHEMATICAL BIQUAD FREQUENCY RESPONSE + LIVE FFT SPECTRUM CANVAS
// =========================================================================
function biquadPeaking(fc, q, gainDb, fs) {
  if (Math.abs(gainDb) < 0.01) return null;
  const A = Math.pow(10, gainDb / 40);
  const w0 = (2 * Math.PI * fc) / fs;
  const cosw0 = Math.cos(w0);
  const alpha = Math.sin(w0) / (2 * q);
  const a0 = 1 + alpha / A;
  return {
    b0: (1 + alpha * A) / a0,
    b1: (-2 * cosw0) / a0,
    b2: (1 - alpha * A) / a0,
    a1: (-2 * cosw0) / a0,
    a2: (1 - alpha / A) / a0,
  };
}

function biquadLowShelf(fc, q, gainDb, fs) {
  if (Math.abs(gainDb) < 0.01) return null;
  const A = Math.pow(10, gainDb / 40);
  const w0 = (2 * Math.PI * fc) / fs;
  const cosw0 = Math.cos(w0);
  const alpha = Math.sin(w0) / (2 * q);
  const twoSqrtA = 2 * Math.sqrt(A) * alpha;
  const a0 = A + 1 + (A - 1) * cosw0 + twoSqrtA;
  return {
    b0: (A * (A + 1 - (A - 1) * cosw0 + twoSqrtA)) / a0,
    b1: (2 * A * (A - 1 - (A + 1) * cosw0)) / a0,
    b2: (A * (A + 1 - (A - 1) * cosw0 - twoSqrtA)) / a0,
    a1: (-2 * (A - 1 + (A + 1) * cosw0)) / a0,
    a2: (A + 1 + (A - 1) * cosw0 - twoSqrtA) / a0,
  };
}

function biquadHighShelf(fc, q, gainDb, fs) {
  if (Math.abs(gainDb) < 0.01) return null;
  const A = Math.pow(10, gainDb / 40);
  const w0 = (2 * Math.PI * fc) / fs;
  const cosw0 = Math.cos(w0);
  const alpha = Math.sin(w0) / (2 * q);
  const twoSqrtA = 2 * Math.sqrt(A) * alpha;
  const a0 = A + 1 - (A - 1) * cosw0 + twoSqrtA;
  return {
    b0: (A * (A + 1 + (A - 1) * cosw0 + twoSqrtA)) / a0,
    b1: (-2 * A * (A - 1 + (A + 1) * cosw0)) / a0,
    b2: (A * (A + 1 + (A - 1) * cosw0 - twoSqrtA)) / a0,
    a1: (2 * (A - 1 - (A + 1) * cosw0)) / a0,
    a2: (A + 1 - (A - 1) * cosw0 - twoSqrtA) / a0,
  };
}

function biquadMagDb(c, freq, fs) {
  const w = (2 * Math.PI * freq) / fs;
  const cos1 = Math.cos(w);
  const sin1 = Math.sin(w);
  const cos2 = Math.cos(2 * w);
  const sin2 = Math.sin(2 * w);
  const numRe = c.b0 + c.b1 * cos1 + c.b2 * cos2;
  const numIm = -(c.b1 * sin1 + c.b2 * sin2);
  const denRe = 1 + c.a1 * cos1 + c.a2 * cos2;
  const denIm = -(c.a1 * sin1 + c.a2 * sin2);
  const numSq = numRe * numRe + numIm * numIm;
  const denSq = Math.max(1e-18, denRe * denRe + denIm * denIm);
  return 10 * Math.log10(Math.max(1e-18, numSq / denSq));
}

function drawSpectrumAndCurve() {
  const canvas = $("spectrum-canvas");
  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(300, Math.floor(rect.width));
  const h = Math.max(100, Math.floor(rect.height));
  if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
  }

  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const cs = getComputedStyle(document.body);
  const accent = cs.getPropertyValue("--accent").trim() || "#ff3358";
  const accent2 = cs.getPropertyValue("--accent-2").trim() || "#f59e0b";

  const padL = 36;
  const padR = 14;
  const padT = 12;
  const padB = 22;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;

  const minLog = Math.log(20);
  const maxLog = Math.log(20000);
  const freqToX = (f) => padL + ((Math.log(f) - minLog) / (maxLog - minLog)) * plotW;
  const dbToY = (db) => {
    const clamped = Math.max(-20, Math.min(20, db));
    return padT + ((20 - clamped) / 40) * plotH;
  };

  // Grid: horizontal dB lines
  ctx.font = '10px "Cascadia Code", Consolas, monospace';
  ctx.textAlign = "right";
  ctx.textBaseline = "middle";
  for (const db of [15, 6, 0, -6, -12]) {
    const y = dbToY(db);
    ctx.strokeStyle = db === 0 ? "rgba(255,255,255,0.22)" : "rgba(255,255,255,0.06)";
    ctx.lineWidth = db === 0 ? 1.2 : 1;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(w - padR, y);
    ctx.stroke();

    ctx.fillStyle = db === 0 ? "rgba(255,255,255,0.55)" : "rgba(255,255,255,0.32)";
    ctx.fillText(db > 0 ? `+${db}` : `${db}`, padL - 6, y);
  }

  // Grid: vertical frequency lines
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  for (let i = 0; i < BAND_FREQS.length; i++) {
    const x = freqToX(BAND_FREQS[i]);
    ctx.strokeStyle = "rgba(255,255,255,0.06)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x, padT);
    ctx.lineTo(x, h - padB);
    ctx.stroke();

    ctx.fillStyle = "rgba(255,255,255,0.38)";
    ctx.fillText(BAND_LABELS[i], x, h - padB + 6);
  }

  // Live WASAPI Loopback 32-band FFT Spectrum Bars
  const barCount = liveSpectrum.length;
  const slotW = plotW / barCount;
  const barW = Math.max(4, slotW - 3);
  const specGrad = ctx.createLinearGradient(0, h - padB, 0, padT);
  specGrad.addColorStop(0, `${accent}33`);
  specGrad.addColorStop(0.65, `${accent}88`);
  specGrad.addColorStop(1, `${accent2}cc`);

  for (let i = 0; i < barCount; i++) {
    const mag = liveSpectrum[i] || 0;
    if (mag < 0.01) continue;
    const bh = mag * (plotH - 4);
    const x = padL + i * slotW + (slotW - barW) / 2;
    const y = h - padB - bh;
    ctx.fillStyle = specGrad;
    ctx.fillRect(x, y, barW, bh);
  }

  // Combined Biquad Response Curve
  const fs = 48000;
  const filters = [];
  const curveDisabled = eqState.power_off || eqState.bypass;
  if (!curveDisabled) {
    const lowG = eqState.kill_low ? -24 : eqState.iso_low;
    const midG = eqState.kill_mid ? -24 : eqState.iso_mid;
    const highG = eqState.kill_high ? -24 : eqState.iso_high;
    const fLow = biquadLowShelf(95, 0.71, lowG, fs);
    const fMid = biquadPeaking(1000, 0.7, midG, fs);
    const fHigh = biquadHighShelf(8500, 0.71, highG, fs);
    if (fLow) filters.push(fLow);
    if (fMid) filters.push(fMid);
    if (fHigh) filters.push(fHigh);
    for (let i = 0; i < 10; i++) {
      const f = biquadPeaking(BAND_FREQS[i], 1.41, eqState.bands[i], fs);
      if (f) filters.push(f);
    }
  }

  const samples = 140;
  const points = [];
  for (let s = 0; s <= samples; s++) {
    const t = s / samples;
    const f = Math.exp(minLog + t * (maxLog - minLog));
    let db = 0;
    for (const flt of filters) {
      db += biquadMagDb(flt, f, fs);
    }
    points.push({ x: padL + t * plotW, y: dbToY(db) });
  }

  // Shaded curve fill relative to 0 dB centerline
  const zeroY = dbToY(0);
  ctx.beginPath();
  ctx.moveTo(points[0].x, zeroY);
  for (const pt of points) ctx.lineTo(pt.x, pt.y);
  ctx.lineTo(points[points.length - 1].x, zeroY);
  ctx.closePath();
  ctx.fillStyle = curveDisabled ? "rgba(148,163,184,0.08)" : `${accent}24`;
  ctx.fill();

  // Glowing curve line
  ctx.beginPath();
  for (let i = 0; i < points.length; i++) {
    if (i === 0) ctx.moveTo(points[i].x, points[i].y);
    else ctx.lineTo(points[i].x, points[i].y);
  }
  ctx.strokeStyle = curveDisabled ? "rgba(148,163,184,0.55)" : accent;
  ctx.lineWidth = 2.4;
  ctx.shadowColor = curveDisabled ? "transparent" : accent;
  ctx.shadowBlur = curveDisabled ? 0 : 10;
  ctx.stroke();
  ctx.shadowBlur = 0;

  // Control dots at the 10 EQ bands
  if (!curveDisabled) {
    for (let i = 0; i < 10; i++) {
      const f = BAND_FREQS[i];
      let db = 0;
      for (const flt of filters) db += biquadMagDb(flt, f, fs);
      const x = freqToX(f);
      const y = dbToY(db);
      ctx.beginPath();
      ctx.arc(x, y, 3.5, 0, Math.PI * 2);
      ctx.fillStyle = "#ffffff";
      ctx.fill();
      ctx.strokeStyle = accent;
      ctx.lineWidth = 1.6;
      ctx.stroke();
    }
  }
}

// =========================================================================
// LIVE OBS-STYLE STEREO METER + FFT POLL LOOP
// =========================================================================
function dbToMeterPct(db) {
  return Math.max(0, Math.min(100, ((db + 60) / 60) * 100));
}

function shouldRunTelemetry() {
  return !document.hidden && !eqState.power_off && eqState.live_monitor !== false;
}

function syncTelemetryLifecycle() {
  const active = shouldRunTelemetry();
  if (invoke) {
    invoke("set_meter_active", { active }).catch(() => {});
  }
  clearTimeout(telemetryTimer);
  telemetryTimer = null;
  if (active) {
    pollTelemetryLoop();
  } else {
    resetLiveMetersVisual();
  }
}

async function pollTelemetryLoop() {
  if (!shouldRunTelemetry()) {
    telemetryTimer = null;
    return;
  }
  if (invoke) {
    try {
      const t = await invoke("get_audio_telemetry");
      liveSpectrum = t.spectrum || liveSpectrum;

      const pctL = dbToMeterPct(t.peak_l_db);
      const pctR = dbToMeterPct(t.peak_r_db);
      const holdL = dbToMeterPct(t.hold_l_db);
      const holdR = dbToMeterPct(t.hold_r_db);

      $("meter-fill-l").style.height = `${pctL.toFixed(1)}%`;
      $("meter-fill-r").style.height = `${pctR.toFixed(1)}%`;
      $("meter-hold-l").style.bottom = `${holdL.toFixed(1)}%`;
      $("meter-hold-r").style.bottom = `${holdR.toFixed(1)}%`;

      $("num-peak-l").textContent = `${t.peak_l_db.toFixed(1)} dB`;
      $("num-peak-r").textContent = `${t.peak_r_db.toFixed(1)} dB`;

      const clipping = t.clip_l || t.clip_r;
      const clipBadge = $("clip-badge");
      clipBadge.textContent = clipping ? "CLIP" : "OK";
      clipBadge.classList.toggle("clipping", clipping);

      if (t.active_device) {
        $("active-device-label").textContent = `Salida activa: ${t.active_device}`;
      }

      drawSpectrumAndCurve();
    } catch {
      // Ignore transient IPC error on window close
    }
  }
  if (shouldRunTelemetry()) {
    telemetryTimer = setTimeout(pollTelemetryLoop, 33);
  }
}

// =========================================================================
// APO STATUS & SETUP FLOW
// =========================================================================
function renderApoStatus(status) {
  apoStatus = status;
  const pill = $("btn-apo-status");
  const pillText = $("apo-pill-text");
  const banner = $("apo-banner");

  if (status.linked) {
    pill.className = "apo-pill ok";
    pillText.textContent = "APO Activo · 0 ms";
    banner.classList.add("hidden");
  } else if (status.installed) {
    pill.className = "apo-pill warn";
    pillText.textContent = "APO sin vincular";
    banner.classList.remove("hidden");
    $("apo-banner-title").textContent = "Equalizer APO instalado — falta 1 clic para vincular";
    $("apo-banner-msg").textContent = status.message;
    $("btn-banner-download").classList.add("hidden");
    $("btn-banner-link").classList.remove("hidden");
  } else {
    pill.className = "apo-pill warn";
    pillText.textContent = "Instalar APO";
    banner.classList.remove("hidden");
    $("apo-banner-title").textContent = "Motor global Equalizer APO no detectado";
    $("apo-banner-msg").textContent = status.message;
    $("btn-banner-download").classList.remove("hidden");
    $("btn-banner-link").classList.add("hidden");
  }

  $("modal-apo-summary").textContent = status.message;
  $("modal-eq-path").textContent = status.eq_deck_txt_path;
}

async function handleLinkApo() {
  if (!invoke) return;
  const fb = $("modal-feedback");
  fb.textContent = "Acepta el aviso de administrador para vincular config.txt...";
  fb.classList.remove("hidden");
  try {
    const status = await invoke("link_apo");
    renderApoStatus(status);
    fb.textContent = "Vinculado con éxito. Ya estás ecualizando todo Windows en tiempo real.";
    showToast("Equalizer APO vinculado — audio global activo");
    scheduleApplyEq(true);
  } catch (err) {
    fb.textContent = String(err);
    showToast(String(err));
  }
}

async function handleUnlinkApo() {
  if (!invoke) return;
  const fb = $("modal-feedback");
  fb.textContent = "Acepta el aviso de administrador para desvincular DJ Deck de config.txt...";
  fb.classList.remove("hidden");
  try {
    const status = await invoke("unlink_apo");
    eqState.power_off = true;
    renderApoStatus(status);
    updateBypassUi();
    updatePowerUi();
    scheduleApplyEq(true);
    syncTelemetryLifecycle();
    fb.textContent = "Desvinculado. config.txt restaurado sin filtros de DJ Deck y audio reiniciado.";
    showToast("Equalizer APO desvinculado — Windows restaurado");
  } catch (err) {
    fb.textContent = String(err);
    showToast(String(err));
  }
}

async function handleRecheckApo() {
  try {
    const [status, devices] = await Promise.all([
      invoke("get_apo_status"),
      invoke("list_output_devices"),
    ]);
    renderApoStatus(status);
    populateDevices(devices, eqState.device_filter);
    showToast(status.linked ? "Equalizer APO activo y listo" : status.message);
  } catch (err) {
    showToast(String(err));
  }
}

async function handleOpenConfigurator() {
  if (!invoke) return;
  try {
    await invoke("open_apo_configurator");
  } catch (err) {
    showToast(String(err));
  }
}

async function handleOpenDownload() {
  if (!invoke) return;
  try {
    await invoke("open_apo_website");
    showToast("Abriendo página oficial de Equalizer APO...");
  } catch (err) {
    showToast(String(err));
  }
}

// =========================================================================
// WIRE EVENTS & INIT
// =========================================================================
function populateDevices(devices, currentFilter) {
  const sel = $("select-device-filter");
  sel.innerHTML = `<option value="all">Todas las salidas</option>`;
  for (const name of devices || []) {
    const opt = document.createElement("option");
    opt.value = name;
    opt.textContent = name;
    sel.appendChild(opt);
  }
  sel.value = currentFilter || "all";
  if (sel.value !== (currentFilter || "all")) {
    sel.value = "all";
  }
}

function wireEvents() {
  // Booth lighting switcher
  document.querySelectorAll("[data-booth-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      eqState.booth_theme = btn.dataset.boothBtn;
      updateBoothThemeUi();
      scheduleApplyEq();
      drawSpectrumAndCurve();
    });
  });

  // Master Power OFF / ON switch (Game-Safe stock audio mode)
  const togglePower = (forceOff = null) => {
    eqState.power_off = forceOff === null ? !eqState.power_off : Boolean(forceOff);
    updateBypassUi();
    updatePowerUi();
    scheduleApplyEq(true);
    syncTelemetryLifecycle();
    showToast(
      eqState.power_off
        ? "DJ Deck apagado — audio normal y WASAPI liberado (seguro para juegos)"
        : "DJ Deck encendido — ecualización y monitor activos"
    );
  };

  $("btn-power").addEventListener("click", () => togglePower());
  $("btn-power-resume").addEventListener("click", () => togglePower(false));

  // Bypass switch
  $("btn-bypass").addEventListener("click", () => {
    if (eqState.power_off) return;
    eqState.bypass = !eqState.bypass;
    updateBypassUi();
    scheduleApplyEq(true);
    drawSpectrumAndCurve();
  });

  // Keyboard shortcuts: B = Bypass A/B, P = Master Power OFF/ON
  window.addEventListener("keydown", (e) => {
    if (e.target.tagName === "INPUT" || e.target.tagName === "SELECT") return;
    const k = e.key.toLowerCase();
    if (k === "p" && !e.ctrlKey && !e.altKey) {
      togglePower();
    } else if (k === "b" && !e.ctrlKey && !e.altKey && !eqState.power_off) {
      eqState.bypass = !eqState.bypass;
      updateBypassUi();
      scheduleApplyEq(true);
      drawSpectrumAndCurve();
      showToast(eqState.bypass ? "Bypass A/B: audio original" : "Bypass A/B: EQ activo");
    }
  });

  // Live WASAPI FFT Monitor toggle
  $("chk-monitor").addEventListener("change", (e) => {
    eqState.live_monitor = e.target.checked;
    scheduleApplyEq(true);
    syncTelemetryLifecycle();
    showToast(
      eqState.live_monitor
        ? "Monitor FFT en vivo activado"
        : "Monitor FFT apagado (cero captura WASAPI)"
    );
  });

  // Automatically release WASAPI loopback & pause GPU canvas when minimized or covered by fullscreen game
  document.addEventListener("visibilitychange", () => {
    syncTelemetryLifecycle();
  });

  // Anti-Clip toggle
  $("chk-anticlip").addEventListener("change", (e) => {
    eqState.auto_anti_clip = e.target.checked;
    scheduleApplyEq(true);
  });

  // Device filter selector
  $("select-device-filter").addEventListener("change", (e) => {
    eqState.device_filter = e.target.value;
    scheduleApplyEq(true);
    showToast(
      e.target.value === "all"
        ? "EQ aplicado a todas las salidas"
        : `EQ dirigido a: ${e.target.value}`
    );
  });

  // Reset all to 0 dB
  $("btn-reset-all").addEventListener("click", () => {
    eqState.preamp_db = 0;
    eqState.iso_low = 0;
    eqState.iso_mid = 0;
    eqState.iso_high = 0;
    eqState.kill_low = false;
    eqState.kill_mid = false;
    eqState.kill_high = false;
    eqState.bands = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    eqState.active_preset = "flat";
    renderAllControls();
    scheduleApplyEq(true);
    showToast("Consola reiniciada a 0.0 dB (Flat)");
  });

  // APO Modal & Banner buttons
  $("btn-apo-status").addEventListener("click", () => {
    $("modal-feedback").classList.add("hidden");
    $("apo-modal").classList.remove("hidden");
  });
  $("btn-close-apo-modal").addEventListener("click", () => $("apo-modal").classList.add("hidden"));
  $("apo-modal").addEventListener("click", (e) => {
    if (e.target === $("apo-modal")) $("apo-modal").classList.add("hidden");
  });

  $("btn-modal-unlink").addEventListener("click", handleUnlinkApo);
  $("btn-banner-download").addEventListener("click", handleOpenDownload);
  $("btn-modal-download").addEventListener("click", handleOpenDownload);
  $("btn-banner-link").addEventListener("click", handleLinkApo);
  $("btn-modal-link").addEventListener("click", handleLinkApo);
  $("btn-banner-configurator").addEventListener("click", handleOpenConfigurator);
  $("btn-modal-configurator").addEventListener("click", handleOpenConfigurator);
  $("btn-banner-recheck").addEventListener("click", handleRecheckApo);
  $("btn-modal-recheck").addEventListener("click", handleRecheckApo);

  // Save custom preset modal
  $("btn-save-preset").addEventListener("click", () => {
    $("input-preset-name").value = "";
    $("preset-modal").classList.remove("hidden");
    setTimeout(() => $("input-preset-name").focus(), 30);
  });
  const closePresetModal = () => $("preset-modal").classList.add("hidden");
  $("btn-close-preset-modal").addEventListener("click", closePresetModal);
  $("btn-cancel-preset").addEventListener("click", closePresetModal);
  $("preset-modal").addEventListener("click", (e) => {
    if (e.target === $("preset-modal")) closePresetModal();
  });

  const confirmSavePreset = async () => {
    const name = $("input-preset-name").value.trim();
    if (!name) return;
    const id = `custom_${Date.now()}`;
    const preset = {
      id,
      name,
      preamp_db: eqState.preamp_db,
      iso_low: eqState.iso_low,
      iso_mid: eqState.iso_mid,
      iso_high: eqState.iso_high,
      bands: [...eqState.bands],
    };
    if (invoke) {
      try {
        eqState.custom_presets = await invoke("save_custom_preset", { preset });
      } catch (err) {
        showToast(String(err));
        return;
      }
    } else {
      eqState.custom_presets.push(preset);
    }
    eqState.active_preset = id;
    renderPresets();
    closePresetModal();
    showToast(`Preset guardado: ${name}`);
  };
  $("btn-confirm-preset").addEventListener("click", confirmSavePreset);
  $("input-preset-name").addEventListener("keydown", (e) => {
    if (e.key === "Enter") confirmSavePreset();
    if (e.key === "Escape") closePresetModal();
  });

  window.addEventListener("resize", () => drawSpectrumAndCurve());
}

async function bootstrap() {
  buildIsolatorDeck();
  buildBandsDeck();
  wireEvents();

  if (invoke) {
    try {
      const payload = await invoke("get_initial_state");
      eqState = payload.state;
      populateDevices(payload.devices, eqState.device_filter);
      renderApoStatus(payload.apo);
      updateReadoutChips(payload.apply.peak_curve_db, payload.apply.effective_preamp_db);
      if (payload.active_device) {
        $("active-device-label").textContent = `Salida activa: ${payload.active_device}`;
      }
    } catch (err) {
      console.error("Error inicializando EQ Deck:", err);
    }
  } else {
    renderApoStatus({
      installed: false,
      linked: false,
      eq_deck_txt_path: "%APPDATA%\\eq-deck\\eq_deck.txt",
      message: "Modo vista previa",
    });
  }

  renderPresets();
  renderAllControls();
  syncTelemetryLifecycle();
}

bootstrap();
