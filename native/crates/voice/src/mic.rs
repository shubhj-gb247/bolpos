//! The default microphone, as mono sound.
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, SampleFormat, SizedSample,
};
use std::{
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

type Sound = Result<Vec<f32>, String>;

pub struct Mic {
    pub rate: u32,
    sound: Receiver<Sound>,
    _stream: Option<cpal::Stream>, // recording stops when this is dropped
}

impl Mic {
    /// The next bit of sound, or None at the end of a test recording.
    pub fn next(&self) -> Result<Option<Vec<f32>>, String> {
        match self.sound.recv_timeout(Duration::from_secs(3)) {
            Ok(sound) => sound.map(Some),
            Err(RecvTimeoutError::Disconnected) => Ok(None),
            Err(RecvTimeoutError::Timeout) => Err("The microphone gives no sound. Check that apps are allowed to use it".into()),
        }
    }
}

pub fn open() -> Result<Mic, String> {
    let (send, sound) = channel();
    // Lets the automatic test speak through a file on machines that have no microphone.
    if let Some(file) = std::env::var_os("BOLPOS_TEST_VOICE") {
        let wave = sherpa_onnx::Wave::read(&file.to_string_lossy()).ok_or("The test recording could not be read")?;
        for chunk in wave.samples().chunks(1600) {
            let _ = send.send(Ok(chunk.to_vec()));
        }
        let _ = send.send(Ok(vec![0.0; wave.sample_rate() as usize * 2]));
        return Ok(Mic { rate: wave.sample_rate() as u32, sound, _stream: None });
    }
    let device = cpal::default_host().default_input_device().ok_or("No microphone found. Connect one and try again")?;
    let blocked = |e: cpal::Error| format!("The microphone could not be opened. Check that apps are allowed to use it ({e})");
    let config = device.default_input_config().map_err(blocked)?;
    let stream = match config.sample_format() {
        SampleFormat::F32 => start::<f32>(&device, config.config(), send),
        SampleFormat::I16 => start::<i16>(&device, config.config(), send),
        SampleFormat::I32 => start::<i32>(&device, config.config(), send),
        SampleFormat::U16 => start::<u16>(&device, config.config(), send),
        SampleFormat::U8 => start::<u8>(&device, config.config(), send),
        other => return Err(format!("This microphone is not supported ({other})")),
    }
    .map_err(blocked)?;
    stream.play().map_err(blocked)?;
    Ok(Mic { rate: config.sample_rate(), sound, _stream: Some(stream) })
}

fn start<T: SizedSample>(device: &cpal::Device, config: cpal::StreamConfig, send: Sender<Sound>) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let failed = send.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mono = data.chunks(channels).map(|c| c.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / channels as f32).collect();
            let _ = send.send(Ok(mono));
        },
        move |e| {
            // Short gaps in the sound are reported here too, and do not matter.
            if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated) {
                let _ = failed.send(Err("The microphone was disconnected".into()));
            }
        },
        None,
    )
}
