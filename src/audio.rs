//! Microphone recording and speech playback.

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The speech-to-text endpoint accepts at most 30 seconds.
pub const MAX_RECORD_SECONDS: f32 = 29.0;
const STT_RATE: u32 = 16_000;

fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == to {
        return input.to_vec();
    }
    let step = from as f64 / to as f64;
    let len = (input.len() as f64 / step) as usize;
    (0..len)
        .map(|i| {
            // Averaging over the step is a cheap low-pass when downsampling.
            let start = (i as f64 * step) as usize;
            let end = (((i + 1) as f64 * step) as usize).clamp(start + 1, input.len());
            if step > 1.0 {
                input[start..end].iter().sum::<f32>() / (end - start) as f32
            } else {
                let pos = i as f64 * step;
                let a = input[start];
                let b = input[(start + 1).min(input.len() - 1)];
                a + (b - a) * (pos - start as f64) as f32
            }
        })
        .collect()
}

pub struct Recorder {
    _stream: Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    pub started: Instant,
}

fn input_stream<T>(device: &cpal::Device, config: StreamConfig, out: Arc<Mutex<Vec<f32>>>) -> Result<Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let limit = config.sample_rate as usize * 30;
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mut out = out.lock().unwrap();
            for frame in data.chunks(channels) {
                if out.len() >= limit {
                    break;
                }
                let sum: f32 = frame.iter().map(|&s| <f32 as FromSample<T>>::from_sample_(s)).sum();
                out.push(sum / frame.len() as f32);
            }
        },
        |e| eprintln!("microphone: {e}"),
        None,
    )?)
}

impl Recorder {
    pub fn start() -> Result<Self> {
        let device = cpal::default_host().default_input_device().context("no microphone found")?;
        let supported = device.default_input_config().context("microphone is not available")?;
        let config = supported.config();
        let rate = config.sample_rate;
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => input_stream::<f32>(&device, config, samples.clone())?,
            SampleFormat::I16 => input_stream::<i16>(&device, config, samples.clone())?,
            SampleFormat::U16 => input_stream::<u16>(&device, config, samples.clone())?,
            SampleFormat::I32 => input_stream::<i32>(&device, config, samples.clone())?,
            other => bail!("unsupported microphone format {other}"),
        };
        stream.play()?;
        Ok(Recorder { _stream: stream, samples, rate, started: Instant::now() })
    }

    /// How a hands-free recording is going.
    pub fn utterance(&self) -> Utterance {
        utterance(&self.samples.lock().unwrap(), self.rate)
    }

    /// Stops and returns a 16 kHz mono WAV.
    pub fn finish(self) -> Result<Vec<u8>> {
        let samples = self.samples.lock().unwrap().clone();
        if samples.len() < self.rate as usize / 3 {
            bail!("that recording was too short");
        }
        let mut samples = resample(&samples, self.rate, STT_RATE);
        normalise(&mut samples)?;
        encode_wav(&samples, STT_RATE)
    }
}

#[derive(PartialEq, Debug)]
pub enum Utterance {
    /// Nobody has spoken.
    Silence,
    Speaking,
    /// Speech followed by a pause.
    Finished,
}

/// Speech is what stands well above the quietest tenth of the recording.
fn utterance(samples: &[f32], rate: u32) -> Utterance {
    let frame = (rate as usize / 20).max(1);
    let loudness: Vec<f32> = samples
        .chunks_exact(frame)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let mut sorted = loudness.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
    let threshold = (floor * 3.5).clamp(0.008, 0.05);
    let loud: Vec<usize> = (0..loudness.len()).filter(|&i| loudness[i] > threshold).collect();
    match loud.last() {
        // A click or a cough is not speech.
        Some(_) if loud.len() < 5 => Utterance::Silence,
        Some(&last) if loudness.len() - last > 22 => Utterance::Finished,
        Some(_) => Utterance::Speaking,
        None => Utterance::Silence,
    }
}

/// Brings a quiet microphone up to a usable level, and refuses a silent one.
fn normalise(samples: &mut [f32]) -> Result<()> {
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak < 0.004 {
        bail!("only silence was recorded; check which microphone Windows is using and that it is not muted");
    }
    let gain = (0.9 / peak).clamp(1.0, 12.0);
    samples.iter_mut().for_each(|s| *s *= gain);
    Ok(())
}

fn encode_wav(samples: &[f32], rate: u32) -> Result<Vec<u8>> {
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut bytes, spec)?;
    for s in samples {
        writer.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    writer.finalize()?;
    Ok(bytes.into_inner())
}

