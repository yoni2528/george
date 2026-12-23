//! Listening without a key: the microphone stays open, and what's said is cut into
//! utterances by its loudness. Each is handed to the window, which has it written down on
//! this computer and decides whether it was meant for George. Nothing is kept or sent.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::stt;

const RATE: u32 = 16_000;
/// 20 ms.
const FRAME: usize = 320;
const FRAME_MS: u32 = 20;
/// Kept from before it was clear that someone is talking, so the first sound isn't lost.
const BEFORE: usize = RATE as usize * 4 / 10;
/// This much silence is a pause: the words so far are written down in case it's the end.
const PAUSE_MS: u32 = 320;
/// In a conversation they're written down sooner. If that was the end, the model is asked
/// while the silence is still being listened to, and each of these is time off the answer.
const PAUSE_AWAKE_MS: u32 = 200;
/// In a conversation, the least silence that may turn out to be a pause. Writing the words
/// down starts here, so that when the pause is there they are too. Many of these are only
/// a stop between two sounds: what was started for one is dropped at the next.
const HUSH_MS: u32 = 60;
/// And this much is the end. In a conversation people stop to think.
const END_ASLEEP_MS: u32 = 450;
const END_AWAKE_MS: u32 = 850;
// A request during an active conversation, once its words are written down. The
// transcript can shorten only its first pause, never a correction or a new id.
const SHORT_END_MS: u32 = 640;
static SHORT_ID: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub fn ear_short_command(id: u64) {
    if std::env::var_os("GEORGE_LEGACY_EAR").is_none() {
        SHORT_ID.store(id, SeqCst);
    }
}
/// Less talking than this is a cough or a door.
const LEAST_MS: u32 = 180;
/// Asleep, only the start matters: that's where the name is.
const MOST_ASLEEP: usize = RATE as usize * 8;
const MOST_AWAKE: usize = RATE as usize * 60;

/// In a conversation, rather than waiting for the name.
static AWAKE: AtomicBool = AtomicBool::new(false);
/// Counts starts and stops: a listener from before the last one ends itself.
static TURN: AtomicU64 = AtomicU64::new(0);
/// How loud the last moment was, as the bits of an f32: for George to move to.
static LOUDNESS: AtomicU32 = AtomicU32::new(0);
static PROBLEM: Mutex<String> = Mutex::new(String::new());

#[derive(Debug, PartialEq)]
enum News {
    Start(u64),
    /// A pause, with everything said in this utterance.
    /// Which hush it grew out of comes along; 0 for none.
    Pause(u64, u32, Vec<i16>),
    /// Quiet for a moment, with everything said so far. Counted from 1 in each utterance.
    Hush(u64, u32, Vec<i16>),
    /// It went on after all.
    More(u64),
    /// Over. The sound comes along only if it isn't what the last pause had.
    End(u64, Option<Vec<i16>>, u32, bool),
    /// It wasn't speech.
    Nothing(u64),
}

struct Utterance {
    id: u64,
    samples: Vec<i16>,
    loud_ms: u32,
    quiet_ms: u32,
    peak: f32,
    paused: bool,
    resumed: bool,
    hushes: u32,
}

/// Cuts a stream of sound into utterances. Rooms and microphones differ a great deal in
/// how loud they are, so speech is told from the background that's there at the time.
struct Cutter {
    frame: Vec<i16>,
    before: VecDeque<i16>,
    /// Which of the last frames were loud.
    recent: VecDeque<bool>,
    floor: f32,
    now: Option<Utterance>,
    next: u64,
}

fn level(samples: &[i16]) -> f32 {
    let sum: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
    ((sum / samples.len().max(1) as f64).sqrt() / f64::from(i16::MAX)) as f32
}

impl Cutter {
    fn new(first: u64) -> Self {
        Cutter { frame: Vec::with_capacity(FRAME), before: VecDeque::new(), recent: VecDeque::new(), floor: 0.004, now: None, next: first }
    }

    fn push(&mut self, samples: &[i16], awake: bool) -> Vec<News> {
        let mut news = Vec::new();
        for sample in samples {
            self.frame.push(*sample);
            if self.frame.len() == FRAME {
                let frame = std::mem::replace(&mut self.frame, Vec::with_capacity(FRAME));
                self.take(&frame, awake, &mut news);
            }
        }
        news
    }

