use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BAND_FREQS: [f64; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPreset {
    pub id: String,
    pub name: String,
    pub preamp_db: f64,
    pub iso_low: f64,
    pub iso_mid: f64,
    pub iso_high: f64,
    pub bands: [f64; 10],
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqState {
    #[serde(default)]
    pub power_off: bool,
    #[serde(default = "default_true")]
    pub live_monitor: bool,
    pub bypass: bool,
    pub auto_anti_clip: bool,
    pub preamp_db: f64,
    pub iso_low: f64,
    pub iso_mid: f64,
    pub iso_high: f64,
    pub kill_low: bool,
    pub kill_mid: bool,
    pub kill_high: bool,
    pub bands: [f64; 10],
    pub active_preset: String,
    pub booth_theme: String,
    pub device_filter: String,
    pub custom_presets: Vec<CustomPreset>,
}

impl Default for EqState {
    fn default() -> Self {
        Self {
            power_off: false,
            live_monitor: true,
            bypass: false,
            auto_anti_clip: false,
            preamp_db: 0.0,
            iso_low: 0.0,
            iso_mid: 0.0,
            iso_high: 0.0,
            kill_low: false,
            kill_mid: false,
            kill_high: false,
            bands: [0.0; 10],
            active_preset: "flat".to_string(),
            booth_theme: "bunker".to_string(),
            device_filter: "all".to_string(),
            custom_presets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub effective_preamp_db: f64,
    pub peak_curve_db: f64,
    pub eq_file_path: String,
    pub apo_linked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApoStatus {
    pub installed: bool,
    pub linked: bool,
    pub apo_dir: Option<String>,
    pub config_txt_path: Option<String>,
    pub eq_deck_txt_path: String,
    pub configurator_path: Option<String>,
    pub message: String,
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("dj-deck");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn state_file_path() -> PathBuf {
    app_data_dir().join("state.json")
}

pub fn shared_apo_dir() -> PathBuf {
    let base = std::env::var("PROGRAMDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\ProgramData"));
    let dir = base.join("dj-deck");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn eq_deck_txt_path() -> PathBuf {
    shared_apo_dir().join("dj_deck.txt")
}

pub fn load_state() -> EqState {
    let path = state_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<EqState>(&raw) {
            sanitize_state(&mut parsed);
            return parsed;
        }
    }
    EqState::default()
}

pub fn save_state(state: &EqState) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(state_file_path(), json).map_err(|e| e.to_string())
}

pub fn sanitize_state(s: &mut EqState) {
    s.preamp_db = s.preamp_db.clamp(-12.0, 20.0);
    s.iso_low = s.iso_low.clamp(-12.0, 15.0);
    s.iso_mid = s.iso_mid.clamp(-12.0, 15.0);
    s.iso_high = s.iso_high.clamp(-12.0, 15.0);
    for b in &mut s.bands {
        *b = b.clamp(-12.0, 15.0);
    }
    if s.booth_theme.is_empty() || s.booth_theme == "solomun" {
        s.booth_theme = "bunker".to_string();
    } else if s.booth_theme == "taleofus" {
        s.booth_theme = "afterglow".to_string();
    } else if s.booth_theme == "madonna" {
        s.booth_theme = "vinyl".to_string();
    }
    if s.device_filter.trim().is_empty() {
        s.device_filter = "all".to_string();
    }
}

fn find_apo_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(r"C:\Program Files\EqualizerAPO"),
        PathBuf::from(r"C:\Program Files (x86)\EqualizerAPO"),
    ];
    for dir in candidates {
        if dir.join("config").join("config.txt").exists() || dir.exists() {
            return Some(dir);
        }
    }
    None
}

fn find_configurator(apo_dir: &Path) -> Option<PathBuf> {
    for name in ["DeviceSelector.exe", "Configurator.exe"] {
        let p = apo_dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

pub fn check_apo_status() -> ApoStatus {
    let eq_txt = eq_deck_txt_path();
    let eq_txt_str = eq_txt.to_string_lossy().to_string();

    let Some(apo_dir) = find_apo_dir() else {
        return ApoStatus {
            installed: false,
            linked: false,
            apo_dir: None,
            config_txt_path: None,
            eq_deck_txt_path: eq_txt_str,
            configurator_path: None,
            message: "Equalizer APO no está instalado todavía. Instálalo una sola vez para aplicar EQ a todo Windows con 0 ms de latencia.".to_string(),
        };
    };

    let config_txt = apo_dir.join("config").join("config.txt");
    let configurator = find_configurator(&apo_dir);

    let linked = if let Ok(content) = fs::read_to_string(&config_txt) {
        let lower = content.to_lowercase();
        let target_lower = eq_txt_str.to_lowercase();
        lower.lines().any(|line| {
            let trimmed = line.trim();
            !trimmed.starts_with('#')
                && trimmed.starts_with("include:")
                && trimmed.contains(&target_lower)
        })
    } else {
        false
    };

    let message = if linked {
        "Motor Equalizer APO vinculado y activo (0 ms latencia).".to_string()
    } else {
        "Equalizer APO detectado, pero aún no está vinculado a DJ Deck. Pulsa «Vincular APO» una sola vez.".to_string()
    };

    ApoStatus {
        installed: true,
        linked,
        apo_dir: Some(apo_dir.to_string_lossy().to_string()),
        config_txt_path: Some(config_txt.to_string_lossy().to_string()),
        eq_deck_txt_path: eq_txt_str,
        configurator_path: configurator.map(|p| p.to_string_lossy().to_string()),
        message,
    }
}

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl BiquadCoeffs {
    fn peaking(fc: f64, q: f64, gain_db: f64, fs: f64) -> Self {
        if gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * fc / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    fn low_shelf(fc: f64, q: f64, gain_db: f64, fs: f64) -> Self {
        if gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * fc / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    fn high_shelf(fc: f64, q: f64, gain_db: f64, fs: f64) -> Self {
        if gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * fc / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    fn mag_db(&self, freq: f64, fs: f64) -> f64 {
        let w = 2.0 * PI * freq / fs;
        let cos1 = w.cos();
        let sin1 = w.sin();
        let cos2 = (2.0 * w).cos();
        let sin2 = (2.0 * w).sin();
        let num_re = self.b0 + self.b1 * cos1 + self.b2 * cos2;
        let num_im = -(self.b1 * sin1 + self.b2 * sin2);
        let den_re = 1.0 + self.a1 * cos1 + self.a2 * cos2;
        let den_im = -(self.a1 * sin1 + self.a2 * sin2);
        let num_sq = num_re * num_re + num_im * num_im;
        let den_sq = (den_re * den_re + den_im * den_im).max(1e-18);
        10.0 * (num_sq / den_sq).max(1e-18).log10()
    }
}

pub fn compute_peak_curve_db(state: &EqState) -> f64 {
    let fs = 48000.0;
    let low_gain = if state.kill_low { -24.0 } else { state.iso_low };
    let mid_gain = if state.kill_mid { -24.0 } else { state.iso_mid };
    let high_gain = if state.kill_high { -24.0 } else { state.iso_high };

    let mut filters = Vec::with_capacity(13);
    filters.push(BiquadCoeffs::low_shelf(95.0, 0.71, low_gain, fs));
    filters.push(BiquadCoeffs::peaking(1000.0, 0.70, mid_gain, fs));
    filters.push(BiquadCoeffs::high_shelf(8500.0, 0.71, high_gain, fs));
    for (i, &freq) in BAND_FREQS.iter().enumerate() {
        filters.push(BiquadCoeffs::peaking(freq, 1.41, state.bands[i], fs));
    }

    let mut peak = f64::NEG_INFINITY;
    let steps = 96;
    let min_log = 20.0_f64.ln();
    let max_log = 20000.0_f64.ln();
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let freq = (min_log + t * (max_log - min_log)).exp();
        let mut total_db = 0.0;
        for f in &filters {
            total_db += f.mag_db(freq, fs);
        }
        if total_db > peak {
            peak = total_db;
        }
    }
    if !peak.is_finite() {
        0.0
    } else {
        peak
    }
}

pub fn write_apo_config(state: &EqState) -> Result<ApplyResult, String> {
    let peak_curve_db = compute_peak_curve_db(state);
    let effective_preamp_db = if state.power_off || state.bypass {
        0.0
    } else if state.auto_anti_clip {
        (state.preamp_db - peak_curve_db.max(0.0)).clamp(-24.0, 20.0)
    } else {
        state.preamp_db.clamp(-12.0, 20.0)
    };

    let mut out = String::with_capacity(1024);
    out.push_str("# DJ Deck — Consola DJ Global (100% Offline, GPL-3.0-or-later)\n");
    out.push_str("# Generado automáticamente. No editar a mano.\n");

    if state.power_off {
        out.push_str("# APAGADO (MODO NORMAL) — 0 filtros activos, audio 100% original\n");
    } else if state.bypass {
        out.push_str("# BYPASS ACTIVO — audio pasando sin procesar\n");
    } else {
        let dev = state.device_filter.trim();
        if dev.is_empty() || dev.eq_ignore_ascii_case("all") {
            out.push_str("Device: all\n");
        } else {
            // Equalizer APO matches against "<ConnectionName> <DeviceName>" without parentheses
            let apo_dev = dev
                .replace('(', " ")
                .replace(')', " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!("Device: {}\n", apo_dev));
        }

        if effective_preamp_db.abs() >= 0.05 {
            out.push_str(&format!("Preamp: {:.2} dB\n", effective_preamp_db));
        }

        let low_gain = if state.kill_low { -24.0 } else { state.iso_low };
        let mid_gain = if state.kill_mid { -24.0 } else { state.iso_mid };
        let high_gain = if state.kill_high { -24.0 } else { state.iso_high };

        if low_gain.abs() >= 0.05 {
            out.push_str(&format!(
                "Filter: ON LSC Fc 95 Hz Gain {:.2} dB Q 0.71\n",
                low_gain
            ));
        }
        if mid_gain.abs() >= 0.05 {
            out.push_str(&format!(
                "Filter: ON PK Fc 1000 Hz Gain {:.2} dB Q 0.70\n",
                mid_gain
            ));
        }
        if high_gain.abs() >= 0.05 {
            out.push_str(&format!(
                "Filter: ON HSC Fc 8500 Hz Gain {:.2} dB Q 0.71\n",
                high_gain
            ));
        }

        for (i, &freq) in BAND_FREQS.iter().enumerate() {
            let g = state.bands[i];
            if g.abs() >= 0.05 {
                out.push_str(&format!(
                    "Filter: ON PK Fc {:.0} Hz Gain {:.2} dB Q 1.41\n",
                    freq, g
                ));
            }
        }
    }

    let path = eq_deck_txt_path();
    fs::write(&path, out).map_err(|e| format!("No se pudo escribir dj_deck.txt: {}", e))?;
    let status = check_apo_status();

    Ok(ApplyResult {
        effective_preamp_db,
        peak_curve_db,
        eq_file_path: path.to_string_lossy().to_string(),
        apo_linked: status.linked,
    })
}

pub fn link_equalizer_apo() -> Result<ApoStatus, String> {
    let status = check_apo_status();
    if !status.installed {
        return Err("Equalizer APO no está instalado todavía en C:\\Program Files\\EqualizerAPO.".to_string());
    }
    let config_txt = status
        .config_txt_path
        .ok_or_else(|| "No se encontró config.txt de Equalizer APO.".to_string())?;
    let eq_txt = eq_deck_txt_path().to_string_lossy().to_string();

    // Ensure eq_deck.txt exists before linking
    if !Path::new(&eq_txt).exists() {
        let _ = write_apo_config(&load_state());
    }

    let script_path = app_data_dir().join("link_apo.ps1");
    let escaped_config = config_txt.replace('\'', "''");
    let escaped_eq = eq_txt.replace('\'', "''");
    let escaped_dir = shared_apo_dir().to_string_lossy().replace('\'', "''");
    let script = format!(
        r##"$ErrorActionPreference = 'Stop'
$cfg = '{cfg}'
$eq = '{eq}'
$eqDir = '{dir}'
New-Item -ItemType Directory -Force -Path $eqDir | Out-Null
# Grant Users (S-1-5-32-545) Modify and LOCAL SERVICE / audiosrv (S-1-5-19) Read
& icacls $eqDir /grant "*S-1-5-32-545:(OI)(CI)M" /grant "*S-1-5-19:(OI)(CI)R" | Out-Null
if (-not (Test-Path "$cfg.djdeck.bak") -and (Test-Path $cfg)) {{
    Copy-Item -Path $cfg -Destination "$cfg.djdeck.bak" -Force
}}
$lines = @()
if (Test-Path $cfg) {{
    $lines = Get-Content -Path $cfg -Encoding UTF8
}}
$cleaned = @()
$hasInclude = $false
foreach ($line in $lines) {{
    $trim = $line.Trim()
    if ($trim -match '^Preamp:\s*-6\s*dB$' -or $trim -match '^Include:\s*example\.txt$' -or $trim -match '^GraphicEQ:\s*25\s+0;') {{
        $cleaned += "# [Desactivado por DJ Deck] $line"
        continue
    }}
    if ($trim -match '^#\s*Vinculado con (EQ|DJ) Deck$') {{
        continue
    }}
    if ($trim -match '^Include:' -and ($trim -like '*eq_deck.txt*' -or $trim -like '*dj_deck.txt*')) {{
        if (-not $hasInclude) {{
            $cleaned += "# Vinculado con DJ Deck"
            $cleaned += "Include: $eq"
            $hasInclude = $true
        }}
        continue
    }}
    $cleaned += $line
}}
if (-not $hasInclude) {{
    $cleaned += ""
    $cleaned += "# Vinculado con DJ Deck"
    $cleaned += "Include: $eq"
}}
Set-Content -Path $cfg -Value $cleaned -Encoding UTF8
# Reload Windows Audio service so newly installed APO hooks engage immediately
try {{ Restart-Service -Name audiosrv -Force -ErrorAction SilentlyContinue }} catch {{}}
"##,
        cfg = escaped_config,
        eq = escaped_eq,
        dir = escaped_dir
    );

    fs::write(&script_path, script).map_err(|e| e.to_string())?;

    let ps_cmd = format!(
        "$p = '{}'; Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList ('-NoProfile -ExecutionPolicy Bypass -File \"' + $p + '\"')",
        script_path.to_string_lossy().replace('\'', "''")
    );

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
        .output()
        .map_err(|e| format!("Error al lanzar elevación UAC: {}", e))?;

    let _ = fs::remove_file(&script_path);

    if !out.status.success() {
        return Err("Se canceló el permiso de administrador o falló la vinculación.".to_string());
    }

    let new_status = check_apo_status();
    if !new_status.linked {
        return Err("No se pudo confirmar la línea Include en config.txt.".to_string());
    }
    Ok(new_status)
}

pub fn unlink_equalizer_apo() -> Result<ApoStatus, String> {
    let status = check_apo_status();
    // Always clear dj_deck.txt immediately even if APO isn't installed
    let _ = fs::write(
        eq_deck_txt_path(),
        "# DJ Deck — Desvinculado (audio 100% original)\n",
    );
    if !status.installed {
        return Ok(check_apo_status());
    }
    let config_txt = status
        .config_txt_path
        .ok_or_else(|| "No se encontró config.txt de Equalizer APO.".to_string())?;

    let script_path = app_data_dir().join("unlink_apo.ps1");
    let escaped_config = config_txt.replace('\'', "''");
    let script = format!(
        r##"$ErrorActionPreference = 'Stop'
$cfg = '{cfg}'
if (Test-Path $cfg) {{
    $lines = Get-Content -Path $cfg -Encoding UTF8
    $cleaned = @()
    foreach ($line in $lines) {{
        $trim = $line.Trim()
        if ($trim -match '^#\s*Vinculado con (EQ|DJ) Deck$') {{ continue }}
        if ($trim -match '^Include:' -and ($trim -like '*eq_deck.txt*' -or $trim -like '*dj_deck.txt*')) {{ continue }}
        $cleaned += $line
    }}
    Set-Content -Path $cfg -Value $cleaned -Encoding UTF8
}}
try {{ Restart-Service -Name audiosrv -Force -ErrorAction SilentlyContinue }} catch {{}}
"##,
        cfg = escaped_config
    );

    fs::write(&script_path, script).map_err(|e| e.to_string())?;
    let ps_cmd = format!(
        "$p = '{}'; Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList ('-NoProfile -ExecutionPolicy Bypass -File \"' + $p + '\"')",
        script_path.to_string_lossy().replace('\'', "''")
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
        .output()
        .map_err(|e| format!("Error al lanzar elevación UAC: {}", e))?;
    let _ = fs::remove_file(&script_path);
    if !out.status.success() {
        return Err("Se canceló el permiso de administrador al desvincular APO.".to_string());
    }
    Ok(check_apo_status())
}

pub fn open_apo_configurator() -> Result<(), String> {
    let status = check_apo_status();
    let Some(path) = status.configurator_path else {
        return Err("No se encontró DeviceSelector.exe ni Configurator.exe de Equalizer APO.".to_string());
    };
    let work_dir = status
        .apo_dir
        .unwrap_or_else(|| {
            Path::new(&path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    let ps_cmd = format!(
        "Start-Process -FilePath '{}' -WorkingDirectory '{}' -Verb RunAs",
        path.replace('\'', "''"),
        work_dir.replace('\'', "''")
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
        .spawn()
        .map_err(|e| format!("No se pudo abrir el configurador APO: {}", e))?;
    Ok(())
}

pub fn open_apo_website() -> Result<(), String> {
    Command::new("rundll32.exe")
        .args([
            "url.dll,FileProtocolHandler",
            "https://sourceforge.net/projects/equalizerapo/",
        ])
        .spawn()
        .map_err(|e| format!("No se pudo abrir el navegador: {}", e))?;
    Ok(())
}
