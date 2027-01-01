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
    people: Mutex<Option<Arc<SpeakerEmbeddingExtractor>>>,
    /// What was heard last, until somebody asks whose voice it was.
    last: Mutex<Vec<f32>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Listener {
    /// `dir` is where the voice pack is kept.
    pub fn new(dir: PathBuf) -> Listener {
        let now = if pack::complete(&dir) { Voice::Ready } else { Voice::Missing };
        Listener { dir, now: Mutex::new(now), stop: AtomicBool::new(false), waiting: AtomicBool::new(false), wanted: AtomicBool::new(false), ear: Mutex::new(None), people: Mutex::new(None), last: Mutex::new(Vec::new()) }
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
        self.fetch(Voice::Missing, pack::ALL)
    }

    /// Packs from before 0.9.0 cannot tell people apart. This adds what is missing.
    pub fn download_people(&self) -> Result<(), String> {
        if self.knows_people() { Ok(()) } else { self.fetch(Voice::Ready, pack::PEOPLE) }
    }

    pub fn knows_people(&self) -> bool {
        pack::has(&self.dir, pack::PEOPLE)
    }

    fn fetch(&self, from: Voice, parts: &[pack::Part]) -> Result<(), String> {
        self.begin(from, Voice::Downloading(0, pack::megabytes(parts)))?;
        let done = pack::download(&self.dir, parts, |mb| *lock(&self.now) = Voice::Downloading(mb, pack::megabytes(parts)));
        *lock(&self.now) = if done.is_ok() { Voice::Ready } else { from };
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
        let (text, audio) = self.attend()?;
        *lock(&self.last) = audio;
        Ok(text)
    }

    /// Records one sentence and returns the print of the voice.
    pub fn lesson(&self) -> Result<Vec<f32>, String> {
        let (_, audio) = self.attend()?;
        if audio.len() < RATE * 33 / 10 {
            return Err("That was too short. Please say the whole sentence".into()); // about two of these seconds are silence
        }
        self.print_of(&audio)
    }

    /// What was said in a recording from a phone, 16,000 samples a second. The microphone here can be in use meanwhile.
    pub fn read(&self, sound: &[f32]) -> Result<String, String> {
        if !pack::complete(&self.dir) {
            return Err("The voice pack is not on the billing computer yet. Press Speak there once to download it".into());
        }
        let ear = self.warm_up()?;
        let stream = ear.create_stream();
        // The first and the last word need a little silence beside them.
        let quiet = vec![0.0; RATE / 2];
        stream.accept_waveform(RATE as i32, &[&quiet, sound, &quiet].concat());
        ear.decode(&stream);
        stream.get_result().map(|r| r.text.trim().to_owned()).filter(|t| !t.is_empty()).ok_or(NOTHING.into())
    }

    /// The print of the voice that was heard last, once.
    pub fn last_voice(&self) -> Option<Vec<f32>> {
        let audio = std::mem::take(&mut *lock(&self.last));
        if audio.is_empty() { None } else { self.print_of(&audio).ok() }
    }

    /// Numbers that are alike for the same person. The recording cannot be made again from them.
    fn print_of(&self, audio: &[f32]) -> Result<Vec<f32>, String> {
        const BROKEN: &str = "The voice pack cannot tell people apart yet. Download the rest of it first";
        let ear = {
            let mut people = lock(&self.people);
            match &*people {
                Some(p) => p.clone(),
                None => {
                    if !self.knows_people() {
                        return Err(BROKEN.into());
                    }
                    let config = SpeakerEmbeddingExtractorConfig { model: Some(self.dir.join(pack::PERSON).to_string_lossy().into_owned()), num_threads: 2, ..Default::default() };
                    let new = Arc::new(SpeakerEmbeddingExtractor::create(&config).ok_or(BROKEN)?);
                    people.insert(new).clone()
                }
            }
        };
        // Without the silence that `record` keeps on both sides.
        let (from, to) = (RATE * 8 / 10, audio.len().saturating_sub(RATE * 7 / 10));
        let speech = if to > from + RATE / 2 { &audio[from..to] } else { audio };
        let stream = ear.create_stream().ok_or(BROKEN)?;
        stream.accept_waveform(RATE as i32, speech);
        stream.input_finished();
        if !ear.is_ready(&stream) {
            return Err(NOTHING.into());
        }
        ear.compute(&stream).ok_or(NOTHING.into())
    }

    fn attend(&self) -> Result<(String, Vec<f32>), String> {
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
        // A customer's voice is not kept, not even for a moment.
        Ok(said?.map(|heard| heard.0))
    }

    fn hear(&self, patience: Option<usize>) -> Result<Option<(String, Vec<f32>)>, String> {
        self.stop.store(false, Relaxed);
        let said = self.record(patience).and_then(|audio| {
            let Some(audio) = audio else { return Ok(None) };
            *lock(&self.now) = Voice::Thinking;
            let ear = self.warm_up()?;
            let stream = ear.create_stream();
            stream.accept_waveform(RATE as i32, &audio);
            ear.decode(&stream);
            Ok(stream.get_result().map(|r| r.text.trim().to_owned()).filter(|t| !t.is_empty()).map(|t| (t, audio)))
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
