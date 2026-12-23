//! What's on the screen, by name. An app tells a screen reader what it shows and where, in a
//! few hundredths of a second, so "go to BUGS-FIXING" can be pressed with no model and no
//! picture. It's pressed only when one thing clearly fits what was said: anything less is
//! left for the model, which sees the screen.

use serde::Deserialize;

/// Something on the screen that has a name.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Spot {
    pub role: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// It takes a press. Words that only say something don't.
    pub takes_press: bool,
}

impl Spot {
    pub fn is_tab(&self) -> bool {
        matches!(self.role.as_str(), "AXRadioButton" | "AXTab")
    }

    pub fn middle(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The same place on the screen: a link and the words in it.
    fn is_with(&self, other: &Spot) -> bool {
        let holds = |a: &Spot, b: &Spot| {
            let (x, y) = b.middle();
            x >= a.x && x <= a.x + a.w && y >= a.y && y <= a.y + a.h
        };
        holds(self, other) || holds(other, self)
    }
}

/// Where in the window it was said to be: "at the left", "at the top".
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct Side {
    #[serde(default)]
    pub left: bool,
    #[serde(default)]
    pub right: bool,
    #[serde(default)]
    pub top: bool,
    #[serde(default)]
    pub bottom: bool,
}

/// What an app adds to a name to say how the thing is doing: no part of what it's called.
const STATES: &[&str] = &[
    "running", "awaiting", "input", "unread", "message", "messages", "idle", "beta", "remote", "control", "cloud", "offline", "online", "selected", "new", "pinned", "muted",
    "שלא", "נקראו", "הודעה", "הודעות", "חדשות",
];

fn words(text: &str) -> Vec<String> {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\'' | '’' | '׳' | '"' | '״' | '`' => {}
            // A letter that's written another way at the end of a word.
            'ך' => plain.push('כ'),
            'ם' => plain.push('מ'),
            'ן' => plain.push('נ'),
            'ף' => plain.push('פ'),
            'ץ' => plain.push('צ'),
            c if c.is_alphanumeric() => plain.extend(c.to_lowercase()),
            _ => plain.push(' '),
        }
    }
    let all: Vec<String> = plain.split_whitespace().map(str::to_string).collect();
    // "ל-4321", "ל-Ping": the letter is "to", and no part of the name.
    let kept: Vec<String> = all.iter().filter(|w| !matches!(w.as_str(), "ל" | "ה" | "ב" | "ו" | "ש" | "מ")).cloned().collect();
    if kept.is_empty() { all } else { kept }
}

fn hebrew(text: &str) -> bool {
    text.chars().any(|c| ('א'..='ת').contains(&c))
}

fn latin(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_alphabetic())
}

/// How it sounds, less the vowels, which Hebrew leaves out: "באגס פיקסינג" and
/// "BUGS-FIXING" come to the same.
fn sound(words: &[String]) -> Vec<char> {
    let mut all = Vec::new();
    for word in words {
        let word = word.replace("ph", "f").replace("ck", "k").replace("sh", "s").replace("ch", "k").replace("th", "t");
        let mut one: Vec<char> = Vec::new();
        // A double letter is one sound; the same sound after a vowel is another.
        let mut last = ' ';
        for (i, c) in word.chars().enumerate() {
            let sounds: &str = match c {
                'ב' | 'b' | 'v' | 'w' => "b",
                'ו' if i == 0 && word.chars().count() > 1 => "b",
                'ג' | 'g' | 'j' => "g",
                'ד' | 'd' => "d",
                'ז' | 'ס' | 'צ' | 'ש' | 's' | 'z' => "s",
                'ח' | 'כ' | 'ק' | 'c' | 'k' | 'q' => "k",
                'ט' | 'ת' | 't' => "t",
                'ל' | 'l' => "l",
                'מ' | 'm' => "m",
                'נ' | 'n' => "n",
                'פ' | 'p' | 'f' => "p",
                'ר' | 'r' => "r",
                'x' => "ks",
                '0'..='9' => {
                    one.push(c);
                    last = c;
                    continue;
                }
                _ => "",
            };
            if sounds.is_empty() {
                last = ' ';
            }
            for s in sounds.chars() {
                if last != s {
                    one.push(s);
                }
                last = s;
            }
        }
        all.extend(one);
    }
    all
}

