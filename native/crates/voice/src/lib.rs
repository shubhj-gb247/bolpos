//! Speech to text on this machine. After the voice pack is downloaded once, nothing here uses the
//! internet, and recordings stay in memory: they are never written to disk or sent anywhere.
mod mic;
mod pack;

use bolpos_types::Voice;
use sherpa_onnx::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex, MutexGuard,
    },
};

const RATE: usize = 16000;
const NOTHING: &str = "Did not hear anything. Please speak a little louder or closer";

/// The microphone button's engine. All of it can be called from any thread.
pub struct Listener {
    dir: PathBuf,
    now: Mutex<Voice>,
    stop: AtomicBool,
    ear: Mutex<Option<Arc<OfflineRecognizer>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Listener {
    /// `dir` is where the voice pack is kept.
    pub fn new(dir: PathBuf) -> Listener {
        let now = if pack::complete(&dir) { Voice::Ready } else { Voice::Missing };
        Listener { dir, now: Mutex::new(now), stop: AtomicBool::new(false), ear: Mutex::new(None) }
    }

    pub fn now(&self) -> Voice {
        *lock(&self.now)
    }

    /// Moves from `from` to `to`, unless something else is already going on.
    fn begin(&self, from: Voice, to: Voice) -> Result<(), String> {
        let mut now = lock(&self.now);
        if *now != from {
            return Err(if *now == Voice::Missing { "Download the voice pack first" } else { "Voice is busy" }.into());
        }
        *now = to;
        Ok(())
    }

    /// Fetches the voice pack. An interrupted download carries on where it stopped.
    pub fn download(&self) -> Result<(), String> {
        self.begin(Voice::Missing, Voice::Downloading(0, pack::megabytes()))?;
        let done = pack::download(&self.dir, |mb| *lock(&self.now) = Voice::Downloading(mb, pack::megabytes()));
        *lock(&self.now) = if done.is_ok() { Voice::Ready } else { Voice::Missing };
        done
    }

    /// Reads the model into memory (about half a second), so the first order is not slower than the rest.
    pub fn warm_up(&self) -> Result<Arc<OfflineRecognizer>, String> {
        let mut ear = lock(&self.ear);
        if let Some(e) = &*ear {
            return Ok(e.clone());
        }
        let file = |name: &str| Some(self.dir.join(name).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.nemo_ctc.model = file(pack::MODEL);
        config.model_config.tokens = file(pack::TOKENS);
        config.model_config.num_threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4)) as i32;
        let new = Arc::new(OfflineRecognizer::create(&config).ok_or("The voice pack could not be opened")?);
        *ear = Some(new.clone());
        Ok(new)
    }

    /// Ends the recording now instead of waiting for silence.
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }

    /// Records one order and returns what was said.
    pub fn listen(&self) -> Result<String, String> {
        self.begin(Voice::Ready, Voice::Listening)?;
        self.stop.store(false, Relaxed);
        let said = self.record().and_then(|audio| {
            *lock(&self.now) = Voice::Thinking;
            let ear = self.warm_up()?;
            let stream = ear.create_stream();
            stream.accept_waveform(RATE as i32, &audio);
            ear.decode(&stream);
            match stream.get_result().map(|r| r.text.trim().to_owned()) {
                Some(text) if !text.is_empty() => Ok(text),
                _ => Err(NOTHING.into()),
            }
        });
        *lock(&self.now) = Voice::Ready;
        said
    }

    /// Records until the person has been quiet for a moment.
    fn record(&self) -> Result<Vec<f32>, String> {
        let mut config = VadModelConfig { sample_rate: RATE as i32, num_threads: 1, ..Default::default() };
        config.silero_vad = SileroVadModelConfig {
            model: Some(self.dir.join(pack::SPEECH).to_string_lossy().into_owned()),
            threshold: 0.5,
            min_silence_duration: 0.9, // long enough to think between dishes
            min_speech_duration: 0.2,
            window_size: 512,
            max_speech_duration: 20.0,
        };
        let vad = VoiceActivityDetector::create(&config, 30.0).ok_or("The voice pack could not be opened")?;
        let mic = mic::open()?;
        let to_16k = LinearResampler::create(mic.rate as i32, RATE as i32).ok_or("This microphone is not supported")?;

        let mut audio: Vec<f32> = Vec::new();
        let mut started = None;
        while let Some(chunk) = mic.next()? {
            let chunk = to_16k.resample(&chunk, false);
            vad.accept_waveform(&chunk);
            audio.extend(chunk);
            if started.is_none() && vad.detected() {
                started = Some(audio.len().saturating_sub(RATE * 3 / 5)); // keep the first sound
            }
            let finished = !vad.is_empty() || self.stop.load(Relaxed);
            if finished || audio.len() > RATE * if started.is_some() { 20 } else { 7 } {
                break;
            }
        }
        Ok(audio.split_off(started.ok_or(NOTHING)?))
    }
}
