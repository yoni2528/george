//! A saved shortcut contains destinations only. Never interpret model text,
//! a shell script, arbitrary keystrokes or screen coordinates as a routine.
use crate::{act, local};

const APPS: &[&str] = &[
    "Calculator",
    "Notes",
    "Calendar",
    "Reminders",
    "Mail",
    "Messages",
    "Music",
    "Preview",
    "Photos",
    "TextEdit",
    "Finder",
    "Safari",
    "Google Chrome",
    "Firefox",
    "Brave Browser",
    "Microsoft Edge",
    "Arc",
    "Slack",
    "WhatsApp",
    "Spotify",
    "Telegram",
    "Obsidian",
    "Visual Studio Code",
    "ChatGPT",
    "Claude",
];

pub fn allowed(target: &str) -> bool {
    APPS.contains(&target) || website(target)
}

// Only known navigation destinations. Reject credentials, queries, fragments,
// arbitrary GET actions, deep links and authentication flows.
pub fn website(target: &str) -> bool {
    let Some(path) = target.strip_prefix("https://") else { return false };
    if act::is_guarded(target) {
        return false;
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    if matches!(
        path,
        "www.youtube.com"
            | "github.com"
            | "www.google.com"
            | "drive.google.com"
            | "mail.google.com"
            | "calendar.google.com"
            | "www.linkedin.com"
            | "www.instagram.com"
            | "www.facebook.com"
            | "admin.shopify.com"
    ) {
        return true;
    }
    let Some(store) = path.strip_prefix("admin.shopify.com/store/") else { return false };
    let (slug, section) = store.split_once('/').unwrap_or((store, ""));
    !slug.is_empty()
        && slug.len() <= 64
        && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && matches!(section, "" | "orders" | "products" | "customers" | "analytics" | "discounts")
}

/// Exact app name only. Do not fall through to fuzzy tab matching.
pub fn open(target: &str) -> Result<(), String> {
    if website(target) {
        if !crate::sys::open(target) {
            return Err("Couldn't open this website.".into());
        }
    } else if !APPS.contains(&target) || !local::open_exact(target) {
        return Err("Couldn't open this app.".into());
    }
    Ok(())
}

// Some localized app names are prefixed with an invisible direction mark.
pub fn app_name(name: &str) -> &str {
    name.trim_matches(['\u{200e}', '\u{200f}'])
}

pub fn visible(target: &str) -> bool {
    if website(target) {
        local::front_address().trim_end_matches('/') == target.trim_end_matches('/')
    } else {
        app_name(&local::front_app()) == target && local::front_window_centre().is_some()
    }
}

#[derive(Default)]
pub struct Trail {
    opens: Vec<String>,
    // A click can teach a destination. Never replay the click itself.
    from: Option<String>,
    invalid: bool,
}

impl Trail {
    pub fn open(&mut self, name: &str) {
        if !allowed(name) || self.from.is_some() || self.opens.len() >= 5 {
            self.invalid = true;
        } else {
            self.opens.push(name.into());
        }
    }

    pub fn follow(&mut self, before: &str) {
        self.from.get_or_insert_with(|| before.to_owned());
    }

    pub fn cancel(&mut self) {
        self.invalid = true;
    }

    pub fn finish(mut self, address: &str) -> Option<Vec<String>> {
        if self.invalid || act::is_guarded(address) {
            return None;
        }
        if let Some(before) = self.from {
            if before == address || !website(address) {
                return None;
            }
            // Save the direct route, not the incidental pages on the way.
            self.opens = vec![address.to_string()];
        }
        (!self.opens.is_empty()).then_some(self.opens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_are_navigation_only() {
        for target in [
            "Terminal",
            "file:///etc",
            "open Notes",
            "https://github.com/x",
            "https://github.com@evil.com",
            "https://github.com/?token=x",
            "https://admin.shopify.com/store/demo/billing",
            "https://admin.shopify.com/store/../orders",
            "https://admin.shopify.com/store/demo/orders/delete",
        ] {
            assert!(!allowed(target), "{target}");
        }
        let mut trail = Trail::default();
        trail.open("Notes");
        trail.open("Calculator");
        assert_eq!(trail.finish("").unwrap(), ["Notes", "Calculator"]);
        let orders = "https://admin.shopify.com/store/example/orders";
        let mut trail = Trail::default();
        trail.follow("https://admin.shopify.com");
        assert_eq!(trail.finish(orders).unwrap(), [orders]);
        let mut unsafe_path = Trail::default();
        unsafe_path.open("Notes");
        unsafe_path.cancel();
        assert!(unsafe_path.finish(orders).is_none());
        let mut unchanged = Trail::default();
        unchanged.follow(orders);
        assert!(unchanged.finish(orders).is_none());
    }
}