/// How many letters have to change for one to be the other, as a share of the longer.
fn apart(a: &[char], b: &[char]) -> f32 {
    let longer = a.len().max(b.len());
    if longer == 0 {
        return 1.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = before + usize::from(x != y);
            before = row[j + 1];
            row[j + 1] = changed.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()] as f32 / longer as f32
}

fn digits(words: &[String]) -> String {
    words.iter().flat_map(|w| w.chars()).filter(char::is_ascii_digit).collect()
}

/// A tab's title, without what Chrome adds to it.
pub fn title(name: &str) -> &str {
    [" - Part of group", " - Memory usage", " - Audio playing", " - High memory usage"].iter().fold(name, |n, added| n.split(added).next().unwrap_or(n))
}

/// How far a name is from what was said: 0 is that very name, and each word of the name that
/// wasn't said adds a little. None when it isn't it.
fn fit(said: &[String], name: &str) -> Option<f32> {
    let name = title(name);
    let all = words(name);
    // The end of a phone number, which an app may give a digit at a time.
    let number = digits(said);
    if number.len() >= 4 && said.iter().all(|w| w.chars().all(|c| c.is_ascii_digit())) {
        return digits(&all).contains(&number).then_some(0.0);
    }
    if all.is_empty() || all.len() > 14 {
        return None;
    }
    // What follows "Running" is about the thing, and isn't its name.
    let named = all.iter().skip(1).position(|w| matches!(w.as_str(), "running" | "awaiting" | "idle" | "unread")).map_or(all.len(), |i| i + 1);
    let state = |i: usize| all.get(i).is_some_and(|w| STATES.contains(&w.as_str()));
    // "3 unread messages": the count goes with them.
    let counted = |i: usize| all.get(i).is_some_and(|w| matches!(w.as_str(), "unread" | "message" | "messages" | "new" | "הודעה" | "הודעות"));
    let aside = |i: &usize| state(*i) || (all[*i].len() < 3 && all[*i].chars().all(|c| c.is_ascii_digit()) && counted(i + 1));
    // "Orders · Shopify" is two names.
    let mut at = 0;
    let names: Vec<(usize, usize)> = name.replace(" - ", "|").split(['|', '·', '•', '—', '–']).map(|part| { let from = at; at += words(part).len(); (from, at) }).collect();
    let said_joined: Vec<char> = said.concat().chars().collect();
    let said_text = said.concat();
    let said_sound = sound(said);
    let mut best: Option<f32> = None;
    for from in 0..all.len() {
        // Written as one word or as several, it's the same name.
        for to in from + 1..=all.len().min(from + said.len() + 2) {
            let part = &all[from..to];
            let part_text = part.concat();
            let part_joined: Vec<char> = part_text.chars().collect();
            // Another number is another thing, however alike the words are.
            if digits(said) != digits(part) {
                continue;
            }
            let written = apart(&said_joined, &part_joined);
            let longest = said_joined.len().max(part_joined.len());
            let written = (written == 0.0 && longest >= 2 || longest >= 5 && written <= 0.15 || longest >= 8 && written <= 0.2).then_some(written);
            // Told by sound only across two alphabets, and only when there's enough of it.
            let heard = if hebrew(&said_text) != hebrew(&part_text) || latin(&said_text) != latin(&part_text) {
                let part_sound = sound(part);
                let (far, longest) = (apart(&said_sound, &part_sound), said_sound.len().max(part_sound.len()));
                // Three sounds are enough only for the whole of a name.
                let whole = from == 0 && to == named || names.contains(&(from, to));
                (far == 0.0 && (said_sound.len() >= 4 || said_sound.len() == 3 && whole) || longest >= 5 && far <= 0.2).then_some(far)
            } else {
                None
            };
            let Some(far) = [written, heard].into_iter().flatten().min_by(f32::total_cmp) else { continue };
            let unsaid = (0..named).filter(|i| !(from..to).contains(i) && !aside(i)).count();
            // Half a name is taken only when what there is of it is right, and one word of a
            // long one isn't enough to go by.
            if unsaid > 3 || unsaid > 0 && (far > 0.1 || said_joined.len() < 3) || unsaid > 1 && said.len() == 1 {
                continue;
            }
            let cost = far + 0.04 * unsaid as f32;
            if best.is_none_or(|b| cost < b) {
                best = Some(cost);
            }
        }
    }
    best
}

