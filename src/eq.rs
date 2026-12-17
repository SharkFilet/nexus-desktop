use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const EQ_BANDS: usize = 10;
pub const EQ_MIN_DB: f32 = -12.0;
pub const EQ_MAX_DB: f32 = 12.0;
pub const EQ_FREQS: [f32; EQ_BANDS] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const EQ_LABELS: [&str; EQ_BANDS] = [
    "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

#[derive(Debug, Clone, Copy)]
pub struct EqPreset {
    pub name: &'static str,
    pub preamp_db: f32,
    pub bands: [f32; EQ_BANDS],
}

pub const EQ_PRESETS: [EqPreset; 9] = [
    EqPreset {
        name: "Flat",
        preamp_db: 0.0,
        bands: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    EqPreset {
        name: "Bass Boost",
        preamp_db: -2.0,
        bands: [5.5, 4.5, 3.0, 1.5, 0.0, 0.0, 0.5, 1.0, 1.5, 1.5],
    },
    EqPreset {
        name: "Dell Speakers",
        preamp_db: -1.0,
        bands: [-1.5, 2.5, 3.0, 1.0, -0.5, 0.5, 2.0, 2.5, 2.0, 1.0],
    },
    EqPreset {
        name: "Studio Reference",
        preamp_db: -0.5,
        bands: [1.0, 0.5, 0.0, -0.5, 0.0, 0.0, 0.5, 1.0, 1.5, 1.0],
    },
    EqPreset {
        name: "Vocal / Podcast",
        preamp_db: -1.0,
        bands: [-3.0, -2.0, -1.0, 1.5, 3.5, 4.0, 3.0, 1.5, 0.0, -1.0],
    },
    EqPreset {
        name: "Acoustic",
        preamp_db: -1.0,
        bands: [1.5, 2.0, 1.5, 0.5, 1.0, 1.5, 2.0, 2.5, 2.0, 1.5],
    },
    EqPreset {
        name: "Electronic",
        preamp_db: -2.0,
        bands: [4.5, 4.0, 1.5, -0.5, -1.5, 0.5, 2.0, 3.0, 3.5, 3.0],
    },
    EqPreset {
        name: "Rock",
        preamp_db: -1.5,
        bands: [3.5, 2.5, 1.0, -1.0, -1.5, 0.5, 2.5, 3.5, 3.0, 2.0],
    },
    EqPreset {
        name: "Late Night",
        preamp_db: -1.0,
        bands: [2.5, 2.0, 1.0, 0.0, -0.5, 0.0, -1.0, -2.0, -2.5, -3.0],
    },
];

fn default_eq_preset() -> String {
    "Flat".to_string()
}

fn default_eq_bands() -> [f32; EQ_BANDS] {
    [0.0; EQ_BANDS]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EqConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_eq_preset")]
    pub preset: String,
    #[serde(default)]
    pub preamp_db: f32,
    #[serde(default = "default_eq_bands")]
    pub bands: [f32; EQ_BANDS],
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: default_eq_preset(),
            preamp_db: 0.0,
            bands: default_eq_bands(),
        }
    }
}

impl EqConfig {
    pub fn clamp_db(v: f32) -> f32 {
        if !v.is_finite() {
            return 0.0;
        }
        (v.clamp(EQ_MIN_DB, EQ_MAX_DB) * 2.0).round() / 2.0
    }

    pub fn apply_preset(&mut self, name: &str) -> bool {
        if let Some(p) = EQ_PRESETS.iter().find(|p| p.name == name) {
            self.preset = p.name.to_string();
            self.preamp_db = p.preamp_db;
            self.bands = p.bands;
            if name != "Flat" {
                self.enabled = true;
            }
            true
        } else {
            false
        }
    }

    pub fn reset_flat(&mut self) {
        self.preset = "Flat".to_string();
        self.preamp_db = 0.0;
        self.bands = [0.0; EQ_BANDS];
    }
}

