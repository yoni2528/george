use base64::{engine::general_purpose::STANDARD, Engine as _};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};


/// Samples captured so far, plus the live input stream while recording.
#[derive(Default)]
pub struct Recorder {
    inner: Mutex<Option<Active>>,
}

struct Active {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<i16>>>,
    sample_rate: u32,
    channels: u16,
}

// cpal's Stream isn't Send on some platforms, but we only ever touch it from
// commands serialized behind the mutex.
unsafe impl Send for Active {}

#[cfg(target_os = "macos")]
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeAudio: *mut objc2::runtime::AnyObject;
}

/// What macOS says about the microphone: 0 not asked yet · 1 restricted · 2 denied ·
/// 3 allowed.
#[cfg(target_os = "macos")]
fn microphone_status() -> isize {
    unsafe {
        let Some(devices) = objc2::runtime::AnyClass::get(c"AVCaptureDevice") else { return 3 };
        objc2::msg_send![devices, authorizationStatusForMediaType: AVMediaTypeAudio]
    }
}

/// The same on Windows, which only has an off switch.
#[cfg(windows)]
fn microphone_status() -> isize {
    if crate::win::microphone_off() { 2 } else { 3 }
}

pub fn microphone_allowed() -> bool {
    microphone_status() == 3
}

/// Whether macOS has been told no to the microphone. It doesn't refuse then: it hands
/// over silence, and everything seems to work but nothing is ever heard.
pub fn microphone_refused() -> bool {
    matches!(microphone_status(), 1 | 2)
}

/// Have macOS ask the user. That's also what puts George on its Microphone list. It
/// asks only the first time, and answers later, in the status.
#[cfg(target_os = "macos")]
pub fn ask_for_microphone() {
    unsafe {
        let Some(devices) = objc2::runtime::AnyClass::get(c"AVCaptureDevice") else { return };
        let answered = block2::RcBlock::new(|_allowed: objc2::runtime::Bool| {});
        let _: () = objc2::msg_send![devices, requestAccessForMediaType: AVMediaTypeAudio, completionHandler: &*answered];
    }
}

/// Windows doesn't ask: it's on, or it's off in its settings.
#[cfg(windows)]
pub fn ask_for_microphone() {}

/// Start capturing from the default input device. Idempotent-ish: an in-flight
/// recording is dropped and replaced.
#[tauri::command]
pub fn record_start(
    state: tauri::State<Recorder>,
    speaker: tauri::State<crate::tts::Speaker>,
    device_name: Option<String>,
) -> Result<(), String> {
    let mut slot = state.inner.lock().map_err(|e| e.to_string())?;
    if slot.is_some() { return Err("A recording is already active".into()); }
    if microphone_refused() {
        return Err(if cfg!(windows) {
            "Windows has the microphone switched off for desktop apps. Switch it on in Windows Settings, under Privacy & security, Microphone."
        } else {
            "George isn't allowed to use the microphone. Press Allow next to Microphone in George's Settings, Mac control."
        }
        .into());
    }
    // Your voice comes first: whatever was being read out stops here, and so the
    // microphone doesn't pick George's own voice up either.
    speaker.silence();

    let samples: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = samples.clone();
    let (stream, sample_rate, channels) = open_microphone(device_name, move |chunk| {
        if let Ok(mut buf) = sink.lock() {
            buf.extend(chunk);
        }
    })?;
    *slot = Some(Active {
        stream,
        samples,
        sample_rate,
        channels,
    });
    Ok(())
}

/// The microphone everything listens through, by name.
pub fn microphone_name() -> Option<String> {
    cpal::default_host().default_input_device()?.name().ok()
}

/// Open a microphone, the usual one unless it's named, and pass on what it hears: 16-bit,
/// its channels side by side. Closed when the stream is dropped. Says its rate and how many
/// channels there are.
pub fn open_microphone(name: Option<String>, mut hear: impl FnMut(Vec<i16>) + Send + 'static) -> Result<(cpal::Stream, u32, u16), String> {
    let host = cpal::default_host();
    let device = if let Some(name) = name.filter(|s| !s.is_empty()) {
        host.input_devices().map_err(|e| e.to_string())?
            .find(|d| d.name().ok().as_deref() == Some(name.as_str()))
            .ok_or_else(|| format!("Microphone not connected: {name}"))?
    } else {
        host.default_input_device().ok_or_else(|| "no microphone found".to_string())?
    };
    let config = device.default_input_config().map_err(|e| format!("no input config: {e}"))?;
    let (rate, channels) = (config.sample_rate().0, config.channels());
    let err_fn = |e| eprintln!("input stream error: {e}");
    // Normalize whatever the device gives us into i16 PCM.
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            device.build_input_stream(&config.into(), move |data: &[f32], _: &_| hear(data.iter().map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).collect()), err_fn, None)
        }
        cpal::SampleFormat::I16 => device.build_input_stream(&config.into(), move |data: &[i16], _: &_| hear(data.to_vec()), err_fn, None),
        cpal::SampleFormat::U16 => device.build_input_stream(&config.into(), move |data: &[u16], _: &_| hear(data.iter().map(|s| (*s as i32 - 32768) as i16).collect()), err_fn, None),
        f => return Err(format!("unsupported sample format {f:?}")),
    }
    .map_err(|e| format!("could not open microphone: {e}"))?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rate, channels))
}

