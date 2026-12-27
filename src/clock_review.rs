use micdrop_audio::Transcript;
use std::time::Instant;

const SAMPLE_RATE: usize = micdrop_audio::SAMPLE_RATE as usize;
const PREFIX_SAMPLES: usize = SAMPLE_RATE * 40 / 1_000;
const MAX_AUDIO_SECONDS: f32 = 8.0;

pub(crate) fn enabled(
    backend: &str,
    cleanup: &str,
    context: &micdrop_text::AppContext,
    cleaned: bool,
) -> bool {
    cleaned && backend == "parakeet" && cleanup == "high" && !context.preserves_whitespace()
}

/// Retry eligible short Parakeet results with a small leading-silence prefix.
/// Failed or unconfirmed alternatives keep the original transcript; completed
/// retries still count toward the total inference time.
pub(crate) fn review<F, E>(
    original: Transcript,
    samples: &[f32],
    enabled: bool,
    mut transcribe: F,
) -> Transcript
where
    F: FnMut(&[f32]) -> Result<Transcript, E>,
{
    if !enabled
        || original.audio_seconds > MAX_AUDIO_SECONDS
        || samples.len() > SAMPLE_RATE * MAX_AUDIO_SECONDS as usize
        || !micdrop_text::needs_clock_review(&original.text)
    {
        return original;
    }

    let mut prefixed = Vec::with_capacity(samples.len() + PREFIX_SAMPLES);
    prefixed.resize(PREFIX_SAMPLES, 0.0);
    prefixed.extend_from_slice(samples);
    let started = Instant::now();
    let alternative = match transcribe(&prefixed) {
        Ok(alternative) => alternative,
        Err(_) => {
            return Transcript {
                inference_ms: original
                    .inference_ms
                    .saturating_add(started.elapsed().as_millis() as u64),
                ..original
            };
        }
    };

    let inference_ms = original
        .inference_ms
        .saturating_add(alternative.inference_ms);
    if !micdrop_text::confirms_clock_review(&original.text, &alternative.text) {
        return Transcript {
            inference_ms,
            ..original
        };
    }

    let mut accepted = alternative;
    accepted.inference_ms = inference_ms;
    accepted.audio_seconds = original.audio_seconds;
    for timestamp in &mut accepted.timestamps {
        *timestamp = (*timestamp - PREFIX_SAMPLES as f32 / SAMPLE_RATE as f32)
            .clamp(0.0, original.audio_seconds);
    }
    accepted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcript(text: &str, inference_ms: u64, audio_seconds: f32) -> Transcript {
        Transcript {
            text: text.into(),
            tokens: vec![text.into()],
            timestamps: vec![0.02, 0.1, 0.5],
            inference_ms,
            audio_seconds,
            language: None,
        }
    }

    #[test]
    fn accepted_alternative_uses_prepadded_audio_and_corrected_timing() {
        let original = transcript("Book it for 620 a.m. Actu 745 p.m.", 10, 2.5);
        let samples = vec![0.25; 32];
        let result = review(original, &samples, true, |padded| {
            assert_eq!(padded.len(), samples.len() + PREFIX_SAMPLES);
            assert!(padded[..PREFIX_SAMPLES].iter().all(|sample| *sample == 0.0));
            assert_eq!(&padded[PREFIX_SAMPLES..], samples.as_slice());
            Ok::<_, ()>(transcript(
                "Book it for 620 a.m. actually 745 p.m.",
                20,
                2.54,
            ))
        });

        assert_eq!(result.text, "Book it for 620 a.m. actually 745 p.m.");
        assert_eq!(result.inference_ms, 30);
        assert_eq!(result.audio_seconds, 2.5);
        for (actual, expected) in result.timestamps.iter().zip([0.0, 0.06, 0.46]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
    }

    #[test]
    fn unconfirmed_alternative_keeps_original_and_counts_inference() {
        let original = transcript("Book it for 620 a.m. Actu 745 p.m.", 10, 2.5);
        let result = review(original, &[0.0; 32], true, |_| {
            Ok::<_, ()>(transcript(
                "Book it for 620 a.m. actually 815 p.m.",
                20,
                2.54,
            ))
        });

        assert_eq!(result.text, "Book it for 620 a.m. Actu 745 p.m.");
        assert_eq!(result.inference_ms, 30);
        assert_eq!(result.timestamps, vec![0.02, 0.1, 0.5]);
        assert_eq!(result.audio_seconds, 2.5);
    }

    #[test]
    fn error_and_ineligible_inputs_do_not_retry() {
        let original = transcript("Book it for 620 a.m. Actu 745 p.m.", 10, 2.5);
        let mut called = false;
        let result = review(original.clone(), &[0.0; 32], true, |_| {
            called = true;
            Err::<Transcript, _>(())
        });
        assert!(called);
        assert_eq!(result.text, original.text);
        assert!(result.inference_ms >= original.inference_ms);

        let long = transcript("Book it for 620 a.m. Actu 745 p.m.", 10, 8.01);
        let result = review(
            long.clone(),
            &[0.0; 32],
            true,
            |_| -> Result<Transcript, ()> { panic!("long audio must not trigger a second pass") },
        );
        assert_eq!(result.text, long.text);

        let disabled = transcript("Book it for 620 a.m. Actu 745 p.m.", 10, 2.5);
        let result = review(
            disabled.clone(),
            &[0.0; 32],
            false,
            |_| -> Result<Transcript, ()> {
                panic!("disabled policy must not trigger a second pass")
            },
        );
        assert_eq!(result.text, disabled.text);
    }

    #[test]
    fn policy_requires_cleaned_high_parakeet_and_non_code_context() {
        let plain = micdrop_text::AppContext::default();
        let code = micdrop_text::AppContext {
            bundle_id: "com.microsoft.VSCode".into(),
            window_title: String::new(),
        };
        assert!(enabled("parakeet", "high", &plain, true));
        assert!(!enabled("parakeet", "high", &plain, false));
        assert!(!enabled("parakeet", "medium", &plain, true));
        assert!(!enabled("whisper", "high", &plain, true));
        assert!(!enabled("parakeet", "high", &code, true));
    }
}