    fn take(&mut self, frame: &[i16], awake: bool, news: &mut Vec<News>) {
        let level = level(frame);
        // The background: found at once when it falls, and followed slowly when it rises,
        // so that music left on becomes part of it and a sentence doesn't.
        self.floor = if level < self.floor { self.floor + (level - self.floor) * 0.25 } else { (self.floor * 1.0035).min(level) }.max(0.0003);
        let loud = level > self.floor * 3.0 + 0.002;
        self.recent.push_back(loud);
        if self.recent.len() > 8 {
            self.recent.pop_front();
        }
        let Some(now) = &mut self.now else {
            self.before.extend(frame);
            while self.before.len() > BEFORE {
                self.before.pop_front();
            }
            if self.recent.iter().filter(|l| **l).count() >= 5 {
                let id = self.next;
                self.next += 1;
                self.now = Some(Utterance { id, samples: self.before.drain(..).collect(), loud_ms: 5 * FRAME_MS, quiet_ms: 0, peak: level, paused: false, resumed: false, hushes: 0 });
                news.push(News::Start(id));
            }
            return;
        };
        now.samples.extend(frame);
        now.peak = now.peak.max(level);
        if loud && level > now.peak * 0.12 {
            now.loud_ms += FRAME_MS;
            now.quiet_ms = 0;
            if std::mem::take(&mut now.paused) {
                now.resumed = true;
                // What was asked for the pause before went with it; the next is asked about afresh.
                let _ = SHORT_ID.compare_exchange(now.id, 0, SeqCst, SeqCst);
                news.push(News::More(now.id));
            }
        } else {
            now.quiet_ms += FRAME_MS;
        }
        let spoke = now.loud_ms >= LEAST_MS;
        if awake && spoke && !now.paused && now.quiet_ms == HUSH_MS {
            now.hushes += 1;
            news.push(News::Hush(now.id, now.hushes, now.samples.clone()));
        }
        if spoke && !now.paused && now.quiet_ms >= if awake { PAUSE_AWAKE_MS } else { PAUSE_MS } {
            now.paused = true;
            news.push(News::Pause(now.id, now.hushes, now.samples.clone()));
        }
        let short = awake && now.paused && now.id == SHORT_ID.load(SeqCst);
        let over = now.quiet_ms >= if short { SHORT_END_MS } else if awake { END_AWAKE_MS } else { END_ASLEEP_MS };
        if over || now.samples.len() >= if awake { MOST_AWAKE } else { MOST_ASLEEP } {
            if let Some(done) = self.now.take() {
                news.push(if !spoke { News::Nothing(done.id) } else { News::End(done.id, (!done.paused).then_some(done.samples), done.quiet_ms, short && over && done.quiet_ms < END_AWAKE_MS) });
            }
            self.recent.clear();
        }
    }
}

/// From what the microphone gives to 16 kHz, one channel. Keeps its place between chunks.
struct Thinner {
    channels: usize,
    step: f64,
    at: f64,
    sum: f64,
    count: u32,
}

impl Thinner {
    fn new(rate: u32, channels: u16) -> Self {
        Thinner { channels: usize::from(channels.max(1)), step: f64::from(RATE) / f64::from(rate.max(1)), at: 0.0, sum: 0.0, count: 0 }
    }

    fn push(&mut self, chunk: &[i16]) -> Vec<i16> {
        let mut out = Vec::with_capacity((chunk.len() as f64 / self.channels as f64 * self.step) as usize + 1);
        for frame in chunk.chunks_exact(self.channels) {
            self.sum += frame.iter().map(|s| f64::from(*s)).sum::<f64>() / self.channels as f64;
            self.count += 1;
            self.at += self.step;
            while self.at >= 1.0 {
                self.at -= 1.0;
                out.push((self.sum / f64::from(self.count.max(1))) as i16);
                if self.at < 1.0 {
                    self.sum = 0.0;
                    self.count = 0;
                }
            }
        }
        out
    }
}

pub fn loudness() -> f32 {
    f32::from_bits(LOUDNESS.load(SeqCst))
}

