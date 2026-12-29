use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const FFT_SIZE: usize = 1024;
const SPECTRUM_BANDS: usize = 32;

#[derive(Debug, Clone, Serialize)]
pub struct AudioTelemetry {
    pub rms_l_db: f32,
    pub rms_r_db: f32,
    pub peak_l_db: f32,
    pub peak_r_db: f32,
    pub hold_l_db: f32,
    pub hold_r_db: f32,
    pub clip_l: bool,
    pub clip_r: bool,
    pub spectrum: Vec<f32>,
    pub active_device: String,
    pub capture_active: bool,
}

struct MeterShared {
    rms_l_db: f32,
    rms_r_db: f32,
    peak_l_db: f32,
    peak_r_db: f32,
    hold_l_db: f32,
    hold_r_db: f32,
    hold_l_until: Instant,
    hold_r_until: Instant,
    clip_l_until: Option<Instant>,
    clip_r_until: Option<Instant>,
    spectrum: [f32; SPECTRUM_BANDS],
    active_device: String,
    capture_active: bool,
    last_packet: Instant,
    last_poll: Instant,
}

impl MeterShared {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            rms_l_db: -60.0,
            rms_r_db: -60.0,
            peak_l_db: -60.0,
            peak_r_db: -60.0,
            hold_l_db: -60.0,
            hold_r_db: -60.0,
            hold_l_until: now,
            hold_r_until: now,
            clip_l_until: None,
            clip_r_until: None,
            spectrum: [0.0; SPECTRUM_BANDS],
            active_device: "Detectando salida...".to_string(),
            capture_active: false,
            last_packet: now - Duration::from_secs(5),
            last_poll: now,
        }
    }
}

pub struct LoopbackMeter {
    shared: Arc<Mutex<MeterShared>>,
    enabled: Arc<AtomicBool>,
}

impl LoopbackMeter {
    pub fn start(initially_enabled: bool) -> Self {
        let shared = Arc::new(Mutex::new(MeterShared::new()));
        let enabled = Arc::new(AtomicBool::new(initially_enabled));
        let bg = Arc::clone(&shared);
        let en = Arc::clone(&enabled);
        thread::spawn(move || loopback_worker(bg, en));
        Self { shared, enabled }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::SeqCst);
        if !on {
            if let Ok(mut s) = self.shared.lock() {
                s.rms_l_db = -60.0;
                s.rms_r_db = -60.0;
                s.peak_l_db = -60.0;
                s.peak_r_db = -60.0;
                s.hold_l_db = -60.0;
                s.hold_r_db = -60.0;
                s.clip_l_until = None;
                s.clip_r_until = None;
                s.spectrum = [0.0; SPECTRUM_BANDS];
                s.capture_active = false;
            }
        }
    }

    pub fn snapshot(&self) -> AudioTelemetry {
        let Ok(mut s) = self.shared.lock() else {
            return AudioTelemetry {
                rms_l_db: -60.0,
                rms_r_db: -60.0,
                peak_l_db: -60.0,
                peak_r_db: -60.0,
                hold_l_db: -60.0,
                hold_r_db: -60.0,
                clip_l: false,
                clip_r: false,
                spectrum: vec![0.0; SPECTRUM_BANDS],
                active_device: "Sin dispositivo".to_string(),
                capture_active: false,
            };
        };

        let now = Instant::now();
        let dt = now.duration_since(s.last_poll).as_secs_f32().clamp(0.005, 0.25);
        s.last_poll = now;

        // If Windows WASAPI stops sending packets during silence, smoothly decay meters
        if now.duration_since(s.last_packet) > Duration::from_millis(120) {
            let decay_db = 48.0 * dt;
            s.rms_l_db = (s.rms_l_db - decay_db).max(-60.0);
            s.rms_r_db = (s.rms_r_db - decay_db).max(-60.0);
            s.peak_l_db = (s.peak_l_db - decay_db).max(-60.0);
            s.peak_r_db = (s.peak_r_db - decay_db).max(-60.0);
            let spec_decay = (1.0 - 9.0 * dt).max(0.0);
            for v in &mut s.spectrum {
                *v *= spec_decay;
                if *v < 0.002 {
                    *v = 0.0;
                }
            }
        }

        if now > s.hold_l_until {
            s.hold_l_db = (s.hold_l_db - 22.0 * dt).max(s.peak_l_db).max(-60.0);
        }
        if now > s.hold_r_until {
            s.hold_r_db = (s.hold_r_db - 22.0 * dt).max(s.peak_r_db).max(-60.0);
        }

        let clip_l = s.clip_l_until.map(|t| now < t).unwrap_or(false);
        let clip_r = s.clip_r_until.map(|t| now < t).unwrap_or(false);

        AudioTelemetry {
            rms_l_db: s.rms_l_db,
            rms_r_db: s.rms_r_db,
            peak_l_db: s.peak_l_db,
            peak_r_db: s.peak_r_db,
            hold_l_db: s.hold_l_db,
            hold_r_db: s.hold_r_db,
            clip_l,
            clip_r,
            spectrum: s.spectrum.to_vec(),
            active_device: s.active_device.clone(),
            capture_active: s.capture_active,
        }
    }
}

pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let mut names = Vec::new();
    if let Ok(devs) = host.output_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

struct Analyzer {
    sample_rate: f32,
    ring: [f32; FFT_SIZE],
    write_pos: usize,
    samples_since_fft: usize,
    hann: [f32; FFT_SIZE],
    band_ranges: [(usize, usize); SPECTRUM_BANDS],
    re: [f32; FFT_SIZE],
    im: [f32; FFT_SIZE],
}

impl Analyzer {
    fn new(sample_rate: f32) -> Self {
        let mut hann = [0.0f32; FFT_SIZE];
        for i in 0..FFT_SIZE {
            hann[i] = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos());
        }

        let min_f = 28.0_f32.ln();
        let max_f = (18000.0_f32.min(sample_rate * 0.46)).ln();
        let bin_hz = sample_rate / FFT_SIZE as f32;
        let max_bin = FFT_SIZE / 2 - 1;
        let mut band_ranges = [(1usize, 1usize); SPECTRUM_BANDS];
        for i in 0..SPECTRUM_BANDS {
            let f0 = (min_f + (i as f32 / SPECTRUM_BANDS as f32) * (max_f - min_f)).exp();
            let f1 = (min_f + ((i + 1) as f32 / SPECTRUM_BANDS as f32) * (max_f - min_f)).exp();
            let b0 = ((f0 / bin_hz).floor() as usize).clamp(1, max_bin);
            let b1 = ((f1 / bin_hz).ceil() as usize).clamp(b0, max_bin);
            band_ranges[i] = (b0, b1);
        }

