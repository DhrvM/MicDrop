//! Incremental dictation for offline Parakeet. Only the STT worker decodes.
//! A new stream is allocated for each VAD utterance. Never finalize a splice.
use crate::{Transcript, SAMPLE_RATE};
use anyhow::Result;
use std::sync::{Arc, Mutex};

const WINDOW: usize = SAMPLE_RATE as usize * 4;

/// The producer owns the send cursor. At most one preview can be outstanding.
#[derive(Default)]
pub struct LiveStream {
    sent: usize,
    state: StreamState,
}

#[derive(Default, Clone)]
pub struct StreamState(Arc<Mutex<Decoder>>);

#[derive(Default)]
struct Decoder {
    audio: Vec<f32>,
    draft: String,
    exact: Option<Transcript>,
}

impl LiveStream {
    pub fn due(&self, elapsed: std::time::Duration, pause: bool) -> bool {
        let ms = if self.sent == 0 {
            700
        } else if pause {
            0
        } else {
            250
        };
        elapsed >= std::time::Duration::from_millis(ms)
    }

    /// Send new frames only. Silence that would be trimmed by the VAD does
    /// not trigger repeated decodes. Commit the cursor only after enqueue.
    pub fn enqueue(
        &mut self,
        samples: &[f32],
        send: impl FnOnce(StreamState, Vec<f32>) -> bool,
    ) -> bool {
        if samples.len() <= self.sent {
            return false;
        }
        if send(self.state.clone(), samples[self.sent..].to_vec()) {
            self.sent = samples.len();
            return true;
        }
        false
    }

    pub fn finish(self) -> StreamState {
        self.state
    }
}

impl StreamState {
    pub fn preview(
        &self,
        delta: &[f32],
        pause: bool,
        mut decode: impl FnMut(&[f32]) -> Result<Transcript>,
    ) -> Result<Transcript> {
        let mut state = self.0.lock().expect("single STT worker");
        state.audio.extend_from_slice(delta);
        state.exact = None;
        // At a natural pause, prepare a complete decode before key-up.
        // Otherwise align a rolling window against the previous draft.
        if !pause && state.audio.len() > WINDOW && !state.draft.is_empty() {
            let start = state.audio.len() - WINDOW;
            let mut tail = decode(&state.audio[start..])?;
            if let Some(joined) = splice(&state.draft, &tail.text) {
                state.draft.clone_from(&joined);
                tail.text = joined;
                tail.tokens.clear();
                tail.timestamps.clear();
                return Ok(tail);
            }
        }
        let result = decode(&state.audio)?;
        state.draft.clone_from(&result.text);
        state.exact = Some(result.clone());
        Ok(result)
    }

    pub fn finalize(
        &self,
        samples: &[f32],
        decode: impl FnOnce(&[f32]) -> Result<Transcript>,
    ) -> Result<Transcript> {
        let state = std::mem::take(&mut *self.0.lock().expect("single STT worker"));
        if samples == state.audio {
            if let Some(result) = state.exact {
                return Ok(result);
            }
        }
        decode(samples)
    }
}

// Only join at a unique three-word anchor. Allow the last two words to
// change as more speech arrives. Ambiguous or unsegmented text is redecoded.
fn splice(previous: &str, tail: &str) -> Option<String> {
    let a: Vec<_> = previous.split_whitespace().collect();
    let b: Vec<_> = tail.split_whitespace().collect();
    let anchor = a.get(a.len().checked_sub(5)?..a.len() - 2)?;
    let mut matches = b.windows(3).enumerate().filter(|(_, w)| *w == anchor);
    let (at, _) = matches.next()?;
    if matches.next().is_some()
        || a.windows(3).filter(|w| *w == anchor).count() != 1
        || b.len() < at + 5
    {
        return None;
    }
    Some(
        a[..a.len() - 2]
            .iter()
            .chain(&b[at + 3..])
            .copied()
            .collect::<Vec<_>>()
            .join(" "),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn text(value: &str) -> Result<Transcript> {
        Ok(Transcript {
            text: value.into(),
            tokens: vec![],
            timestamps: vec![],
            inference_ms: 1,
            audio_seconds: 1.,
            language: None,
        })
    }

    #[test]
    fn only_accepted_deltas_advance_cursor() {
        let mut stream = LiveStream::default();
        assert!(!stream.due(Duration::from_millis(400), false));
        assert!(!stream.enqueue(&[1.], |_, _| false));
        assert!(stream.enqueue(&[1., 2.], |_, d| d == [1., 2.]));
        assert!(stream.due(Duration::from_millis(250), false));
        assert!(stream.due(Duration::ZERO, true));
        assert!(!stream.enqueue(&[1., 2.], |_, _| panic!()));
        assert!(stream.enqueue(&[1., 2., 3.], |_, d| d == [3.]));
    }

    #[test]
    fn reuse_requires_exact_audio_and_an_unspliced_result() -> Result<()> {
        let s = StreamState::default();
        s.preview(&[1., 2.], true, |_| text("first"))?;
        assert_eq!(s.finalize(&[1., 2.], |_| panic!())?.text, "first");
        for pcm in [vec![1., 3.], vec![1., 2., 3.], vec![1.]] {
            s.preview(&[1., 2.], true, |_| text("first"))?;
            assert_eq!(s.finalize(&pcm, |_| text("fresh"))?.text, "fresh");
        }
        let all = vec![0.5; WINDOW + 1];
        s.preview(&all[..WINDOW], false, |_| {
            text("one two three four five six")
        })?;
        let draft = s.preview(&all[WINDOW..], false, |p| {
            assert_eq!(p.len(), WINDOW);
            text("two three four five six seven")
        })?;
        assert_eq!(draft.text, "one two three four five six seven");
        assert_eq!(s.finalize(&all, |_| text("fresh"))?.text, "fresh");
        Ok(())
    }

    #[test]
    fn failed_preview_cannot_poison_final() -> Result<()> {
        let stream = StreamState::default();
        stream.preview(&[0.], false, |_| text("prior"))?;
        assert!(stream
            .preview(&[1.], false, |_| anyhow::bail!("test"))
            .is_err());
        assert_eq!(stream.finalize(&[0., 1.], |_| text("final"))?.text, "final");
        Ok(())
    }

    #[test]
    fn ambiguous_alignment_requires_full_decode() {
        assert!(splice("go to the go to the bank now", "go to the bank now").is_none());
        assert!(splice("one two three four five", "one two three one two three").is_none());
        assert!(splice("hello", "hello world").is_none());
        assert!(splice("one two three four five", "entirely different").is_none());
    }
}