/// Start listening. Harmless if it already is.
#[tauri::command]
pub fn ear_start(app: AppHandle) -> Result<(), String> {
    if stt::microphone_refused() {
        return Err("George isn't allowed to use the microphone. Press Allow next to Microphone in George's Settings.".into());
    }
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    AWAKE.store(false, SeqCst);
    if let Ok(mut problem) = PROBLEM.lock() {
        problem.clear();
    }
    std::thread::spawn(move || {
        crate::note("ear: on");
        let mut first = crate::now_ms();
        while TURN.load(SeqCst) == turn {
            match listen(&app, turn, &mut first) {
                Ok(()) => {}
                Err(e) => {
                    let new = PROBLEM.lock().is_ok_and(|mut p| std::mem::replace(&mut *p, e.clone()) != e);
                    if new {
                        crate::note(&format!("ear: {e}"));
                        let _ = app.emit_to("main", "ear:problem", &e);
                    }
                    // No microphone now: one may be plugged in.
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
        }
        if TURN.load(SeqCst) == turn + 1 {
            LOUDNESS.store(0, SeqCst);
        }
        crate::note("ear: off");
    });
    Ok(())
}

/// Hear one microphone out, until it's another's turn or it goes quiet altogether.
fn listen(app: &AppHandle, turn: u64, first: &mut u64) -> Result<(), String> {
    let (heard, sound) = channel::<Vec<i16>>();
    let device = stt::microphone_name();
    // It belongs to this thread, and closes when this ends.
    let (_stream, rate, channels) = match std::env::var_os("GEORGE_EAR_FILE") {
        Some(file) => {
            let (rate, channels) = from_a_recording(file.into(), heard);
            (None, rate, channels)
        }
        None => {
            let (stream, rate, channels) = stt::open_microphone(None, move |chunk| drop(heard.send(chunk)))?;
            (Some(stream), rate, channels)
        }
    };
    let (mut thinner, mut cutter) = (Thinner::new(rate, channels), Cutter::new(*first));
    let mut checked = Instant::now();
    while TURN.load(SeqCst) == turn {
        match sound.recv_timeout(Duration::from_secs(3)) {
            Ok(chunk) => {
                let awake = AWAKE.load(SeqCst);
                let heard = thinner.push(&chunk);
                LOUDNESS.store(level(&heard).to_bits(), SeqCst);
                for news in cutter.push(&heard, awake) {
                    let wav = |samples: &[i16]| stt::encode_take(samples, 1, RATE).unwrap_or_default();
                    let _ = match &news {
                        News::Start(id) => app.emit_to("main", "ear:start", json!({ "id": id })),
                        News::Hush(id, hush, samples) => {
                            if let Ok(mut held) = HUSHED.lock() {
                                *held = Some((*id, *hush, Arc::new(wav(samples))));
                            }
                            NEWEST.send_replace((*id, *hush));
                            app.emit_to("main", "ear:hush", json!({ "id": id, "hush": hush, "ms": samples.len() / (RATE as usize / 1000) }))
                        }
                        News::Pause(id, hush, samples) => app.emit_to("main", "ear:pause", json!({ "id": id, "hush": hush, "wav": wav(samples) })),
                        News::More(id) => app.emit_to("main", "ear:more", json!({ "id": id })),
                        News::End(id, samples, quiet, short) => app.emit_to("main", "ear:end", json!({ "id": id, "quiet": quiet, "short": short, "wav": samples.as_deref().map(wav) })),
                        News::Nothing(id) => app.emit_to("main", "ear:nothing", json!({ "id": id })),
                    };
                }
                *first = cutter.next;
            }
            // Unplugged, or the computer slept: open whatever there is now.
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Ok(()),
        }
        // Headphones put on: listen through those, as everything else does.
        if checked.elapsed() > Duration::from_secs(4) {
            checked = Instant::now();
            if stt::microphone_name() != device {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// A recording in place of the microphone, for trying the ear out where there's none to
/// speak into, or none that hears the speakers: `GEORGE_EAR_FILE` names a WAV file, and it's
/// heard once it's there and again each time it changes. Quiet in between, as a room is.
fn from_a_recording(file: std::path::PathBuf, heard: std::sync::mpsc::Sender<Vec<i16>>) -> (u32, u16) {
    let read = |file: &std::path::Path| {
        let mut reader = hound::WavReader::open(file).ok()?;
        let spec = reader.spec();
        Some((spec.sample_rate, spec.channels.max(1), reader.samples::<i16>().map_while(Result::ok).collect::<Vec<i16>>()))
    };
    let (rate, channels) = read(&file).map_or((RATE, 1), |(rate, channels, _)| (rate, channels));
    std::thread::spawn(move || {
        let changed = |file: &std::path::Path| std::fs::metadata(file).and_then(|m| m.modified()).ok();
        // 20 ms at a time, as a microphone gives it.
        let frame = (rate as usize / 50) * channels as usize;
        let (mut last, mut waiting, mut quiet) = (None, VecDeque::<i16>::new(), 0u32);
        let began = Instant::now();
        for n in 1u32.. {
            if waiting.is_empty() {
                quiet += 1;
                if quiet >= 100 && quiet % 25 == 0 && changed(&file) != last {
                    last = changed(&file);
                    waiting.extend(read(&file).map(|(_, _, samples)| samples).unwrap_or_default());
                    quiet = 0;
                }
            }
            let chunk: Vec<i16> = (0..frame).map(|_| waiting.pop_front().unwrap_or(0)).collect();
            if heard.send(chunk).is_err() {
                return;
            }
            std::thread::sleep((Duration::from_millis(20) * n).saturating_sub(began.elapsed()));
        }
    });
    (rate, channels)
}

#[tauri::command]
pub fn ear_stop() {
    TURN.fetch_add(1, SeqCst);
}

/// Told when a conversation begins and ends: in one, a sentence may have longer pauses.
#[tauri::command]
pub fn ear_awake(on: bool) {
    AWAKE.store(on, SeqCst);
}

/// The sound up to the newest hush, and which that is.
static HUSHED: Mutex<Option<(u64, u32, Arc<String>)>> = Mutex::new(None);
static NEWEST: LazyLock<tokio::sync::watch::Sender<(u64, u32)>> = LazyLock::new(|| tokio::sync::watch::channel((0, 0)).0);

/// What was said up to a hush, written down. `quick` takes half the time, and is good
/// enough to know a simple command by; words for the model are written down in full. Given
/// up as soon as there's a newer hush, which has these words and more.
#[tauri::command]
pub async fn ear_text(id: u64, hush: u32, quick: bool, language: String, model: Option<String>) -> Result<String, String> {
    let sound = HUSHED.lock().ok().and_then(|held| held.as_ref().filter(|(i, h, _)| (*i, *h) == (id, hush)).map(|(_, _, sound)| sound.clone())).ok_or("there's a newer one")?;
    let mut newest = NEWEST.subscribe();
    tokio::select! {
        said = stt::transcribe_take(&sound, &language, model, quick) => said,
        _ = newest.wait_for(|n| *n != (id, hush)) => Err("there's a newer one".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: u32, loudness: f32) -> Vec<i16> {
        (0..RATE * ms / 1000).map(|i| ((i as f32 * 0.19).sin() * loudness * 32767.0) as i16).collect()
    }

    /// The kinds of news, in order.
    fn kinds(news: &[News]) -> String {
        news.iter().map(|n| match n { News::Start(_) => 'S', News::Pause(..) => 'P', News::Hush(..) => 'h', News::More(_) => 'M', News::End(_, Some(_), ..) => 'E', News::End(_, None, ..) => 'e', News::Nothing(_) => 'n' }).collect()
    }

    #[test]
    fn sentences_are_cut_at_silences() {
        let mut cutter = Cutter::new(1);
        let sound = [tone(1500, 0.001), tone(900, 0.1), tone(1200, 0.001), tone(700, 0.1), tone(1200, 0.001)].concat();
        let news = cutter.push(&sound, false);
        assert_eq!(kinds(&news), "SPeSPe");
        // The sound has the moment before it was noticed, and all of the words.
        let News::Pause(1, 0, said) = &news[1] else { panic!() };
        assert!((said.len() as u32 * 1000 / RATE) > 1200, "{}", said.len());
    }

    #[test]
    fn in_a_conversation_a_breath_is_not_the_end() {
        let sound = [tone(1500, 0.001), tone(600, 0.1), tone(600, 0.001), tone(600, 0.1), tone(1200, 0.001)].concat();
        assert_eq!(kinds(&Cutter::new(1).push(&sound, true)), "ShPMhPe");
        assert_eq!(kinds(&Cutter::new(1).push(&sound, false)), "SPeSPe");
    }

    #[test]
    fn fast_end_is_only_for_the_same_uninterrupted_command() {
        let id = 991100;
        let mut cutter = Cutter::new(id);
        let voice = tone(600, 0.1);
        let first = [voice.clone(), tone(320, 0.001)].concat();
        assert_eq!(kinds(&cutter.push(&first, true)), "ShP");
        SHORT_ID.store(id, SeqCst);
        let end = cutter.push(&tone(320, 0.001), true);
        assert!(matches!(&end[..], [News::End(_, None, 640, true)]));
        let mut resumed = Cutter::new(id);
        let correction = [voice.clone(), tone(600, 0.001), voice.clone(), tone(900, 0.001)].concat();
        let news = resumed.push(&correction, true);
        assert_eq!(kinds(&news), "ShPMhPe");
        assert!(matches!(news.last(), Some(News::End(_, None, 860, false))));
        let baseline = cutter.push(&[voice, tone(900, 0.001)].concat(), true);
        assert!(matches!(baseline.last(), Some(News::End(_, None, 860, false))));
        println!("audio frames: normal 860 ms, short 640 ms, corrected 860 ms");
        SHORT_ID.store(0, SeqCst);
    }

    #[test]
    fn a_hush_that_isnt_a_pause_is_told_from_the_one_that_is() {
        let sound = [tone(1500, 0.001), tone(400, 0.1), tone(100, 0.001), tone(400, 0.1), tone(300, 0.001)].concat();
        let news = Cutter::new(7).push(&sound, true);
        assert_eq!(kinds(&news), "ShhP");
        // The pause names the second, and the sound it grew out of had all of the words.
        let (News::Hush(7, 2, early), News::Pause(7, 2, said)) = (&news[2], &news[3]) else { panic!("{:?}", kinds(&news)) };
        assert_eq!((said.len() - early.len()) as u32 * 1000 / RATE, PAUSE_AWAKE_MS - HUSH_MS);
    }

    #[test]
    fn a_knock_is_nothing_and_music_becomes_the_background() {
        let knock = [tone(1500, 0.001), tone(110, 0.3), tone(1500, 0.001)].concat();
        assert!(matches!(kinds(&Cutter::new(1).push(&knock, false)).as_str(), "" | "Sn"));
        let mut cutter = Cutter::new(1);
        cutter.push(&tone(30_000, 0.02), false);
        // Half a minute in, it's no longer taken for someone talking; a voice over it is.
        assert_eq!(kinds(&cutter.push(&tone(8_000, 0.02), false)), "");
        assert!(kinds(&cutter.push(&[tone(900, 0.25), tone(1500, 0.02)].concat(), false)).starts_with('S'));
    }

    #[test]
    fn any_microphone_comes_out_the_same() {
        for (rate, channels) in [(48_000u32, 2u16), (44_100, 1), (16_000, 1)] {
            let mut thinner = Thinner::new(rate, channels);
            let one: Vec<i16> = vec![1000; 480 * usize::from(channels)];
            let out: usize = (0..rate / 480).map(|_| thinner.push(&one)).inspect(|o| assert!(o.iter().all(|s| (*s - 1000).abs() <= 1))).map(|o| o.len()).sum();
            assert!((out as i64 - 16_000).abs() < 400, "{rate}: {out}");
        }
    }

    /// Real speech from a file: `EAR_WAV=x.wav cargo test -- --ignored --nocapture a_recording`
    #[test]
    #[ignore]
    fn a_recording() {
        let mut wav = hound::WavReader::open(std::env::var("EAR_WAV").unwrap()).unwrap();
        let sound: Vec<i16> = wav.samples::<i16>().map(|s| s.unwrap()).collect();
        let awake = std::env::var("EAR_AWAKE").is_ok();
        for news in Cutter::new(1).push(&sound, awake) {
            match news {
                News::Pause(id, _, s) => {
                    println!("pause {id} {} ms", s.len() / 16);
                    let mut out = hound::WavWriter::create(format!("{}.{id}.wav", std::env::var("EAR_WAV").unwrap()), wav.spec()).unwrap();
                    s.iter().for_each(|s| out.write_sample(*s).unwrap());
                }
                News::End(id, s, ..) => println!("end {id} {:?}", s.map(|s| s.len() / 16)),
                other => println!("{other:?}"),
            }
        }
    }
}