        Self {
            sample_rate,
            ring: [0.0; FFT_SIZE],
            write_pos: 0,
            samples_since_fft: 0,
            hann,
            band_ranges,
            re: [0.0; FFT_SIZE],
            im: [0.0; FFT_SIZE],
        }
    }

    fn process_interleaved(&mut self, samples: &[f32], channels: usize, shared: &Arc<Mutex<MeterShared>>) {
        if samples.is_empty() || channels == 0 {
            return;
        }
        let frames = samples.len() / channels;
        if frames == 0 {
            return;
        }

        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;

        for f in 0..frames {
            let l = samples[f * channels];
            let r = if channels > 1 {
                samples[f * channels + 1]
            } else {
                l
            };
            sum_l += l * l;
            sum_r += r * r;
            let al = l.abs();
            let ar = r.abs();
            if al > peak_l {
                peak_l = al;
            }
            if ar > peak_r {
                peak_r = ar;
            }
            let mono = 0.5 * (l + r);
            self.ring[self.write_pos] = mono;
            self.write_pos = (self.write_pos + 1) & (FFT_SIZE - 1);
            self.samples_since_fft += 1;
        }

        let rms_l = (sum_l / frames as f32).sqrt();
        let rms_r = (sum_r / frames as f32).sqrt();
        let rms_l_db = amp_to_db(rms_l);
        let rms_r_db = amp_to_db(rms_r);
        let peak_l_db = amp_to_db(peak_l);
        let peak_r_db = amp_to_db(peak_r);

        let mut new_spec: Option<[f32; SPECTRUM_BANDS]> = None;
        let hop = (self.sample_rate as usize / 36).max(256);
        if self.samples_since_fft >= hop {
            self.samples_since_fft = 0;
            for i in 0..FFT_SIZE {
                let idx = (self.write_pos + i) & (FFT_SIZE - 1);
                self.re[i] = self.ring[idx] * self.hann[i];
                self.im[i] = 0.0;
            }
            fft_radix2(&mut self.re, &mut self.im);
            let norm = 2.0 / (FFT_SIZE as f32 * 0.5);
            let mut bands = [0.0f32; SPECTRUM_BANDS];
            for (bi, &(b0, b1)) in self.band_ranges.iter().enumerate() {
                let mut max_mag = 0.0f32;
                let mut avg_sq = 0.0f32;
                let count = (b1 - b0 + 1) as f32;
                for k in b0..=b1 {
                    let mag = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm;
                    if mag > max_mag {
                        max_mag = mag;
                    }
                    avg_sq += mag * mag;
                }
                let combined = 0.65 * max_mag + 0.35 * (avg_sq / count).sqrt();
                let db = amp_to_db(combined);
                // Map -62 dB .. -2 dB -> 0.0 .. 1.0 with slight high-frequency tilt compensation
                let tilt = (bi as f32 / SPECTRUM_BANDS as f32) * 5.5;
                bands[bi] = ((db + 62.0 + tilt) / 60.0).clamp(0.0, 1.0);
            }
            new_spec = Some(bands);
        }

        if let Ok(mut s) = shared.lock() {
            let now = Instant::now();
            s.last_packet = now;
            s.capture_active = true;
            // Smooth attack / release
            s.rms_l_db = smooth_db(s.rms_l_db, rms_l_db, 0.55, 0.22);
            s.rms_r_db = smooth_db(s.rms_r_db, rms_r_db, 0.55, 0.22);
            s.peak_l_db = smooth_db(s.peak_l_db, peak_l_db, 0.85, 0.28);
            s.peak_r_db = smooth_db(s.peak_r_db, peak_r_db, 0.85, 0.28);

            if peak_l_db >= s.hold_l_db {
                s.hold_l_db = peak_l_db;
                s.hold_l_until = now + Duration::from_millis(900);
            }
            if peak_r_db >= s.hold_r_db {
                s.hold_r_db = peak_r_db;
                s.hold_r_until = now + Duration::from_millis(900);
            }
            if peak_l >= 0.985 {
                s.clip_l_until = Some(now + Duration::from_millis(1600));
            }
            if peak_r >= 0.985 {
                s.clip_r_until = Some(now + Duration::from_millis(1600));
            }

            if let Some(bands) = new_spec {
                for i in 0..SPECTRUM_BANDS {
                    let prev = s.spectrum[i];
                    let next = bands[i];
                    s.spectrum[i] = if next > prev {
                        prev + (next - prev) * 0.65
                    } else {
                        prev + (next - prev) * 0.26
                    };
                }
            }
        }
    }
}

#[inline]
fn amp_to_db(amp: f32) -> f32 {
    if amp <= 1e-6 {
        -60.0
    } else {
        (20.0 * amp.log10()).clamp(-60.0, 0.0)
    }
}

#[inline]
fn smooth_db(prev: f32, next: f32, attack: f32, release: f32) -> f32 {
    let k = if next > prev { attack } else { release };
    prev + (next - prev) * k
}

fn fft_radix2(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let n = FFT_SIZE;
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / len as f32;
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut i = 0;
        while i < n {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                let next_w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
                w_im = next_w_im;
            }
            i += len;
        }
        len <<= 1;
    }
}

