//! SCAN-007 analysis: EBU R128 integrated loudness, true peak and a Chromaprint
//! fingerprint (secondary identity key, ID-002; AcoustID lookups in M2).
//!
//! Audio is decoded in a stream (never fully in memory) with symphonia. Formats it
//! cannot decode (Opus, DSD, WavPack, APE, Musepack) are decoded by ffmpeg to
//! 48 kHz stereo float; when ffmpeg is missing those files are marked with an error.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ebur128::{EbuR128, Mode};
use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Seconds of audio fingerprinted, as fpcalc does.
const FINGERPRINT_SECONDS: u64 = 120;

#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub lufs: Option<f64>,
    pub true_peak_db: Option<f64>,
    pub chromaprint: Option<String>,
}

struct Accumulator {
    meter: Option<EbuR128>,
    fp: Option<Fingerprinter>,
    config: Configuration,
    rate: u32,
    channels: usize,
    fp_frames_left: u64,
    i16_buf: Vec<i16>,
}

impl Accumulator {
    fn new() -> Self {
        Accumulator {
            meter: None,
            fp: None,
            config: Configuration::preset_test2(),
            rate: 0,
            channels: 0,
            fp_frames_left: 0,
            i16_buf: Vec::new(),
        }
    }

    fn start(&mut self, rate: u32, channels: usize) -> Result<(), String> {
        self.rate = rate;
        self.channels = channels.max(1);
        self.meter = Some(
            EbuR128::new(self.channels as u32, rate, Mode::I | Mode::TRUE_PEAK)
                .map_err(|e| format!("loudness: {e:?}"))?,
        );
        let mut fp = Fingerprinter::new(&self.config);
        fp.start(rate, self.channels as u32).map_err(|e| format!("chromaprint: {e}"))?;
        self.fp = Some(fp);
        self.fp_frames_left = u64::from(rate) * FINGERPRINT_SECONDS;
        Ok(())
    }

    fn push(&mut self, interleaved: &[f32]) -> Result<(), String> {
        if let Some(m) = self.meter.as_mut() {
            m.add_frames_f32(interleaved).map_err(|e| format!("loudness: {e:?}"))?;
        }
        if self.fp_frames_left > 0
            && let Some(fp) = self.fp.as_mut()
        {
            let frames = (interleaved.len() / self.channels) as u64;
            let take = frames.min(self.fp_frames_left) as usize * self.channels;
            self.i16_buf.clear();
            self.i16_buf.extend(interleaved[..take].iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
            fp.consume(&self.i16_buf);
            self.fp_frames_left -= (take / self.channels) as u64;
        }
        Ok(())
    }

    fn finish(mut self) -> Analysis {
        let mut out = Analysis::default();
        if let Some(m) = self.meter.take() {
            out.lufs = m.loudness_global().ok().filter(|l| l.is_finite());
            let peak = (0..self.channels as u32).filter_map(|c| m.true_peak(c).ok()).fold(0.0f64, f64::max);
            out.true_peak_db = (peak > 0.0).then(|| 20.0 * peak.log10());
        }
        if let Some(mut fp) = self.fp.take() {
            fp.finish();
            if !fp.fingerprint().is_empty() {
                let compressed = FingerprintCompressor::from(&self.config).compress(fp.fingerprint());
                out.chromaprint = Some(URL_SAFE_NO_PAD.encode(compressed));
            }
        }
        out
    }
}

/// Analyses one file. `ffmpeg` is the configured ffmpeg binary.
pub fn analyze(path: &Path, ffmpeg: &str) -> Result<Analysis, String> {
    match analyze_symphonia(path) {
        Ok(a) => Ok(a),
        Err(SymphoniaFailure::Unsupported(why)) => {
            analyze_ffmpeg(path, ffmpeg).map_err(|e| format!("{why}; ffmpeg fallback failed: {e}"))
        }
        Err(SymphoniaFailure::Other(e)) => Err(e),
    }
}

enum SymphoniaFailure {
    Unsupported(String),
    Other(String),
}

fn analyze_symphonia(path: &Path) -> Result<Analysis, SymphoniaFailure> {
    let file = std::fs::File::open(path).map_err(|e| SymphoniaFailure::Other(e.to_string()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| SymphoniaFailure::Unsupported(format!("probe: {e}")))?;
    let track =
        format.default_track(TrackType::Audio).ok_or_else(|| SymphoniaFailure::Unsupported("no audio track".into()))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| SymphoniaFailure::Unsupported("no audio parameters".into()))?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| SymphoniaFailure::Unsupported(format!("decoder: {e}")))?;

    let mut acc = Accumulator::new();
    let mut started = false;
    let mut buf: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) | Err(SymError::ResetRequired) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(SymphoniaFailure::Other(format!("read: {e}"))),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(audio) => {
                if !started {
                    acc.start(audio.spec().rate(), audio.spec().channels().count()).map_err(SymphoniaFailure::Other)?;
                    started = true;
                }
                audio.copy_to_vec_interleaved(&mut buf);
                acc.push(&buf).map_err(SymphoniaFailure::Other)?;
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(SymphoniaFailure::Other(format!("decode: {e}"))),
        }
    }
    if !started {
        return Err(SymphoniaFailure::Other("no audio decoded".into()));
    }
    Ok(acc.finish())
}

fn analyze_ffmpeg(path: &Path, ffmpeg: &str) -> Result<Analysis, String> {
    const RATE: u32 = 48_000;
    const CHANNELS: usize = 2;
    let mut child = Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-f", "f32le", "-acodec", "pcm_f32le", "-ac", "2", "-ar", "48000", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run {ffmpeg}: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("no ffmpeg stdout")?;
    let mut acc = Accumulator::new();
    acc.start(RATE, CHANNELS)?;
    let mut bytes = vec![0u8; 64 * 1024];
    let mut carry: Vec<u8> = Vec::new();
    let mut samples: Vec<f32> = Vec::new();
    let mut total = 0usize;
    loop {
        let n = stdout.read(&mut bytes).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        carry.extend_from_slice(&bytes[..n]);
        let whole = carry.len() / (4 * CHANNELS) * (4 * CHANNELS);
        samples.clear();
        samples.extend(carry[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
        carry.drain(..whole);
        total += samples.len();
        acc.push(&samples)?;
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() || total == 0 {
        return Err(format!("ffmpeg exited with {status}"));
    }
    Ok(acc.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, seconds: u32, amplitude: f32) {
        let rate = 44_100u32;
        let frames = rate * seconds;
        let mut data = Vec::with_capacity(frames as usize * 4);
        for i in 0..frames {
            let s = (amplitude * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate as f32).sin() * 32767.0) as i16;
            data.extend_from_slice(&s.to_le_bytes());
            data.extend_from_slice(&s.to_le_bytes());
        }
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * 4).to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(&data);
        std::fs::write(path, v).unwrap();
    }

    #[test]
    fn measures_loudness_and_fingerprints() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("tone.wav");
        write_wav(&p, 5, 0.5);
        let a = analyze(&p, "ffmpeg").unwrap();
        let lufs = a.lufs.unwrap();
        // A full-scale stereo 1 kHz sine is about -0.7 LUFS per channel sum; at -6 dB about -6.7.
        assert!((-8.0..-5.0).contains(&lufs), "lufs {lufs}");
        let tp = a.true_peak_db.unwrap();
        assert!((-6.5..-5.5).contains(&tp), "true peak {tp}");
        assert!(a.chromaprint.as_deref().is_some_and(|c| c.len() > 10));
    }
}
