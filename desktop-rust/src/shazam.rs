use base64::Engine;
use serde_json::json;
use std::f64::consts::PI;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const SAMPLE_RATE_HZ: u32 = 16_000;
const DATA_URI_PREFIX: &str = "data:audio/vnd.shazam.sig;base64,";
const HEADER_SIZE: usize = 48;
const HEADER_MAGIC1: u32 = 0xCAFE_2580;
const HEADER_MAGIC2: u32 = 0x9411_9C00;
const HEADER_MAGIC3: u32 = (15 << 19) + 0x4_0000; // 0x007C0000
const SHIFTED_SR_16K: u32 = 3 << 27;

#[derive(Clone, Debug, PartialEq)]
pub struct FrequencyPeak {
    pub fft_pass_number: u32,
    pub peak_magnitude: u16,
    pub corrected_bin: u16,
}

#[derive(Clone, Debug)]
pub struct ShazamMatch {
    pub title: String,
    pub artist: String,
    pub offset_sec: f64,
    pub cover_bytes: Option<Vec<u8>>,
}

/// Standard IEEE 802.3 CRC-32 (reflected polynomial 0xEDB88320).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn build_hanning_2048() -> [f64; 2048] {
    let mut w = [0.0f64; 2048];
    for (k, slot) in w.iter_mut().enumerate() {
        // Equivalent to numpy.hanning(2050)[1:-1]
        *slot = 0.5 * (1.0 - (2.0 * PI * (k + 1) as f64 / 2049.0).cos());
    }
    w
}

/// Iterative in-place radix-2 Cooley-Tukey 2048-point real FFT returning scaled power bins `0..1025`.
fn fft_2048_power(windowed: &[f64; 2048], re: &mut [f64; 2048], im: &mut [f64; 2048]) -> [f64; 1025] {
    const N: usize = 2048;
    // Bit-reversal copy (log2(2048) = 11)
    for i in 0..N {
        let j = (i as u32).reverse_bits() >> (32 - 11);
        re[j as usize] = windowed[i];
        im[j as usize] = 0.0;
    }

    let mut len = 2usize;
    while len <= N {
        let half = len >> 1;
        let angle = -2.0 * PI / len as f64;
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut i = 0usize;
        while i < N {
            let mut wr = 1.0f64;
            let mut wi = 0.0f64;
            for j in 0..half {
                let u_idx = i + j;
                let v_idx = u_idx + half;
                let ur = re[u_idx];
                let ui = im[u_idx];
                let vr = re[v_idx] * wr - im[v_idx] * wi;
                let vi = re[v_idx] * wi + im[v_idx] * wr;
                re[u_idx] = ur + vr;
                im[u_idx] = ui + vi;
                re[v_idx] = ur - vr;
                im[v_idx] = ui - vi;
                let next_wr = wr * wlen_re - wi * wlen_im;
                wi = wr * wlen_im + wi * wlen_re;
                wr = next_wr;
            }
            i += len;
        }
        len <<= 1;
    }

    let mut out = [0.0f64; 1025];
    for (k, slot) in out.iter_mut().enumerate() {
        let p = (re[k] * re[k] + im[k] * im[k]) / 131_072.0; // (1 << 17)
        *slot = p.max(1e-10);
    }
    out
}

pub struct SignatureGenerator {
    hanning: [f64; 2048],
    ring_samples: [i16; 2048],
    ring_pos: usize,
    fft_outputs: Vec<[f64; 1025]>,
    fft_pos: usize,
    fft_written: usize,
    spread_ffts: Vec<[f64; 1025]>,
    spread_pos: usize,
    spread_written: usize,
    scratch_re: Box<[f64; 2048]>,
    scratch_im: Box<[f64; 2048]>,
    pub number_samples: u32,
    pub bands: [Vec<FrequencyPeak>; 4],
}

impl Default for SignatureGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl SignatureGenerator {
    pub fn new() -> Self {
        Self {
            hanning: build_hanning_2048(),
            ring_samples: [0i16; 2048],
            ring_pos: 0,
            fft_outputs: vec![[0.0f64; 1025]; 256],
            fft_pos: 0,
            fft_written: 0,
            spread_ffts: vec![[0.0f64; 1025]; 256],
            spread_pos: 0,
            spread_written: 0,
            scratch_re: Box::new([0.0f64; 2048]),
            scratch_im: Box::new([0.0f64; 2048]),
            number_samples: 0,
            bands: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        }
    }

