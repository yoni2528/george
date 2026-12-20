//! Screen settling policy. Times include capture work so slow machines don't
//! stack every delay on top of an already expensive snapshot.
use serde::Serialize;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measures {
    pub captures: usize,
    pub native_frames: usize,
    pub capture_us: u64,
    pub jpeg_us: u64,
    pub settle_ms: u64,
    pub open_ms: u64,
    pub open_timeout: usize,
    pub rounds: usize,
    pub between_ms: u64,
    pub quiet_ms: u64,
    pub timeout_ms: u64,
    pub timeouts: usize,
    pub restarts: usize,
    pub trimmed_waits: usize,
    pub trimmed_wait_ms: u64,
    pub first_token_ms: u64,
    pub replies: usize,
    pub unchanged: usize,
    pub early_done: usize,
    /// Requests whose first round was asked before the user was known to have finished.
    pub ahead: usize,
    /// And how long before the request itself that was.
    pub ahead_ms: u64,
    /// Rounds asked with words alone, the picture having been sent while the user spoke.
    pub glanced: usize,
    /// Requests begun after an earlier start on them was called off, the user having gone on speaking.
    pub called_off: usize,
    pub jpeg_bytes: u64,
    pub legacy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut_verified_us: Option<u64>,
}

/// Points in time relative to the end of a reply, never cumulative sleeps.
pub const QUICK: &[u64] = &[45, 115, 235, 435];
pub const NAVIGATION: &[u64] = &[70, 150, 260, 420, 650, 950];

pub fn similar(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 12).take(9).count() <= 8
}

/// Alike but for a small part of it, a fiftieth: a clock, a caret, George's own bar.
/// A page scrolled or a window opened is far more than that.
pub fn close(a: &[u8], b: &[u8]) -> bool {
    let most = a.len() / 50;
    a.len() == b.len() && a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 12).take(most + 1).count() <= most
}

pub fn ready(navigation: bool, changed: bool, stable: bool) -> bool {
    changed && (!navigation || stable)
}

#[derive(Debug, PartialEq)]
pub enum Silence {
    Listen,
    Retry,
    Stop,
}

// A new session can safely repeat only the initial, completely unanswered
// picture. Any prior reply (including prose or a failed action) rules it out.
pub fn silence(ms: u64, partial: bool, rounds: usize, steps: usize, retried: bool) -> Silence {
    let initial = !partial && rounds == 1 && steps == 0 && !retried;
    let limit = if partial { 20_000 } else if initial { 6_000 } else { 12_000 };
    if ms < limit {
        Silence::Listen
    } else if initial {
        Silence::Retry
    } else {
        Silence::Stop
    }
}

#[derive(Default)]
pub struct PendingWait {
    count: usize,
    ms: u64,
}

impl PendingWait {
    pub fn push(&mut self, ms: u64) {
        self.count += 1;
        self.ms = self.ms.saturating_add(ms);
    }

    pub fn take(&mut self) -> u64 {
        std::mem::take(self).ms
    }

    pub fn finish(&mut self, metrics: &mut Measures) -> bool {
        metrics.trimmed_waits += self.count;
        metrics.trimmed_wait_ms += self.ms;
        self.take() > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_change_is_still_the_same_screen() {
        let screen = vec![100u8; 160 * 96];
        let mut bar = screen.clone();
        // George's own bar moving, a clock, a caret: a few hundred cells at most.
        bar[..300].fill(200);
        assert!(close(&screen, &bar));
        assert!(!similar(&screen, &bar));
        // A page scrolled, or a window opened over a part of it.
        let mut window = screen.clone();
        window[..2000].fill(200);
        assert!(!close(&screen, &window));
        assert!(!close(&screen, &screen[1..]));
    }

    #[test]
    fn a_silent_first_picture_can_be_retried_once_only_before_any_work() {
        use Silence::*;
        assert_eq!(silence(5999, false, 1, 0, false), Listen);
        assert_eq!(silence(6000, false, 1, 0, false), Retry);
        assert_eq!(silence(6000, false, 2, 0, true), Listen);
        assert_eq!(silence(12000, false, 2, 0, true), Stop);
        assert_eq!(silence(12000, false, 1, 1, false), Stop);
        assert_eq!(silence(12000, false, 2, 0, false), Stop);
        assert_eq!(silence(12000, true, 1, 0, false), Listen);
        assert_eq!(silence(20000, true, 1, 0, false), Stop);
    }

    #[test]
    fn pauses_between_actions_remain_and_only_the_tail_is_trimmed() {
        let mut waits = PendingWait::default();
        let mut metrics = Measures::default();
        waits.push(1500);
        assert_eq!(waits.take(), 1500);
        assert!(!waits.finish(&mut metrics));
        waits.push(800);
        waits.push(1000);
        assert!(waits.finish(&mut metrics));
        assert_eq!((metrics.trimmed_waits, metrics.trimmed_wait_ms), (2, 1800));
        assert_eq!(waits.take(), 0);
    }

    #[test]
    fn jitter_does_not_look_like_navigation() {
        let before = vec![0; 160 * 96];
        let mut now = before.clone();
        now[..8].fill(255);
        assert!(similar(&now, &before));
        now[100..130].fill(200);
        assert!(!similar(&now, &before));
        assert!(!ready(true, false, true));
        assert!(!ready(true, true, false));
        assert!(ready(true, true, true));
        assert!(ready(false, true, false));
    }
}
