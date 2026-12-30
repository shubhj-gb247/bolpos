//! The voice pack: AI4Bharat's IndicConformer for Hindi (MIT licence), Silero's speech detector (MIT licence), and
//! CAM++ from 3D-Speaker, which tells people apart (Apache 2.0 licence).
//! It is downloaded once instead of making every app update 230 MB.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const MODEL: &str = "model.int8.onnx";
pub const TOKENS: &str = "tokens.txt";
pub const SPEECH: &str = "speech.onnx";
pub const PERSON: &str = "person.onnx";

pub struct Part {
    name: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}

// The addresses name an exact revision, and the checksum refuses anything else.
pub const ALL: &[Part] = &[
    Part {
        name: TOKENS,
        url: "https://huggingface.co/NiranjanYadavIN/indicconformer-sherpa-onnx/resolve/dc0fe4b4f11c4970a76b2935a4191d7da3d128cc/tokens.txt",
        size: 67605,
        sha256: "ee60967630213f31951817ac8b402b92ec18cce80718a24a49b388e56672dfb2",
    },
    Part {
        name: SPEECH,
        url: "https://huggingface.co/csukuangfj/vad/resolve/fba88cd2e921609e7675c3aaf51e0b9b295da4bc/silero_vad_v5.onnx",
        size: 2313101,
        sha256: "6b99cbfd39246b6706f98ec13c7c50c6b299181f2474fa05cbc8046acc274396",
    },
    Part {
        name: MODEL,
        url: "https://huggingface.co/NiranjanYadavIN/indicconformer-sherpa-onnx/resolve/dc0fe4b4f11c4970a76b2935a4191d7da3d128cc/hi/model.int8.onnx",
        size: 197595593,
        sha256: "915c71e04dd7e5378a4057fdebb252b3a587188e4e99db6d7ce0909ad5ad05fa",
    },
    Part {
        name: PERSON,
        url: "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/7829dca2f727a909e19d85983779c16db91a8f98/3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
        size: 28281165,
        sha256: "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b",
    },
];
/// What orders need.
const WORDS: &[Part] = ALL.split_at(3).0;
/// Came with 0.9.0. Orders work without it.
pub const PEOPLE: &[Part] = ALL.split_at(3).1;

pub fn megabytes(parts: &[Part]) -> u64 {
    parts.iter().map(|p| p.size).sum::<u64>() / 1_000_000
}

pub fn complete(dir: &Path) -> bool {
    has(dir, WORDS)
}

/// A part gets its real name only after its checksum was right, so the size is enough here.
pub fn has(dir: &Path, parts: &[Part]) -> bool {
    parts.iter().all(|p| size(&dir.join(p.name)) == p.size)
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

pub fn download(dir: &Path, parts: &[Part], mut progress: impl FnMut(u64)) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("Could not save the voice pack: {e}");
    fs::create_dir_all(dir).map_err(disk)?;
    let mut before = 0;
    for part in parts {
        let done = dir.join(part.name);
        if size(&done) != part.size {
            let half = dir.join(format!("{}.part", part.name));
            fetch(part, &half, |n| progress((before + n) / 1_000_000))?;
            if checksum(&half).map_err(disk)? != part.sha256 {
                let _ = fs::remove_file(&half);
                return Err("The voice pack was damaged on the way. Please try again".into());
            }
            fs::rename(&half, &done).map_err(disk)?;
        }
        before += part.size;
    }
    Ok(())
}

fn fetch(part: &Part, to: &Path, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let net = |e: String| format!("The download stopped. Check the internet and try again ({e})");
    let mut have = size(to);
    if have == part.size {
        return Ok(());
    }
    if have > part.size {
        have = 0;
    }
    let mut ask = ureq::get(part.url);
    if have > 0 {
        ask = ask.header("Range", format!("bytes={have}-"));
    }
    let mut answer = ask.call().map_err(|e| net(e.to_string()))?;
    if answer.status() != 206 {
        have = 0; // the server sends it from the start
    }
    let mut file = if have > 0 { OpenOptions::new().append(true).open(to) } else { File::create(to) }.map_err(|e| e.to_string())?;
    let mut from = answer.body_mut().as_reader();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = from.read(&mut buf).map_err(|e| net(e.to_string()))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("Could not save the voice pack: {e}"))?;
        have += n as u64;
        progress(have);
    }
    file.sync_all().map_err(|e| e.to_string())
}

fn checksum(path: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