/// Stop capturing and return the take as a base64 WAV (16-bit PCM, mono).
#[tauri::command]
pub fn record_stop(state: tauri::State<Recorder>) -> Result<String, String> {
    let mut slot = state.inner.lock().map_err(|e| e.to_string())?;
    let active = slot.take().ok_or_else(|| "not recording".to_string())?;
    drop(active.stream); // stops capture

    let taken = active
        .samples
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    encode_take(&taken, active.channels, active.sample_rate)
}

/// The audio so far as a base64 WAV, leaving the recording running — for showing
/// a live transcript. Off the main thread: long takes take a moment to encode.
#[tauri::command]
pub async fn record_snapshot(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Recorder>();
        let (taken, channels, sample_rate) = {
            let slot = state.inner.lock().map_err(|e| e.to_string())?;
            let active = slot.as_ref().ok_or_else(|| "not recording".to_string())?;
            let taken = active.samples.lock().map_err(|e| e.to_string())?.clone();
            (taken, active.channels, active.sample_rate)
        };
        encode_take(&taken, channels, sample_rate)
    })
    .await
    .map_err(|e| e.to_string())?
}

const SPECTRUM_BANDS: usize = 32;
/// Mono samples per reading: about 43ms at 48kHz.
const SPECTRUM_WINDOW: usize = 2048;

#[derive(Serialize)]
pub struct Spectrum {
    level: f32,
    bands: Vec<f32>,
}

/// How loud it is right now, whichever way George is listening: 0 to 1, and 0 when he isn't.
#[tauri::command]
pub fn voice_level(state: tauri::State<Recorder>) -> f32 {
    let held = state.inner.lock().ok().and_then(|slot| {
        let active = slot.as_ref()?;
        let samples = active.samples.lock().ok()?;
        let window = (active.sample_rate as usize * active.channels.max(1) as usize * 60 / 1000).max(1);
        Some(rms(&samples[samples.len().saturating_sub(window)..]))
    });
    held.unwrap_or_else(crate::ear::loudness)
}

/// What the mic hears right now, for the equalizer: loudness (RMS of the last
/// 60ms, 0..1) and the energy per frequency band. All zero when not recording.
#[tauri::command]
pub fn record_spectrum(state: tauri::State<Recorder>) -> Spectrum {
    let silent = || Spectrum { level: 0.0, bands: vec![0.0; SPECTRUM_BANDS] };
    let Ok(slot) = state.inner.lock() else { return silent() };
    let Some(active) = slot.as_ref() else { return silent() };
    let channels = active.channels.max(1) as usize;
    let (recent, level) = {
        let Ok(samples) = active.samples.lock() else { return silent() };
        let window = (active.sample_rate as usize * channels * 60 / 1000).max(1);
        let level = rms(&samples[samples.len().saturating_sub(window)..]);
        (samples[samples.len().saturating_sub(SPECTRUM_WINDOW * channels)..].to_vec(), level)
    };
    let mono: Vec<f32> = recent
        .chunks(channels)
        .map(|f| f.iter().map(|s| *s as f32).sum::<f32>() / f.len() as f32 / i16::MAX as f32)
        .collect();
    Spectrum { level, bands: band_levels(&mono, active.sample_rate) }
}

/// Center of a band: log-spaced like hearing, 80Hz up to 8kHz (or what the rate allows).
fn band_frequency(band: usize, rate: u32) -> f32 {
    let top = 8000f32.min(rate as f32 * 0.45);
    80.0 * (top / 80.0).powf(band as f32 / (SPECTRUM_BANDS - 1) as f32)
}

