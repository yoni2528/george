//! Speech to text inside George, with sherpa-onnx. On a Mac whisper.cpp leans on Metal and
//! answers in under a second; on an ordinary PC its large model takes half a minute for one
//! sentence. A streaming model this small writes four seconds of speech down in a quarter
//! of one, on a single core, so it's what a PC listens with.

use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex};

use sherpa_onnx::{OnlineRecognizer, OnlineRecognizerConfig};

struct Loaded {
    id: String,
    recognizer: Arc<OnlineRecognizer>,
}

static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);
/// One take at a time: two would only share the same cores.
static BUSY: Mutex<()> = Mutex::new(());

/// What the model wants to hear after the last word, to write the end of it down: it
/// works in chunks of 1.28 s, and the last one is only done when it's full.
const TAIL_SECONDS: f32 = 1.5;

const BROKEN: &str = "The speech model couldn't be loaded. Remove it in Settings, Listening, and download it again.";

/// The files of a model, in its folder.
pub const FILES: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

/// The model in this folder, loaded once and kept until another is asked for. The first
/// load is the slow one: ONNX Runtime looks over the PC's devices before anything else,
/// and on some PCs that alone takes ten seconds. So it's asked for as George opens, and
/// whoever speaks meanwhile waits here for the same one.
pub fn load(id: &str, folder: &Path) -> Result<Arc<OnlineRecognizer>, String> {
    let mut slot = LOADED.lock().map_err(|e| e.to_string())?;
    if let Some(loaded) = slot.as_ref().filter(|l| l.id == id) {
        return Ok(loaded.recognizer.clone());
    }
    // The old one goes first: two of them is twice the memory.
    *slot = None;
    let file = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
    let mut config = OnlineRecognizerConfig::default();
    config.model_config.transducer.encoder = file(FILES[0]);
    config.model_config.transducer.decoder = file(FILES[1]);
    config.model_config.transducer.joiner = file(FILES[2]);
    // Read here and handed over as it is: a folder with Hebrew in its name opens here
    // without a second thought, and the library is spared finding it.
    config.model_config.tokens_buf = Some(std::fs::read(folder.join(FILES[3])).map_err(|_| BROKEN.to_string())?);
    config.model_config.model_type = Some("zipformer2".into());
    config.model_config.provider = Some("cpu".into());
    // More threads are slower with a model this small: measured, one is the fastest.
    config.model_config.num_threads = 1;
    config.decoding_method = Some("greedy_search".into());
    let recognizer = Arc::new(OnlineRecognizer::create(&config).ok_or_else(|| BROKEN.to_string())?);
    *slot = Some(Loaded { id: id.to_string(), recognizer: recognizer.clone() });
    Ok(recognizer)
}

/// Let go of the model, when whisper.cpp is listening instead or the model is removed.
pub fn unload() {
    if let Ok(mut slot) = LOADED.lock() {
        *slot = None;
    }
}

/// The words in a take: a WAV file, as it's recorded.
pub fn transcribe(recognizer: &OnlineRecognizer, wav: &[u8]) -> Result<String, String> {
    let mut reader = hound::WavReader::new(Cursor::new(wav)).map_err(|_| "The recording is empty.".to_string())?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let all: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let full = (1i64 << (spec.bits_per_sample.max(1) - 1)) as f32;
            reader.samples::<i32>().map_while(Result::ok).map(|s| s as f32 / full).collect()
        }
        hound::SampleFormat::Float => reader.samples::<f32>().map_while(Result::ok).collect(),
    };
    let mono: Vec<f32> = if channels == 1 { all } else { all.chunks(channels).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect() };
    if mono.is_empty() {
        return Ok(String::new());
    }
    let rate = spec.sample_rate as i32;
    let _one = BUSY.lock().map_err(|e| e.to_string())?;
    let stream = recognizer.create_stream();
    stream.accept_waveform(rate, &mono);
    stream.accept_waveform(rate, &vec![0.0; (rate as f32 * TAIL_SECONDS) as usize]);
    stream.input_finished();
    while recognizer.is_ready(&stream) {
        recognizer.decode(&stream);
    }
    Ok(recognizer.get_result(&stream).map(|r| r.text.trim().to_string()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a model and a recording of one's own: `SHERPA_MODEL=folder SHERPA_WAV=file`. A
    /// folder with Hebrew in its name is the test that matters, since a user's own may have.
    #[test]
    #[ignore]
    fn a_take_is_written_down() {
        let folder = std::path::PathBuf::from(std::env::var("SHERPA_MODEL").unwrap());
        let wav = std::fs::read(std::env::var("SHERPA_WAV").unwrap()).unwrap();
        let started = std::time::Instant::now();
        let recognizer = load("test", &folder).unwrap();
        println!("loaded in {} ms", started.elapsed().as_millis());
        let started = std::time::Instant::now();
        let text = transcribe(&recognizer, &wav).unwrap();
        println!("{text}  ({} ms)", started.elapsed().as_millis());
        assert!(!text.is_empty());
    }
}