/// The alarm sound: three soft double beeps, made here so that it works offline.
pub fn chime() -> Result<Vec<u8>> {
    let rate = 24_000u32;
    let samples: Vec<f32> = (0..rate * 3)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let beat = t % 1.0;
            let (start, pitch) = if beat < 0.22 { (0.0, 880.0) } else { (0.22, 1174.7) };
            let fade = (1.0 - (beat - start) / 0.22).max(0.0) * ((beat - start) * 80.0).min(1.0);
            (t * pitch * std::f32::consts::TAU).sin() * 0.35 * fade
        })
        .collect();
    encode_wav(&samples, rate)
}

/// Mono samples and their sample rate.
fn decode_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32)> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes))?;
    let spec = reader.spec();
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|s| s as f32 / scale)).collect::<Result<_, _>>()?
        }
    };
    let mono = interleaved
        .chunks(spec.channels.max(1) as usize)
        .map(|f| f.iter().sum::<f32>() / f.len() as f32)
        .collect();
    Ok((mono, spec.sample_rate))
}

pub struct Playback {
    _stream: Stream,
    samples: Arc<Vec<f32>>,
    position: Arc<AtomicUsize>,
    rate: u32,
}

fn output_stream<T>(device: &cpal::Device, config: StreamConfig, samples: Arc<Vec<f32>>, position: Arc<AtomicUsize>) -> Result<Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels.max(1) as usize;
    Ok(device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            for frame in data.chunks_mut(channels) {
                let at = position.fetch_add(1, Ordering::Relaxed);
                let value = <T as FromSample<f32>>::from_sample_(samples.get(at).copied().unwrap_or(0.0));
                frame.fill(value);
            }
        },
        |e| eprintln!("speaker: {e}"),
        None,
    )?)
}

impl Playback {
    pub fn start(wav: &[u8]) -> Result<Self> {
        Self::start_at(wav, 1.0)
    }

    /// Plays at a share of the full volume.
    pub fn start_at(wav: &[u8], volume: f32) -> Result<Self> {
        let (mut mono, source_rate) = decode_wav(wav)?;
        mono.iter_mut().for_each(|s| *s *= volume);
        let device = cpal::default_host().default_output_device().context("no speaker found")?;
        let supported = device.default_output_config().context("speaker is not available")?;
        let config = supported.config();
        let rate = config.sample_rate;
        let samples = Arc::new(resample(&mono, source_rate, rate));
        let position = Arc::new(AtomicUsize::new(0));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => output_stream::<f32>(&device, config, samples.clone(), position.clone())?,
            SampleFormat::I16 => output_stream::<i16>(&device, config, samples.clone(), position.clone())?,
            SampleFormat::U16 => output_stream::<u16>(&device, config, samples.clone(), position.clone())?,
            SampleFormat::I32 => output_stream::<i32>(&device, config, samples.clone(), position.clone())?,
            other => bail!("unsupported speaker format {other}"),
        };
        stream.play()?;
        Ok(Playback { _stream: stream, samples, position, rate })
    }

    pub fn finished(&self) -> bool {
        // Leave a short tail so the device can drain its buffer.
        self.position.load(Ordering::Relaxed) >= self.samples.len() + self.rate as usize / 5
    }

    /// How far through the sound it is, 0..1.
    pub fn progress(&self) -> f32 {
        (self.position.load(Ordering::Relaxed) as f32 / self.samples.len().max(1) as f32).min(1.0)
    }

    /// Loudness right now, used for lip sync.
    pub fn level(&self) -> f32 {
        let at = self.position.load(Ordering::Relaxed).min(self.samples.len());
        let window = &self.samples[at..(at + self.rate as usize / 40).min(self.samples.len())];
        if window.is_empty() {
            return 0.0;
        }
        (window.iter().map(|s| s * s).sum::<f32>() / window.len() as f32).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_after_speech_ends_it() {
        let rate = 16_000;
        let tone = |seconds: f32, loud: f32| (0..(seconds * rate as f32) as usize).map(move |i| (i as f32 * 0.3).sin() * loud);
        let mut samples: Vec<f32> = tone(1.0, 0.002).collect();
        assert_eq!(utterance(&samples, rate), Utterance::Silence);
        samples.extend(tone(1.0, 0.2));
        assert_eq!(utterance(&samples, rate), Utterance::Speaking);
        samples.extend(tone(0.5, 0.002));
        assert_eq!(utterance(&samples, rate), Utterance::Speaking);
        samples.extend(tone(1.0, 0.002));
        assert_eq!(utterance(&samples, rate), Utterance::Finished);
    }

    #[test]
    fn wav_round_trip_and_resample() {
        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let small = resample(&tone, 48_000, STT_RATE);
        assert_eq!(small.len(), 16_000);
        let (back, rate) = decode_wav(&encode_wav(&small, STT_RATE).unwrap()).unwrap();
        assert_eq!((back.len(), rate), (16_000, STT_RATE));
        assert_eq!(resample(&back, STT_RATE, 48_000).len(), 48_000);
    }
}