    pub fn total_peaks(&self) -> usize {
        self.bands.iter().map(Vec::len).sum()
    }

    pub fn process_samples(&mut self, samples: &[i16]) {
        let chunks = samples.chunks_exact(128);
        for chunk in chunks {
            self.number_samples = self.number_samples.saturating_add(128);
            self.do_fft(chunk);
            self.do_peak_spreading();
            if self.spread_written >= 46 {
                self.do_peak_recognition();
            }
        }
    }

    fn do_fft(&mut self, batch: &[i16]) {
        for &s in batch {
            self.ring_samples[self.ring_pos] = s;
            self.ring_pos = (self.ring_pos + 1) & 2047;
        }
        let mut windowed = [0.0f64; 2048];
        for i in 0..2048 {
            let idx = (self.ring_pos + i) & 2047;
            windowed[i] = self.hanning[i] * (self.ring_samples[idx] as f64);
        }
        let power = fft_2048_power(&windowed, &mut self.scratch_re, &mut self.scratch_im);
        self.fft_outputs[self.fft_pos] = power;
        self.fft_pos = (self.fft_pos + 1) & 255;
        self.fft_written += 1;
    }

    fn do_peak_spreading(&mut self) {
        let last_idx = (self.fft_pos + 255) & 255;
        let mut spread = self.fft_outputs[last_idx];
        for pos in 0..1025 {
            if pos < 1023 {
                spread[pos] = spread[pos].max(spread[pos + 1]).max(spread[pos + 2]);
            }
            let mut max_val = spread[pos];
            for offset in [-1isize, -3, -6] {
                let row = ((self.spread_pos as isize + offset) & 255) as usize;
                let prev = self.spread_ffts[row][pos];
                max_val = max_val.max(prev);
                self.spread_ffts[row][pos] = max_val;
            }
        }
        self.spread_ffts[self.spread_pos] = spread;
        self.spread_pos = (self.spread_pos + 1) & 255;
        self.spread_written += 1;
    }

    fn do_peak_recognition(&mut self) {
        let fft_m46 = &self.fft_outputs[(self.fft_pos + 256 - 46) & 255];
        let fft_m49 = &self.spread_ffts[(self.spread_pos + 256 - 49) & 255];
        let fft_pass = (self.spread_written - 46) as u32;

        const NB_OFFSETS: [isize; 8] = [-10, -7, -4, -3, 1, 2, 5, 8];
        const TIME_OFFSETS: [isize; 14] = [
            -53, -45, 165, 172, 179, 186, 193, 200, 214, 221, 228, 235, 242, 249,
        ];

        for bin in 10..1015usize {
            let val = fft_m46[bin];
            if val < (1.0 / 64.0) || val < fft_m49[bin - 1] {
                continue;
            }

            let mut max_nb = 0.0f64;
            for &off in &NB_OFFSETS {
                let nb_idx = (bin as isize + off) as usize;
                if fft_m49[nb_idx] > max_nb {
                    max_nb = fft_m49[nb_idx];
                }
            }
            if val <= max_nb {
                continue;
            }

            let mut max_other = max_nb;
            for &toff in &TIME_OFFSETS {
                let row = ((self.spread_pos as isize + toff) & 255) as usize;
                let v = self.spread_ffts[row][bin - 1];
                if v > max_other {
                    max_other = v;
                }
            }
            if val <= max_other {
                continue;
            }

            let peak_mag = val.max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
            let mag_before = fft_m46[bin - 1].max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
            let mag_after = fft_m46[bin + 1].max(1.0 / 64.0).ln() * 1477.3 + 6144.0;

            let var1 = 2.0 * peak_mag - mag_before - mag_after;
            if var1 <= 0.0 {
                continue;
            }
            let var2 = (mag_after - mag_before) * 32.0 / var1;
            let corr_bin = (bin as f64) * 64.0 + var2;
            if !corr_bin.is_finite() || corr_bin < 0.0 {
                continue;
            }

            let freq_hz = corr_bin * (16_000.0 / 2.0 / 1024.0 / 64.0);
            let band_idx = if freq_hz < 250.0 {
                continue;
            } else if freq_hz < 520.0 {
                0
            } else if freq_hz < 1450.0 {
                1
            } else if freq_hz < 3500.0 {
                2
            } else if freq_hz <= 5500.0 {
                3
            } else {
                continue;
            };

            self.bands[band_idx].push(FrequencyPeak {
                fft_pass_number: fft_pass,
                peak_magnitude: peak_mag.clamp(0.0, 65_535.0) as u16,
                corrected_bin: corr_bin.clamp(0.0, 65_535.0) as u16,
            });
        }
    }

