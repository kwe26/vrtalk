//! Tells when someone has finished a sentence, for live voice.

#[derive(PartialEq, Debug)]
pub enum Utterance {
    /// Nobody has spoken.
    Silence,
    Speaking,
    /// Speech followed by a pause.
    Finished,
}

/// Speech is what stands well above the quietest tenth of the recording.
pub fn utterance(samples: &[f32], rate: u32) -> Utterance {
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
}