fn loopback_worker(shared: Arc<Mutex<MeterShared>>, enabled: Arc<AtomicBool>) {
    // One-time initial active device name lookup even if meter starts paused
    if let Some(dev) = cpal::default_host().default_output_device() {
        if let Ok(name) = dev.name() {
            if let Ok(mut s) = shared.lock() {
                s.active_device = name;
            }
        }
    }

    'outer_reopen: loop {
        if !enabled.load(Ordering::Relaxed) {
            if let Ok(mut s) = shared.lock() {
                s.capture_active = false;
            }
            thread::sleep(Duration::from_millis(200));
            continue;
        }

        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            if let Ok(mut s) = shared.lock() {
                s.active_device = "Sin salida de audio".to_string();
                s.capture_active = false;
            }
            thread::sleep(Duration::from_millis(2000));
            continue;
        };

        let dev_name = device
            .name()
            .unwrap_or_else(|_| "Salida predeterminada".to_string());
        if let Ok(mut s) = shared.lock() {
            s.active_device = dev_name.clone();
        }

        let Ok(supported) = device.default_output_config() else {
            thread::sleep(Duration::from_millis(1200));
            continue;
        };

        let sample_rate = supported.sample_rate().0 as f32;
        let channels = supported.channels() as usize;
        let sample_format = supported.sample_format();
        let stream_cfg: cpal::StreamConfig = supported.config();

        let shared_cb = Arc::clone(&shared);
        let error_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let err_cb_flag = Arc::clone(&error_flag);
        let mut analyzer = Analyzer::new(sample_rate);

        let stream_res = match sample_format {
            cpal::SampleFormat::F32 => device.build_input_stream(
                &stream_cfg,
                move |data: &[f32], _| {
                    analyzer.process_interleaved(data, channels, &shared_cb);
                },
                move |_| {
                    err_cb_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                },
                None,
            ),
            cpal::SampleFormat::I16 => {
                let mut buf = Vec::<f32>::new();
                device.build_input_stream(
                    &stream_cfg,
                    move |data: &[i16], _| {
                        buf.clear();
                        buf.extend(data.iter().map(|&v| v as f32 / 32768.0));
                        analyzer.process_interleaved(&buf, channels, &shared_cb);
                    },
                    move |_| {
                        err_cb_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                    },
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let mut buf = Vec::<f32>::new();
                device.build_input_stream(
                    &stream_cfg,
                    move |data: &[u16], _| {
                        buf.clear();
                        buf.extend(data.iter().map(|&v| (v as f32 / 32768.0) - 1.0));
                        analyzer.process_interleaved(&buf, channels, &shared_cb);
                    },
                    move |_| {
                        err_cb_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                    },
                    None,
                )
            }
            _ => {
                thread::sleep(Duration::from_millis(1500));
                continue;
            }
        };

        let Ok(stream) = stream_res else {
            if let Ok(mut s) = shared.lock() {
                s.capture_active = false;
            }
            thread::sleep(Duration::from_millis(2500));
            continue;
        };

        if stream.play().is_err() {
            thread::sleep(Duration::from_millis(2500));
            continue;
        }

        if let Ok(mut s) = shared.lock() {
            s.capture_active = true;
        }

        // Stay attached until paused, error, or Windows default output device switches (checked gently every 4.5s)
        let mut ticks_since_dev_check = 0u32;
        loop {
            thread::sleep(Duration::from_millis(150));
            if !enabled.load(Ordering::Relaxed) {
                break;
            }
            if error_flag.load(Ordering::Relaxed) {
                drop(stream);
                // Back off gently so fullscreen games initializing WASAPI aren't contended
                thread::sleep(Duration::from_millis(2500));
                continue 'outer_reopen;
            }
            ticks_since_dev_check += 1;
            if ticks_since_dev_check >= 30 {
                ticks_since_dev_check = 0;
                let current_name = cpal::default_host()
                    .default_output_device()
                    .and_then(|d| d.name().ok())
                    .unwrap_or_default();
                if !current_name.is_empty() && current_name != dev_name {
                    break;
                }
            }
        }
        drop(stream);
    }
}