#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.95 {
        x
    } else {
        x.signum() * (0.95 + 0.05 * ((ax - 0.95) / 0.05).tanh())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn set_low_shelf(&mut self, sample_rate: f32, freq: f32, gain_db: f32, q: f32) {
        if gain_db.abs() < 0.01 {
            self.set_unity();
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq.clamp(10.0, sample_rate * 0.45) / sample_rate);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = (sin_w * 0.5) * ((a + 1.0 / a) * (1.0 / q - 1.0) + 2.0).max(0.0).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha;

        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    pub fn set_peaking(&mut self, sample_rate: f32, freq: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.01 {
            self.set_unity();
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq.clamp(10.0, sample_rate * 0.45) / sample_rate);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha / a;

        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    pub fn set_high_shelf(&mut self, sample_rate: f32, freq: f32, gain_db: f32, q: f32) {
        if gain_db.abs() < 0.01 {
            self.set_unity();
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq.clamp(10.0, sample_rate * 0.45) / sample_rate);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = (sin_w * 0.5) * ((a + 1.0 / a) * (1.0 / q - 1.0) + 2.0).max(0.0).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha;

        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    fn set_unity(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    fn set_normalized(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv_a0 = if a0.abs() > 1e-12 { 1.0 / a0 } else { 1.0 };
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        let mut z1 = self.b1 * x - self.a1 * y + self.z2;
        let mut z2 = self.b2 * x - self.a2 * y;
        if z1.abs() < 1e-24 || !z1.is_finite() {
            z1 = 0.0;
        }
        if z2.abs() < 1e-24 || !z2.is_finite() {
            z2 = 0.0;
        }
        self.z1 = z1;
        self.z2 = z2;
        if y.is_finite() { y } else { 0.0 }
    }

    pub fn magnitude_db(&self, freq: f32, sample_rate: f32) -> f32 {
        let w = 2.0 * PI * (freq / sample_rate.max(1.0));
        let cos1 = w.cos();
        let sin1 = w.sin();
        let cos2 = (2.0 * w).cos();
        let sin2 = (2.0 * w).sin();

        let num_r = self.b0 + self.b1 * cos1 + self.b2 * cos2;
        let num_i = -(self.b1 * sin1 + self.b2 * sin2);
        let den_r = 1.0 + self.a1 * cos1 + self.a2 * cos2;
        let den_i = -(self.a1 * sin1 + self.a2 * sin2);

        let num_sq = num_r * num_r + num_i * num_i;
        let den_sq = (den_r * den_r + den_i * den_i).max(1e-12);
        let mag_sq = (num_sq / den_sq).max(1e-12);
        10.0 * mag_sq.log10()
    }
}

pub struct StereoEqProcessor {
    sample_rate: f32,
    enabled: bool,
    preamp_gain: f32,
    left: [Biquad; EQ_BANDS],
    right: [Biquad; EQ_BANDS],
}

impl StereoEqProcessor {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000.0),
            enabled: false,
            preamp_gain: 1.0,
            left: [Biquad::identity(); EQ_BANDS],
            right: [Biquad::identity(); EQ_BANDS],
        }
    }

    pub fn update(&mut self, enabled: bool, preamp_db: f32, bands: &[f32; EQ_BANDS]) {
        self.enabled = enabled;
        if !enabled {
            self.preamp_gain = 1.0;
            for i in 0..EQ_BANDS {
                self.left[i].set_unity();
                self.right[i].set_unity();
            }
            return;
        }
        self.preamp_gain = db_to_linear(EqConfig::clamp_db(preamp_db));
        for (i, &freq) in EQ_FREQS.iter().enumerate() {
            let g = EqConfig::clamp_db(bands[i]);
            if i == 0 {
                self.left[i].set_low_shelf(self.sample_rate, freq, g, 0.707);
                self.right[i].set_low_shelf(self.sample_rate, freq, g, 0.707);
            } else if i + 1 == EQ_BANDS {
                self.left[i].set_high_shelf(self.sample_rate, freq, g, 0.707);
                self.right[i].set_high_shelf(self.sample_rate, freq, g, 0.707);
            } else {
                self.left[i].set_peaking(self.sample_rate, freq, 1.41, g);
                self.right[i].set_peaking(self.sample_rate, freq, 1.41, g);
            }
        }
    }

    #[inline]
    pub fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.enabled {
            return (l, r);
        }
        let mut xl = l * self.preamp_gain;
        let mut xr = r * self.preamp_gain;
        for i in 0..EQ_BANDS {
            xl = self.left[i].process(xl);
            xr = self.right[i].process(xr);
        }
        (soft_limit(xl), soft_limit(xr))
    }

    #[cfg_attr(any(target_os = "macos", target_arch = "wasm32"), allow(dead_code))]
    pub fn process_i16_interleaved(&mut self, pcm: &mut [u8], volume: f32) {
        if !self.enabled && (volume - 1.0).abs() <= 0.01 {
            return;
        }
        let inv_i16 = 1.0 / 32768.0_f32;
        for frame in pcm.chunks_exact_mut(4) {
            let l_in = i16::from_le_bytes([frame[0], frame[1]]) as f32 * inv_i16;
            let r_in = i16::from_le_bytes([frame[2], frame[3]]) as f32 * inv_i16;
            let (mut l_out, mut r_out) = self.process_frame(l_in, r_in);
            l_out = soft_limit(l_out * volume);
            r_out = soft_limit(r_out * volume);
            let l_i16 = (l_out * 32767.0).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            let r_i16 = (r_out * 32767.0).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            let lb = l_i16.to_le_bytes();
            let rb = r_i16.to_le_bytes();
            frame[0] = lb[0];
            frame[1] = lb[1];
            frame[2] = rb[0];
            frame[3] = rb[1];
        }
    }

    pub fn curve_db(
        enabled: bool,
        preamp_db: f32,
        bands: &[f32; EQ_BANDS],
        freq: f32,
        sample_rate: f32,
    ) -> f32 {
        if !enabled {
            return 0.0;
        }
        let sr = sample_rate.max(8000.0);
        let mut db = EqConfig::clamp_db(preamp_db);
        let mut b = Biquad::identity();
        for (i, &band_freq) in EQ_FREQS.iter().enumerate() {
            let g = EqConfig::clamp_db(bands[i]);
            if i == 0 {
                b.set_low_shelf(sr, band_freq, g, 0.707);
            } else if i + 1 == EQ_BANDS {
                b.set_high_shelf(sr, band_freq, g, 0.707);
            } else {
                b.set_peaking(sr, band_freq, 1.41, g);
            }
            db += b.magnitude_db(freq, sr);
        }
        db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_eq_is_unity_magnitude() {
        let bands = [0.0; EQ_BANDS];
        for f in [32.0, 250.0, 1000.0, 8000.0] {
            let db = StereoEqProcessor::curve_db(true, 0.0, &bands, f, 44100.0);
            assert!(db.abs() < 0.01, "Expected ~0 dB at {f} Hz, got {db}");
        }
    }

    #[test]
    fn peaking_1k_boost_matches_target_gain() {
        let mut bands = [0.0; EQ_BANDS];
        bands[5] = 6.0; // 1k Hz
        let db = StereoEqProcessor::curve_db(true, 0.0, &bands, 1000.0, 44100.0);
        assert!((db - 6.0).abs() < 0.3, "Expected +6 dB at 1kHz, got {db}");
    }

    #[test]
    fn bypass_is_exact_passthrough() {
        let mut dsp = StereoEqProcessor::new(44100.0);
        dsp.update(false, 6.0, &[12.0; EQ_BANDS]);
        let (l, r) = dsp.process_frame(0.25, -0.5);
        assert_eq!(l, 0.25);
        assert_eq!(r, -0.5);
    }

    #[test]
    fn soft_limiter_keeps_extreme_boost_bounded() {
        let mut dsp = StereoEqProcessor::new(44100.0);
        dsp.update(true, 12.0, &[12.0; EQ_BANDS]);
        let mut peak = 0.0_f32;
        for i in 0..512 {
            let s = (2.0 * PI * 1000.0 * (i as f32 / 44100.0)).sin() * 0.9;
            let (l, r) = dsp.process_frame(s, s);
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak <= 1.001, "Limiter exceeded 1.0: {peak}");
    }
}