    #[cfg(test)]
    pub fn encode_binary(&self) -> Vec<u8> {
        encode_signature_binary(self.number_samples, &self.bands)
    }

    pub fn encode_uri(&self) -> String {
        encode_signature_uri(self.number_samples, &self.bands)
    }
}

pub fn encode_signature_binary(num_samples: u32, bands: &[Vec<FrequencyPeak>; 4]) -> Vec<u8> {
    let mut contents = Vec::with_capacity(1024);

    for (band_idx, peaks) in bands.iter().enumerate() {
        if peaks.is_empty() {
            continue;
        }
        let mut peaks_buf = Vec::with_capacity(peaks.len() * 6);
        let mut prev_pass = 0u32;
        for p in peaks {
            if p.fft_pass_number < prev_pass {
                continue;
            }
            if p.fft_pass_number - prev_pass >= 255 {
                peaks_buf.push(0xFF);
                peaks_buf.extend_from_slice(&p.fft_pass_number.to_le_bytes());
                prev_pass = p.fft_pass_number;
            }
            peaks_buf.push((p.fft_pass_number - prev_pass) as u8);
            peaks_buf.extend_from_slice(&p.peak_magnitude.to_le_bytes());
            peaks_buf.extend_from_slice(&p.corrected_bin.to_le_bytes());
            prev_pass = p.fft_pass_number;
        }

        let chunk_id = 0x6003_0040u32 + band_idx as u32;
        contents.extend_from_slice(&chunk_id.to_le_bytes());
        contents.extend_from_slice(&(peaks_buf.len() as u32).to_le_bytes());
        contents.extend_from_slice(&peaks_buf);
        let pad = (4 - (peaks_buf.len() % 4)) % 4;
        contents.extend(std::iter::repeat_n(0u8, pad));
    }

    let size_minus_header = (contents.len() + 8) as u32;
    let mut buf = Vec::with_capacity(HEADER_SIZE + 8 + contents.len());

    // Exact 48-byte RawSignatureHeader (little-endian)
    buf.extend_from_slice(&HEADER_MAGIC1.to_le_bytes()); // [0..4]
    buf.extend_from_slice(&0u32.to_le_bytes()); // [4..8] CRC-32 placeholder
    buf.extend_from_slice(&size_minus_header.to_le_bytes()); // [8..12]
    buf.extend_from_slice(&HEADER_MAGIC2.to_le_bytes()); // [12..16]
    buf.extend_from_slice(&0u32.to_le_bytes()); // void1[0]
    buf.extend_from_slice(&0u32.to_le_bytes()); // void1[1]
    buf.extend_from_slice(&0u32.to_le_bytes()); // void1[2]
    buf.extend_from_slice(&SHIFTED_SR_16K.to_le_bytes()); // [28..32]
    buf.extend_from_slice(&0u32.to_le_bytes()); // void2[0]
    buf.extend_from_slice(&0u32.to_le_bytes()); // void2[1]
    let samples_field = (num_samples as f64 + SAMPLE_RATE_HZ as f64 * 0.24) as u32;
    buf.extend_from_slice(&samples_field.to_le_bytes()); // [40..44]
    buf.extend_from_slice(&HEADER_MAGIC3.to_le_bytes()); // [44..48]

    // First TLV chunk repeats payload size
    buf.extend_from_slice(&0x4000_0000u32.to_le_bytes());
    buf.extend_from_slice(&size_minus_header.to_le_bytes());
    buf.extend_from_slice(&contents);

    let crc = crc32_ieee(&buf[8..]);
    buf[4..8].copy_from_slice(&crc.to_le_bytes());
    buf
}