/// What it was said to be called, with and without what Hebrew glues to the front of a word:
/// "ללקוחות" is "to customers", and "הדוח" is "the report".
fn readings(said: &str) -> Vec<Vec<String>> {
    let said = words(said);
    let mut all = vec![said.clone()];
    if let Some(first) = said.first() {
        for glued in ["ה", "ל", "לה", "ב"] {
            if let Some(rest) = first.strip_prefix(glued).filter(|r| r.chars().count() >= 2 && hebrew(r)) {
                let mut other = said.clone();
                other[0] = rest.to_string();
                all.push(other);
            }
        }
    }
    all
}

/// The one thing on the screen that was meant, if it's clear which.
pub fn meant<'a>(spots: &'a [Spot], said: &str, side: Side, window: (f64, f64, f64, f64)) -> Option<&'a Spot> {
    let readings = readings(said);
    if readings[0].is_empty() || readings[0].len() > 7 {
        return None;
    }
    let choose = |only: &dyn Fn(&Spot) -> bool| -> Option<&'a Spot> {
        let mut fits: Vec<(f32, &Spot)> = spots
            .iter()
            // The name of a group of tabs folds the group away.
            .filter(|s| only(s) && !s.name.contains(" group - "))
            .filter_map(|s| {
                let cost = readings.iter().enumerate().filter_map(|(i, r)| Some(fit(r, &s.name)? + if i == 0 { 0.0 } else { 0.01 })).min_by(f32::total_cmp)?;
                Some((cost, s))
            })
            .collect();
        fits.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h))));
        let (cost, best) = *fits.first()?;
        // That very name beats one that only has it in it; anything looser has to stand well clear.
        let clear = if cost <= 0.011 { 0.025 } else { 0.1 };
        let next = fits.iter().skip(1).find(|(_, s)| !s.is_with(best));
        next.is_none_or(|(other, _)| *other >= cost + clear).then_some(best)
    };
    let (x, y, w, h) = window;
    let there = |s: &Spot| {
        let (mx, my) = s.middle();
        (!side.left || mx < x + w / 2.0) && (!side.right || mx > x + w / 2.0) && (!side.top || my < y + h / 2.0) && (!side.bottom || my > y + h / 2.0)
    };
    let sided = side != Side::default();
    choose(&|s| s.takes_press).or_else(|| sided.then(|| choose(&|s| s.takes_press && there(s))).flatten())
}

/// As `meant`, for someone who's at one of these already: `open` are the tabs that are open.
/// Asked to go to a tab, it isn't the open one that's meant, and of two by one name it's the
/// other. With no other, nothing would happen, and it's for the model to say so.
pub fn meant_from<'a>(spots: &'a [Spot], open: &[usize], said: &str, side: Side, window: (f64, f64, f64, f64)) -> Option<&'a Spot> {
    let found = meant(spots, said, side, window);
    if found.is_some_and(|f| !open.iter().any(|i| std::ptr::eq(&spots[*i], f))) || open.is_empty() {
        return found;
    }
    let rest: Vec<Spot> = spots.iter().enumerate().filter(|(i, _)| !open.contains(i)).map(|(_, s)| s.clone()).collect();
    let other = meant(&rest, said, side, window).filter(|s| s.is_tab())?;
    let same = found.is_none_or(|f| title(&f.name) == title(&other.name));
    same.then(|| spots.iter().enumerate().find(|(i, s)| !open.contains(i) && *s == other).map(|(_, s)| s)).flatten()
}

