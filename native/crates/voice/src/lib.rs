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
    time::Duration,
};

const RATE: usize = 16000;
const NOTHING: &str = "Did not hear anything. Please speak a little louder or closer";

/// The microphone button's engine. All of it can be called from any thread.
pub struct Listener {
    dir: PathBuf,
    now: Mutex<Voice>,
    stop: AtomicBool,
    /// Partner is waiting for somebody to speak. The microphone button goes first.
    waiting: AtomicBool,
    wanted: AtomicBool,
    ear: Mutex<Option<Arc<OfflineRecognizer>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Listener {
    /// `dir` is where the voice pack is kept.
    pub fn new(dir: PathBuf) -> Listener {
        let now = if pack::complete(&dir) { Voice::Ready } else { Voice::Missing };
        Listener { dir, now: Mutex::new(now), stop: AtomicBool::new(false), waiting: AtomicBool::new(false), wanted: AtomicBool::new(false), ear: Mutex::new(None) }
    }

    pub fn now(&self) -> Voice {
        match *lock(&self.now) {
            _ if self.waiting.load(Relaxed) => Voice::Ready,
            now => now,
        }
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
        self.wanted.store(true, Relaxed);
        for _ in 0..150 {
            if !self.waiting.load(Relaxed) {
                break;
            }
            self.stop();
            std::thread::sleep(Duration::from_millis(20));
        }
        let begun = self.begin(Voice::Ready, Voice::Listening);
        self.wanted.store(false, Relaxed);
        begun?;
        self.hear(Some(7)).and_then(|said| said.ok_or(NOTHING.into()))
    }

    /// Waits as long as it takes for somebody to speak. None when it was stopped, or it was only noise.
    pub fn overhear(&self) -> Result<Option<String>, String> {
        if self.wanted.load(Relaxed) || self.begin(Voice::Ready, Voice::Listening).is_err() {
            std::thread::sleep(Duration::from_millis(300)); // the microphone button is in use
            return Ok(None);
        }
        self.waiting.store(true, Relaxed);
        let said = self.hear(None);
        self.waiting.store(false, Relaxed);
        said
    }

    fn hear(&self, patience: Option<usize>) -> Result<Option<String>, String> {
        self.stop.store(false, Relaxed);
        let said = self.record(patience).and_then(|audio| {
            let Some(audio) = audio else { return Ok(None) };
            *lock(&self.now) = Voice::Thinking;
            let ear = self.warm_up()?;
            let stream = ear.create_stream();
            stream.accept_waveform(RATE as i32, &audio);
            ear.decode(&stream);
            Ok(stream.get_result().map(|r| r.text.trim().to_owned()).filter(|t| !t.is_empty()))
        });
        *lock(&self.now) = Voice::Ready;
        said
    }

    /// Records until the person has been quiet for a moment. `patience` is how many seconds to wait for a first word.
    fn record(&self, patience: Option<usize>) -> Result<Option<Vec<f32>>, String> {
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
                started = Some(audio.len().saturating_sub(RATE)); // keep the first sound
            }
            let finished = !vad.is_empty() || self.stop.load(Relaxed);
            let limit = if started.is_some() { Some(20) } else { patience };
            if finished || limit.is_some_and(|s| audio.len() > RATE * s) {
                break;
            }
            if started.is_none() && patience.is_none() && audio.len() > RATE * 4 {
                audio.drain(..RATE * 2); // silence so far
            }
        }
        Ok(started.map(|s| audio.split_off(s)))
    }
}