pub fn encode_signature_uri(num_samples: u32, bands: &[Vec<FrequencyPeak>; 4]) -> String {
    let raw = encode_signature_binary(num_samples, bands);
    let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
    format!("{DATA_URI_PREFIX}{b64}")
}

/// Recognize a 16 kHz mono signed 16-bit PCM snippet via Shazam's discovery v5 endpoint.
pub async fn recognize_pcm_16k_mono(samples: &[i16]) -> Result<Option<ShazamMatch>, String> {
    if samples.len() < SAMPLE_RATE_HZ as usize {
        return Ok(None);
    }
    let mut gen = SignatureGenerator::new();
    gen.process_samples(samples);
    if gen.total_peaks() < 8 {
        return Ok(None);
    }

    let uri = gen.encode_uri();
    let sample_ms = ((gen.number_samples as f64 / SAMPLE_RATE_HZ as f64) * 1000.0).round() as u64;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let uuid_a = Uuid::new_v4().to_string().to_ascii_uppercase();
    let uuid_b = Uuid::new_v4().to_string().to_ascii_uppercase();
    let url = format!(
        "https://amp.shazam.com/discovery/v5/en/US/iphone/-/tag/{uuid_a}/{uuid_b}"
    );

    let client = crate::ai_tokens::shared_http_client()?;

    let payload = json!({
        "timezone": "Asia/Jakarta",
        "signature": {
            "uri": uri,
            "samplems": sample_ms,
        },
        "timestamp": now_ms,
        "context": {},
        "geolocation": {},
    });

    let resp = client
        .post(&url)
        .query(&[
            ("sync", "true"),
            ("webv3", "true"),
            ("sampling", "true"),
            ("connected", ""),
            ("shazamapiversion", "v3"),
            ("sharehub", "true"),
            ("hubv5minorversion", "v5.1"),
            ("hidelb", "true"),
            ("video", "v3"),
        ])
        .header("X-Shazam-Platform", "IPHONE")
        .header("X-Shazam-AppVersion", "14.1.0")
        .header("Accept", "*/*")
        .header("Accept-Language", "en")
        .header("User-Agent", "Shazam/3685 CFNetwork/1197 Darwin/20.0.0")
        .json(&payload)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("Shazam request error: {}", crate::ai_tokens::sanitize_reqwest_err(e)))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Shazam HTTP {status}"));
    }

    let val: serde_json::Value = crate::ai_tokens::read_json_capped(resp)
        .await
        .map_err(|e| format!("Shazam JSON error: {e}"))?;

    let Some(track) = val.get("track") else {
        return Ok(None);
    };
    let matches_arr = val.get("matches").and_then(|m| m.as_array());
    if matches_arr.is_some_and(Vec::is_empty) {
        return Ok(None);
    }
    let title = track
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if title.is_empty() {
        return Ok(None);
    }
    let artist = track
        .get("subtitle")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let offset_sec = matches_arr
        .and_then(|a| a.first())
        .and_then(|m| m.get("offset"))
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);
    let cover_url = track
        .get("images")
        .and_then(|i| i.get("coverart").or_else(|| i.get("coverarthq")))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| crate::ai_tokens::is_https_url(s))
        .map(str::to_string);

    let mut cover_bytes = None;
    if let Some(ref curl) = cover_url {
        if let Ok(c_resp) = client
            .get(curl)
            .timeout(Duration::from_secs(4))
            .send()
            .await
        {
            if c_resp.status().is_success() {
                if let Ok(bytes) =
                    crate::ai_tokens::read_response_capped(c_resp, crate::ai_tokens::MAX_IMAGE_BYTES)
                        .await
                {
                    if !bytes.is_empty() {
                        cover_bytes = Some(bytes);
                    }
                }
            }
        }
    }

    Ok(Some(ShazamMatch {
        title,
        artist,
        offset_sec,
        cover_bytes,
    }))
}