/// What was asked for, as the window made it out.
#[derive(Clone, Debug, Deserialize)]
pub struct Asked {
    name: String,
    #[serde(default)]
    side: Side,
    /// It was said to be a tab.
    #[serde(default)]
    tab: bool,
    /// It's a place to go to, and not a button to press.
    #[serde(default)]
    go: bool,
}

#[cfg(test)]
pub fn would_press(asked: &str, spots: &[Spot], window: (f64, f64, f64, f64)) -> String {
    let asked: Asked = serde_json::from_str(asked).expect("not a request");
    let spots: Vec<Spot> = spots.iter().filter(|s| !asked.tab || s.is_tab()).cloned().collect();
    meant(&spots, &asked.name, asked.side, window).map_or("(left to the model)".into(), |s| s.name.clone())
}

/// For telling what this does from what the model would have done.
#[cfg(target_os = "macos")]
fn off() -> bool {
    std::env::var_os("GEORGE_NO_NAMES").is_some()
}

#[cfg(target_os = "macos")]
fn find(asked: &Asked) -> Result<(Spot, i32), String> {
    use crate::{act, local};
    if off() {
        return Err("turned off".into());
    }
    let mut front = local::names_in_front().ok_or("the app gives no names")?;
    if asked.tab {
        let open: Vec<bool> = (0..front.spots.len()).map(|i| front.open.contains(&i)).collect();
        let (spots, open): (Vec<Spot>, Vec<bool>) = front.spots.into_iter().zip(open).filter(|(s, _)| s.is_tab()).unzip();
        front.open = (0..open.len()).filter(|i| open[*i]).collect();
        front.spots = spots;
    }
    let spot = meant_from(&front.spots, &front.open, &asked.name, asked.side, front.window).ok_or("not clear what's meant")?.clone();
    if act::does_something_final(&spot.role, &spot.name) {
        return Err("that needs asking first".into());
    }
    if act::is_guarded(&front.address) {
        return Err("a page about access or money".into());
    }
    Ok((spot, front.pid))
}

/// Whether there's one thing on the screen by that name, or one tab.
#[tauri::command]
pub async fn named_there(asked: Asked) -> bool {
    #[cfg(target_os = "macos")]
    return tauri::async_runtime::spawn_blocking(move || {
        crate::pointer::controller_pointer_permission(false) && (find(&asked).is_ok() || (asked.tab || asked.go) && !off() && crate::act::tab_there(&asked.name))
    })
    .await
    .unwrap_or(false);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = asked;
        false
    }
}

/// Press it. An error means nothing was pressed, and it's for the model.
#[cfg(target_os = "macos")]
fn press(asked: &Asked) -> Result<String, String> {
    let began = std::time::Instant::now();
    let (spot, pid) = find(asked)?;
    let found = began.elapsed().as_millis();
    let (x, y) = spot.middle();
    // What's really at that place: another window may lie over it.
    let there = crate::recorder::element_at(x, y);
    if there.pid != pid || there.ours {
        return Err("something else is over it".into());
    }
    if crate::act::element_is_final(&there).is_some() {
        return Err("that needs asking first".into());
    }
    crate::local::press_at(x, y, false, 1)?;
    // How long, and never what: names on the screen are the user's own business.
    crate::note(&format!("names: found in {found} ms, pressed after {} ms", began.elapsed().as_millis()));
    Ok(format!("Pressed {}", short(&spot.name)))
}