/// Energy per band, 0..1 on a -72..-20dB scale. Goertzel per band: 32 frequencies
/// are all we need, so a full FFT would be wasted.
fn band_levels(mono: &[f32], rate: u32) -> Vec<f32> {
    if mono.len() < 64 {
        return vec![0.0; SPECTRUM_BANDS];
    }
    let span = (mono.len() - 1) as f32;
    let window: Vec<f32> = (0..mono.len())
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / span).cos())
        .collect();
    let gain: f32 = window.iter().sum();
    (0..SPECTRUM_BANDS)
        .map(|band| {
            let coeff = 2.0 * (std::f32::consts::TAU * band_frequency(band, rate) / rate as f32).cos();
            let (mut s1, mut s2) = (0f32, 0f32);
            for (sample, w) in mono.iter().zip(&window) {
                let s = sample * w + coeff * s1 - s2;
                s2 = s1;
                s1 = s;
            }
            let amplitude = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt() * 2.0 / gain;
            ((20.0 * (amplitude + 1e-6).log10() + 72.0) / 52.0).clamp(0.0, 1.0)
        })
        .collect()
}

fn rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|s| (*s as f64).powi(2)).sum();
    ((sum / samples.len() as f64).sqrt() / i16::MAX as f64) as f32
}

/// Speech needs no more than this, and a smaller upload transcribes faster.
const UPLOAD_RATE: u32 = 16_000;

/// Average down to `UPLOAD_RATE`; recording below it is left alone.
fn downsample(mono: Vec<i16>, rate: u32) -> (Vec<i16>, u32) {
    if rate <= UPLOAD_RATE {
        return (mono, rate);
    }
    let out_len = (mono.len() as u64 * UPLOAD_RATE as u64 / rate as u64) as usize;
    let edge = |i: usize| (i as u64 * rate as u64 / UPLOAD_RATE as u64) as usize;
    let out = (0..out_len)
        .map(|i| {
            let part = &mono[edge(i)..edge(i + 1).min(mono.len())];
            (part.iter().map(|s| *s as i32).sum::<i32>() / part.len().max(1) as i32) as i16
        })
        .collect();
    (out, UPLOAD_RATE)
}

/// Encode raw interleaved samples as a base64 mono WAV.
pub fn encode_take(taken: &[i16], channels: u16, sample_rate: u32) -> Result<String, String> {
    if taken.is_empty() {
        return Err("nothing recorded".into());
    }

    // Downmix to mono so the upload stays small.
    let mono: Vec<i16> = if channels > 1 {
        taken
            .chunks(channels as usize)
            .map(|f| (f.iter().map(|s| *s as i32).sum::<i32>() / f.len() as i32) as i16)
            .collect()
    } else {
        taken.to_vec()
    };
    let (mono, sample_rate) = downsample(mono, sample_rate);

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut buf = std::io::Cursor::new(Vec::<u8>::new());
    {
        let mut w = hound::WavWriter::new(&mut buf, spec).map_err(|e| e.to_string())?;
        for s in mono {
            w.write_sample(s).map_err(|e| e.to_string())?;
        }
        w.finalize().map_err(|e| e.to_string())?;
    }
    Ok(STANDARD.encode(buf.into_inner()))
}

/// Throw away an in-flight recording without transcribing it.
#[tauri::command]
pub fn record_cancel(state: tauri::State<Recorder>) -> Result<(), String> {
    let mut slot = state.inner.lock().map_err(|e| e.to_string())?;
    *slot = None;
    Ok(())
}

#[tauri::command]
pub fn record_input_devices() -> Result<Vec<String>, String> {
    let mut names: Vec<String> = cpal::default_host().input_devices()
        .map_err(|e| e.to_string())?.filter_map(|d| d.name().ok()).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

const GEMINI_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent";
const GEMINI_PROMPT: &str = "Transcribe this recording word for word, in the language spoken. \
Return only the transcript, with punctuation, and nothing else. If there is no speech, return nothing.";
const NO_SPEECH: &str = "No speech was heard. Check the microphone and try again.";

/// Transcribe a take. `engine` is "local" (on this computer) or "gemini". `language` is a
/// code like "he" or "en", or "auto". `model` is the local model that's picked: one George
/// runs in itself answers here, and any other is whisper.cpp's server's to answer.
#[tauri::command]
pub async fn transcribe(
    engine: String,
    audio_b64: String,
    language: String,
    api_key: String,
    model: Option<String>,
) -> Result<String, String> {
    if audio_b64.is_empty() {
        return Err("The recording is empty.".into());
    }
    if engine == "gemini" {
        return transcribe_gemini(api_key.trim(), audio_b64).await;
    }
    transcribe_take(&audio_b64, &language, model, false).await
}

/// How much of Whisper's thirty seconds is listened to when it's done quickly: fifteen.
/// Half the time, and now and then a word in another language comes out wrong.
const QUICK_CONTEXT: u32 = 768;
const QUICK_BYTES: usize = 16_000 * 2 * 9;

/// The same on this computer only, whichever model does it. `quick` is for a short take whose
/// words are only checked against the few commands George knows by heart.
pub async fn transcribe_take(audio_b64: &str, language: &str, model: Option<String>, quick: bool) -> Result<String, String> {
    let audio = STANDARD.decode(audio_b64).map_err(|_| "The recording is empty.".to_string())?;
    #[cfg(windows)]
    if let Some(id) = model.as_deref().filter(|id| crate::whisper::model(id).is_ok_and(|m| m.own())) {
        let recognizer = crate::whisper::own(id).await?;
        let text = tauri::async_runtime::spawn_blocking(move || crate::sherpa::transcribe(&recognizer, &audio))
            .await
            .map_err(|e| e.to_string())??;
        return if text.is_empty() { Err(NO_SPEECH.into()) } else { Ok(text) };
    }
    let _ = model;
    if quick && audio.len() > QUICK_BYTES {
        return Err("too long to be done quickly".into());
    }
    transcribe_local(audio, language, quick).await
}

async fn transcribe_gemini(api_key: &str, audio_b64: String) -> Result<String, String> {
    if api_key.is_empty() {
        return Err("Add a Gemini API key in Settings.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    // The key goes in a header and errors never echo the request.
    let response = client
        .post(GEMINI_URL)
        .header("x-goog-api-key", api_key)
        .json(&serde_json::json!({
            "contents": [{ "parts": [
                { "text": GEMINI_PROMPT },
                { "inline_data": { "mime_type": "audio/wav", "data": audio_b64 } }
            ] }],
            "generationConfig": { "temperature": 0 }
        }))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() { "Gemini took too long to answer. Try again.".to_string() }
            else { "Couldn't reach Gemini. Check the internet connection.".to_string() }
        })?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let reason = match status {
            400 => "check that the key is valid",
            401 | 403 => "the key isn't authorized",
            429 => "the quota is used up, try later",
            500..=599 => "the service is down, try later",
            _ => "the request was refused",
        };
        return Err(format!("Gemini {status}: {reason}."));
    }
    let data: serde_json::Value = response.json().await.map_err(|_| "Gemini sent an answer that can't be read.".to_string())?;
    let text = data
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| {
                    // Thinking parts aren't part of the transcript.
                    if p.get("thought").and_then(|v| v.as_bool()) == Some(true) { None }
                    else { p.get("text").and_then(|t| t.as_str()) }
                })
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
        .trim()
        .to_string();
    if text.is_empty() { Err(NO_SPEECH.into()) } else { Ok(text) }
}

async fn transcribe_local(audio: Vec<u8>, language: &str, quick: bool) -> Result<String, String> {
    const DOWN: &str = "The local Whisper server isn't running. Check Voice in Settings.";
    let file = reqwest::multipart::Part::bytes(audio)
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let mut form = reqwest::multipart::Form::new()
        .part("file", file)
        .text("language", language.to_string())
        .text("response_format", "json")
        .text("temperature", "0");
    if quick {
        // Never tried again with other settings, as it is when Whisper doubts itself: then
        // these words are left, and the ones written down in full are waited for.
        form = form.text("audio_ctx", QUICK_CONTEXT.to_string()).text("temperature_inc", "0").text("no_timestamps", "true");
    }
    // One for all of them, so the way to the server stays open.
    static CLIENT: std::sync::LazyLock<Option<reqwest::Client>> = std::sync::LazyLock::new(|| reqwest::Client::builder().timeout(std::time::Duration::from_secs(90)).build().ok());
    let client = CLIENT.as_ref().ok_or(DOWN)?;
    let response = client
        .post(format!("{}/inference", crate::whisper::SERVER))
        .multipart(form)
        .send()
        .await
        .map_err(|_| DOWN.to_string())?;
    if !response.status().is_success() {
        return Err(DOWN.to_string());
    }
    let data: serde_json::Value = response.json().await.map_err(|_| "Whisper sent an answer that can't be read.".to_string())?;
    local_text(&data)
}

/// Whisper marks silence with bracketed tags like `[BLANK_AUDIO]`; those aren't speech.
fn local_text(data: &serde_json::Value) -> Result<String, String> {
    let text = data.get("text").and_then(|t| t.as_str()).unwrap_or_default();
    let mut kept = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if kept.is_empty() { Err(NO_SPEECH.into()) } else { Ok(kept) }
}