#[tauri::command]
pub async fn named_press(asked: Asked) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    return tauri::async_runtime::spawn_blocking(move || {
        if !crate::pointer::controller_pointer_permission(false) {
            return Err("George needs the Accessibility permission to do that. Settings → Shortcuts.".to_string());
        }
        match press(&asked) {
            // One that's open in a browser behind this window.
            Err(_) if asked.tab || asked.go => crate::act::go_to_tab(&asked.name).map(|title| format!("Opened the tab {}", short(&title))),
            done => done,
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = asked;
        Err("not here".into())
    }
}

/// A name for the bar: no longer than is read at a glance.
#[cfg(target_os = "macos")]
fn short(name: &str) -> String {
    let name = crate::act::clean(name);
    if name.chars().count() > 40 { format!("{}…", name.chars().take(38).collect::<String>().trim_end()) } else { name }
}

/// Someone is talking to George, or about to: the app in front is asked to have its names
/// ready. Some build that list only once asked, and take a couple of seconds over it.
#[tauri::command]
pub fn names_ready() {
    #[cfg(target_os = "macos")]
    std::thread::spawn(crate::local::ask_for_names);
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f64, f64, f64, f64) = (0.0, 0.0, 1500.0, 900.0);

    /// Links one under the other at the left, as a list of chats is.
    fn list(names: &[&str]) -> Vec<Spot> {
        names.iter().enumerate().map(|(i, name)| Spot { role: "AXLink".into(), name: name.to_string(), x: 8.0, y: 100.0 + 34.0 * i as f64, w: 248.0, h: 32.0, takes_press: true }).collect()
    }

    fn picked(spots: &[Spot], said: &str) -> String {
        meant(spots, said, Side::default(), WINDOW).map(|s| s.name.clone()).unwrap_or_default()
    }

    const CHATS: &[&str] = &[
        "New", "Search", "Projects Beta", "Your library", "Scheduled", "Plugins", "Claude", "Code", "photo-album-manager 2 Running", "photo-album-manager 2 (fork)", "משחק Tower Defense לילדים",
        "מצגת לכיתה ו", "TEAM-AUTOMATION", "MAIN-LINE Awaiting input", "ייבוא קבצים מהמחשב הישן", "BUGS-FIXING Awaiting input", "MSNGR-VIDEOS Running", "סיכום פגישות 2025", "HANG-OUT",
        "Facebook Running garden-planner", "חיבור ל-Line Cloud",
    ];

    #[test]
    fn a_name_in_english_is_found_by_how_it_sounds_in_hebrew() {
        let spots = list(CHATS);
        for (said, name) in [
            ("לבאגס פיקסינג", "BUGS-FIXING Awaiting input"),
            ("לבאג פיקסינג", "BUGS-FIXING Awaiting input"),
            ("למיינליין", "MAIN-LINE Awaiting input"),
            ("למיין ליין", "MAIN-LINE Awaiting input"),
            ("להאנג אאוט", "HANG-OUT"),
            ("להאנגאוט", "HANG-OUT"),
            ("למסנג'ר וידאו", "MSNGR-VIDEOS Running"),
            ("לסיכום פגישות 2025", "סיכום פגישות 2025"),
            ("לסיכום פגישות", "סיכום פגישות 2025"),
            ("לפוטו אלבום מנג'ר 2", "photo-album-manager 2 Running"),
            ("HANG-OUT", "HANG-OUT"),
        ] {
            assert_eq!(picked(&spots, said), name, "{said}");
        }
    }

    #[test]
    fn what_isnt_clear_is_left_alone() {
        let spots = list(CHATS);
        for said in ["לפוטו אלבום", "לפוטו אלבום מנג'ר", "לסיכום", "לפוטו אלבום מנג'ר 3", "לדוח", "לסקירה", "לליין", "לוואטסאפ", "לזה", "", "לשיחה עם דנה על הקמפיין של חנוכה מאתמול בערב"] {
            assert_eq!(picked(&spots, said), "", "{said}");
        }
        // Two by the same name, in two places; and one place that only says it.
        assert_eq!(picked(&list(&["לקוחות", "דוחות", "לקוחות"]), "ללקוחות"), "");
        let mut words = list(&["לקוחות"]);
        words[0].takes_press = false;
        assert_eq!(picked(&words, "ללקוחות"), "");
    }

    #[test]
    fn hebrew_names_with_and_without_what_is_glued_to_them() {
        let spots = list(&["סקירה", "לקוחות", "פרופילים", "רשימות", "אנשי קשר", "החלפת חנות", "לידים", "קמפיינים", "דוחות"]);
        for (said, name) in [("ללקוחות", "לקוחות"), ("לאנשי קשר", "אנשי קשר"), ("הדוחות", "דוחות"), ("ללידים", "לידים"), ("לידים", "לידים"), ("לסקירה", "סקירה"), ("להחלפת חנות", "החלפת חנות"), ("לקמפיינים", "קמפיינים")] {
            assert_eq!(picked(&spots, said), name, "{said}");
        }
    }

    #[test]
    fn a_link_and_its_words_are_one_place_and_a_side_tells_two_apart() {
        let mut spots = list(&["לקוחות"]);
        spots.push(Spot { role: "AXButton".into(), name: "לקוחות".into(), x: 20.0, y: 105.0, w: 60.0, h: 20.0, takes_press: true });
        assert_eq!(picked(&spots, "ללקוחות"), "לקוחות");
        spots.push(Spot { role: "AXLink".into(), name: "לקוחות".into(), x: 1300.0, y: 105.0, w: 60.0, h: 20.0, takes_press: true });
        assert_eq!(picked(&spots, "ללקוחות"), "");
        let right = meant(&spots, "ללקוחות", Side { right: true, ..Side::default() }, WINDOW).unwrap();
        assert_eq!(right.x, 1300.0);
    }

    #[test]
    fn a_tab_is_known_by_its_title_and_not_by_what_chrome_adds() {
        let mut spots = list(&["ring.ai - Part of group ✅HANG-OUT group", "דשבורד | פלאשי - Part of group ✅HANG-OUT group", "Orders · Shopify", "Meta Business Suite", "(1) Feed | LinkedIn"]);
        for (said, name) in [("לרינג ai", 0), ("לפלאשי", 1), ("לדשבורד", 1), ("לשופיפיי", 2), ("למטא ביזנס סוויט", 3)] {
            assert_eq!(picked(&spots, said), spots[name].name, "{said}");
        }
        spots.push(Spot { name: "✅HANG-OUT group - Opened".into(), ..spots[0].clone() });
        for said in ["להאנג אאוט", "לדשבורד לרינג ai", "לפיד"] {
            assert_eq!(picked(&spots, said), "", "{said}");
        }
    }

    #[test]
    fn someone_at_a_tab_means_the_other_one_by_that_name() {
        let mut spots = list(&["ring.ai - Part of group HANG-OUT", "Orders · Shopify", "ring.ai", "ring.ai Dashboard"]);
        for (i, s) in spots.iter_mut().enumerate() {
            (s.role, s.x, s.y) = ("AXRadioButton".into(), 100.0 + 200.0 * i as f64, 10.0);
        }
        let from = |spots: &[Spot], open: &[usize], said: &str| meant_from(spots, open, said, Side::default(), WINDOW).map(|s| s.x);
        assert_eq!(from(&spots, &[], "לרינגי"), None);
        assert_eq!(from(&spots, &[0], "לרינגי"), Some(500.0));
        assert_eq!(from(&spots, &[2], "לרינגי"), Some(100.0));
        assert_eq!(from(&spots, &[1], "לרינגי"), None);
        assert_eq!(from(&spots, &[0], "לשופיפיי"), Some(300.0));
        // Already there, and nowhere else by that name; and something on the page isn't a tab.
        assert_eq!(from(&spots, &[1], "לשופיפיי"), None);
        spots[2].role = "AXLink".into();
        assert_eq!(from(&spots, &[0], "לרינגי"), None);
    }

    #[test]
    fn a_phone_number_is_known_by_its_end() {
        let spots = list(&["+ 9 7 2,5 0,0 0 0,8 7 6 5", "+ 9 7 2,5 0,0 0 0,4 3 2 1, 1 unread message", "+972 50-000-5678"]);
        assert_eq!(picked(&spots, "ל-4321"), "+ 9 7 2,5 0,0 0 0,4 3 2 1, 1 unread message");
        assert_eq!(picked(&spots, "5678"), "+972 50-000-5678");
        assert_eq!(picked(&spots, "9999"), "");
    }
}
