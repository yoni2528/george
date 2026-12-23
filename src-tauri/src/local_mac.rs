//! The macOS side of `local.rs`: the keyboard, the mouse, and what's in front, through
//! CoreGraphics and the accessibility layer.

use std::ffi::c_void;
use std::process::{Command, Stdio};
use std::ptr::null;

use super::{Focus, FrontContext};
use crate::detect::home_dir;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> Point;
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, point: Point, button: u32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *const c_void);
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(value: *const c_void);
}

/// Which key types each character on this keyboard. The codes below are the keys of a
/// US keyboard by position; on a French one the key in A's place types Q, and "select
/// all" pressed there would quit the app.
static LAYOUT: std::sync::OnceLock<std::collections::HashMap<char, u16>> = std::sync::OnceLock::new();

/// Read the keyboard's layout, once, on the main thread, where macOS insists on it.
/// The Latin one behind it, for a keyboard set to Hebrew and the like: that's what
/// macOS itself goes by for shortcuts.
pub fn learn_layout() {
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CfRef;
        fn TISGetInputSourceProperty(source: CfRef, key: CfRef) -> CfRef;
        static kTISPropertyUnicodeKeyLayoutData: CfRef;
        fn CFDataGetBytePtr(data: CfRef) -> *const u8;
        fn LMGetKbdType() -> u8;
        #[allow(clippy::too_many_arguments)]
        fn UCKeyTranslate(layout: *const u8, key: u16, action: u16, modifiers: u32, keyboard: u32, options: u32, dead: *mut u32, max: usize, length: *mut usize, out: *mut u16) -> i32;
    }
    let mut keys = std::collections::HashMap::new();
    unsafe {
        let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
        if source.is_null() {
            return;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        if !data.is_null() {
            let layout = CFDataGetBytePtr(data);
            for key in 0..51u16 {
                let (mut dead, mut length, mut typed) = (0u32, 0usize, [0u16; 4]);
                // Pressed, with no modifiers, and no waiting for a second key after an accent.
                let status = UCKeyTranslate(layout, key, 0, 0, LMGetKbdType() as u32, 1, &mut dead, typed.len(), &mut length, typed.as_mut_ptr());
                if status == 0 && length == 1 {
                    if let Some(c) = char::from_u32(typed[0] as u32).filter(|c| !c.is_control() && *c != ' ') {
                        keys.entry(c).or_insert(key);
                    }
                }
            }
        }
        CFRelease(source);
    }
    let _ = LAYOUT.set(keys);
}

/// The key that types this letter on the user's keyboard.
pub fn key_typing(letter: char) -> Option<u16> {
    LAYOUT.get()?.get(&letter).copied()
}

/// The modifier keys, by the flag each sets.
const MODIFIERS: [(u64, u16); 4] = [(0x4_0000, 59), (0x8_0000, 58), (0x2_0000, 56), (0x10_0000, 55)];

/// What a hand does for a key with modifiers: the key code, whether it goes down, and the
/// flags held from then on. Every modifier comes up again. Left held, as far as macOS
/// knows, it would turn the next letters typed into shortcuts, and clicks into ⌘-clicks.
fn strokes(flags: u64, key: u16) -> Vec<(u16, bool, u64)> {
    let held: Vec<_> = MODIFIERS.iter().filter(|(flag, _)| flags & flag != 0).collect();
    let mut now = 0;
    let mut all = Vec::new();
    for (flag, code) in &held {
        now |= flag;
        all.push((*code, true, now));
    }
    all.extend([(key, true, flags), (key, false, flags)]);
    for (flag, code) in held.iter().rev() {
        now &= !flag;
        all.push((*code, false, now));
    }
    all
}

/// Press a key, with the modifiers in `flags` held.
pub fn press(flags: u64, key: u16) -> Result<(), String> {
    for (code, down, flags) in strokes(flags, key) {
        unsafe {
            let event = CGEventCreateKeyboardEvent(null(), code, down);
            if event.is_null() {
                return Err("Couldn't press the key.".into());
            }
            CGEventSetFlags(event, flags);
            CGEventPost(0, event);
            CFRelease(event);
        }
    }
    Ok(())
}

/// Click where the pointer is. `count` 2 makes it a double click the app recognises.
pub fn click_here(right: bool, count: i64) -> Result<(), String> {
    /// kCGMouseEventClickState: which click of a run this is.
    const CLICK_STATE: u32 = 1;
    let (down, up, button) = if right { (3, 4, 1) } else { (1, 2, 0) };
    unsafe {
        let at = CGEventCreate(null());
        if at.is_null() {
            return Err("Couldn't read where the pointer is.".into());
        }
        let point = CGEventGetLocation(at);
        CFRelease(at);
        for click in 1..=count {
            for kind in [down, up] {
                let event = CGEventCreateMouseEvent(null(), kind, point, button);
                if event.is_null() {
                    return Err("Couldn't click.".into());
                }
                CGEventSetIntegerValueField(event, CLICK_STATE, click);
                CGEventSetFlags(event, 0);
                CGEventPost(0, event);
                CFRelease(event);
            }
        }
    }
    Ok(())
}

/// One mouse event at a point. `count` tells the app which click of a run it is.
fn mouse(kind: u32, at: Point, button: u32, count: i64) -> Result<(), String> {
    unsafe {
        let event = CGEventCreateMouseEvent(null(), kind, at, button);
        if event.is_null() {
            return Err("Couldn't use the mouse.".into());
        }
        if count > 0 {
            CGEventSetIntegerValueField(event, 1, count);
        }
        // Not a ⌘-click, whatever was pressed last.
        CGEventSetFlags(event, 0);
        CGEventPost(0, event);
        CFRelease(event);
    }
    // Apps that watch for hovering need a moment to notice the pointer.
    std::thread::sleep(std::time::Duration::from_millis(20));
    Ok(())
}

const MOVED: u32 = 5;

pub fn move_to(x: f64, y: f64) -> Result<(), String> {
    mouse(MOVED, Point { x, y }, 0, 0)
}

/// Click at a point, and leave the pointer there.
pub fn press_at(x: f64, y: f64, right: bool, count: i64) -> Result<(), String> {
    let (down, up, button) = if right { (3, 4, 1) } else { (1, 2, 0) };
    move_to(x, y)?;
    if let Ok(mut last) = PRESSED.lock() {
        *last = Some((x, y));
    }
    for click in 1..=count {
        mouse(down, Point { x, y }, button, click)?;
        mouse(up, Point { x, y }, button, click)?;
    }
    Ok(())
}

/// Where George last pressed, and left the pointer.
static PRESSED: std::sync::Mutex<Option<(f64, f64)>> = std::sync::Mutex::new(None);

/// A scroll moves what's under the pointer. If that's still where George pressed, a chat in
/// a list at the side as a rule, the list would move and not what was opened from it: then
/// the pointer goes to the middle of the window first. Where the user put it, it stays.
/// Not on the way down in an app whose chats open at their end: there's nothing below it,
/// so it's the list that's meant.
pub fn off_the_last_press(down: bool) {
    let at = unsafe {
        let event = CGEventCreate(null());
        if event.is_null() {
            return;
        }
        let at = CGEventGetLocation(event);
        CFRelease(event);
        at
    };
    let there = PRESSED.lock().ok().and_then(|mut p| p.take()).is_some_and(|(x, y)| (x - at.x).abs() < 3.0 && (y - at.y).abs() < 3.0);
    if !there || down && crate::act::opens_at_its_end(&focus().bundle) {
        return;
    }
    if let Some((x, y)) = front_window_centre() {
        let _ = move_to(x, y);
        // The app has to see where it is before the wheel turns.
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}

pub fn drag(from: (f64, f64), to: (f64, f64)) -> Result<(), String> {
    const STEPS: i32 = 14;
    move_to(from.0, from.1)?;
    mouse(1, Point { x: from.0, y: from.1 }, 0, 1)?;
    for i in 1..=STEPS {
        let part = i as f64 / STEPS as f64;
        mouse(6, Point { x: from.0 + (to.0 - from.0) * part, y: from.1 + (to.1 - from.1) * part }, 0, 1)?;
    }
    mouse(2, Point { x: to.0, y: to.1 }, 0, 1)
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}

/// Whether the keyboard is in a password field.
pub fn typing_is_secret() -> bool {
    unsafe { IsSecureEventInputEnabled() }
}

/// What the front window says it shows: a page's address in a browser, the folder it's in
/// for a terminal. Empty if it doesn't say.
pub fn front_document() -> String {
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return String::new();
        }
        let mut document = String::new();
        if let Some(app) = ax_value(system, "AXFocusedApplication") {
            if let Some(window) = ax_value(app, "AXFocusedWindow") {
                document = ax_text(window, "AXDocument");
                CFRelease(window);
            }
            CFRelease(app);
        }
        CFRelease(system);
        document
    }
}

/// The address of the page in the front window, when it's a browser's. Empty otherwise.
pub fn front_address() -> String {
    let address = front_document();
    if address.starts_with("http") { address } else { String::new() }
}

/// Whatever has the keyboard, kept so that it can be told from what has it later. Two
/// windows of one app answer to the same names; this tells them apart.
pub struct Holder(CfRef);
// It's only compared and let go of, which any thread may do.
unsafe impl Send for Holder {}
impl Drop for Holder {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
impl PartialEq for Holder {
    fn eq(&self, other: &Self) -> bool {
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            fn CFEqual(a: CfRef, b: CfRef) -> u8;
        }
        unsafe { CFEqual(self.0, other.0) != 0 }
    }
}

#[cfg(test)]
impl Holder {
    /// The text in it, as a screen reader would get it.
    pub fn text(&self) -> String {
        unsafe { ax_text(self.0, "AXValue") }
    }
}

pub fn holder() -> Option<Holder> {
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return None;
        }
        let element = ax_value(system, "AXFocusedUIElement");
        CFRelease(system);
        element.map(Holder)
    }
}

/// The middle of the window with the keyboard, in points.
pub fn front_window_centre() -> Option<(f64, f64)> {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXValueGetValue(value: CfRef, kind: u32, out: *mut c_void) -> bool;
    }
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return None;
        }
        let mut middle = None;
        // Asked for "the app with the keyboard", some give no window however long they've
        // been on the screen: Claude and Spotify kept every open waiting its full 1.2 s.
        // Asked by their number they do.
        let asked = ax_value(system, "AXFocusedApplication").and_then(|app| {
            let window = ax_value(app, "AXFocusedWindow");
            CFRelease(app);
            window
        });
        let by_number = || {
            let app = AXUIElementCreateApplication(front_pid()?);
            if app.is_null() {
                return None;
            }
            let window = ax_value(app, "AXFocusedWindow").or_else(|| ax_value(app, "AXMainWindow"));
            CFRelease(app);
            window
        };
        if let Some(window) = asked.or_else(by_number) {
            let pair = |name: &str, kind: u32| {
                let value = ax_value(window, name)?;
                let mut pair = Point { x: 0.0, y: 0.0 };
                let read = AXValueGetValue(value, kind, &mut pair as *mut Point as *mut c_void);
                CFRelease(value);
                read.then_some(pair)
            };
            if let (Some(at), Some(size)) = (pair("AXPosition", 1), pair("AXSize", 2)) {
                middle = Some((at.x + size.x / 2.0, at.y + size.y / 2.0));
            }
            CFRelease(window);
        }
        CFRelease(system);
        middle
    }
}

/// The number of the app in front.
fn front_pid() -> Option<i32> {
    unsafe {
        let workspace: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
        let front: *mut objc2::runtime::AnyObject = objc2::msg_send![workspace, frontmostApplication];
        if front.is_null() {
            return None;
        }
        let pid: i32 = objc2::msg_send![front, processIdentifier];
        (pid > 0).then_some(pid)
    }
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementGetPid(element: CfRef, pid: *mut i32) -> i32;
}

pub fn focus() -> Focus {
    let mut found = Focus::default();
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return found;
        }
        if let Some(app) = ax_value(system, "AXFocusedApplication") {
            let mut pid = 0;
            AXUIElementGetPid(app, &mut pid);
            let running: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid];
            if !running.is_null() {
                let id: *mut objc2::runtime::AnyObject = objc2::msg_send![running, bundleIdentifier];
                if !id.is_null() {
                    let text: *const std::ffi::c_char = objc2::msg_send![id, UTF8String];
                    if !text.is_null() {
                        found.bundle = std::ffi::CStr::from_ptr(text).to_string_lossy().to_lowercase();
                    }
                }
            }
            CFRelease(app);
        }
        if let Some(element) = ax_value(system, "AXFocusedUIElement") {
            found.role = ax_text(element, "AXRole");
            let names = ["AXTitle", "AXDescription", "AXPlaceholderValue", "AXSubrole", "AXIdentifier"].map(|n| ax_text(element, n));
            found.names = names.iter().filter(|n| !n.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            CFRelease(element);
        }
        CFRelease(system);
    }
    found
}

/// The app in front: its name as shown in the menu bar. Empty if there's none.
pub fn front_app() -> String {
    unsafe {
        let workspace: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
        let front: *mut objc2::runtime::AnyObject = objc2::msg_send![workspace, frontmostApplication];
        if front.is_null() {
            return String::new();
        }
        let name: *mut objc2::runtime::AnyObject = objc2::msg_send![front, localizedName];
        if name.is_null() {
            return String::new();
        }
        let text: *const std::ffi::c_char = objc2::msg_send![name, UTF8String];
        if text.is_null() {
            return String::new();
        }
        std::ffi::CStr::from_ptr(text).to_string_lossy().into_owned()
    }
}

type CfRef = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateSystemWide() -> CfRef;
    fn AXUIElementCreateApplication(pid: i32) -> CfRef;
    fn AXUIElementCopyAttributeValue(element: CfRef, attribute: CfRef, value: *mut CfRef) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(alloc: CfRef, text: *const std::ffi::c_char, encoding: u32) -> CfRef;
    fn CFStringGetTypeID() -> usize;
    fn CFGetTypeID(value: CfRef) -> usize;
    fn CFStringGetLength(text: CfRef) -> isize;
    fn CFStringGetCString(text: CfRef, buffer: *mut std::ffi::c_char, size: isize, encoding: u32) -> bool;
}
const UTF8: u32 = 0x0800_0100;

/// One attribute of an accessibility element. The caller releases what it gets.
unsafe fn ax_value(element: CfRef, name: &str) -> Option<CfRef> {
    let c = std::ffi::CString::new(name).ok()?;
    let attribute = CFStringCreateWithCString(null(), c.as_ptr(), UTF8);
    if attribute.is_null() {
        return None;
    }
    let mut value: CfRef = null();
    let status = AXUIElementCopyAttributeValue(element, attribute, &mut value);
    CFRelease(attribute);
    (status == 0 && !value.is_null()).then_some(value)
}

/// An attribute that's text, as a string; released here. Empty for anything else.
unsafe fn ax_text(element: CfRef, name: &str) -> String {
    let Some(value) = ax_value(element, name) else { return String::new() };
    let mut out = String::new();
    if CFGetTypeID(value) == CFStringGetTypeID() {
        // Room for the longest a string of this length can be in UTF-8.
        let size = CFStringGetLength(value) * 4 + 1;
        let mut buffer = vec![0 as std::ffi::c_char; size as usize];
        if CFStringGetCString(value, buffer.as_mut_ptr(), size, UTF8) {
            out = std::ffi::CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned();
        }
    }
    CFRelease(value);
    out
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCopyMultipleAttributeValues(element: CfRef, names: CfRef, options: u32, values: *mut CfRef) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CfRef, seconds: f32) -> i32;
    fn AXUIElementSetAttributeValue(element: CfRef, name: CfRef, value: CfRef) -> i32;
    fn AXUIElementPerformAction(element: CfRef, action: CfRef) -> i32;
    fn AXValueGetTypeID() -> usize;
    #[link_name = "AXValueGetValue"]
    fn ax_pair(value: CfRef, kind: u32, out: *mut c_void) -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayCreate(alloc: CfRef, values: *const CfRef, count: isize, callbacks: *const c_void) -> CfRef;
    fn CFArrayGetCount(array: CfRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CfRef, index: isize) -> CfRef;
    fn CFArrayGetTypeID() -> usize;
    fn CFRetain(value: CfRef) -> CfRef;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(value: CfRef) -> bool;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(value: CfRef, kind: isize, out: *mut c_void) -> bool;
    static kCFTypeArrayCallBacks: c_void;
    static kCFBooleanTrue: CfRef;
    static kCFBooleanFalse: CfRef;
}

/// Released when it's let go of.
struct Held(CfRef);
impl Drop for Held {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

unsafe fn cf_name(name: &str) -> Option<Held> {
    let c = std::ffi::CString::new(name).ok()?;
    let made = CFStringCreateWithCString(null(), c.as_ptr(), UTF8);
    (!made.is_null()).then_some(Held(made))
}

/// Text that's borrowed, as a string. None for anything else, or for more than a name.
unsafe fn cf_text(value: CfRef) -> Option<String> {
    const LONGEST: isize = 160;
    if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() || !(1..=LONGEST).contains(&CFStringGetLength(value)) {
        return None;
    }
    let mut buffer = [0 as std::ffi::c_char; LONGEST as usize * 4 + 1];
    CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as isize, UTF8).then(|| std::ffi::CStr::from_ptr(buffer.as_ptr()).to_string_lossy().trim().to_string()).filter(|t| !t.is_empty())
}

/// The window in front, by what it says is in it.
pub struct Front {
    pub pid: i32,
    /// The page's address, when it's a browser's.
    pub address: String,
    pub window: (f64, f64, f64, f64),
    pub spots: Vec<crate::names::Spot>,
    /// Which of them are tabs that are open.
    pub open: Vec<usize>,
}

/// The app's window with the keyboard, or its main one.
unsafe fn window_by_number(pid: i32) -> Option<Held> {
    let app = AXUIElementCreateApplication(pid);
    if app.is_null() {
        return None;
    }
    let app = Held(app);
    AXUIElementSetMessagingTimeout(app.0, 0.5);
    ax_value(app.0, "AXFocusedWindow").or_else(|| ax_value(app.0, "AXMainWindow")).map(Held)
}

/// Everything in a window that has a name and is on the screen. `into_pages` goes into web
/// pages too. None if there's more of it than there's time for: with only some of the names,
/// nobody can say there's just one that fits.
unsafe fn walk(window: &Held, into_pages: bool, mut each: impl FnMut(CfRef, crate::names::Spot)) -> Option<(f64, f64, f64, f64)> {
    const MOST: usize = 9_000;
    const TIME: std::time::Duration = std::time::Duration::from_millis(300);
    let began = std::time::Instant::now();
    let names: Vec<Held> = ["AXRole", "AXTitle", "AXDescription", "AXValue", "AXChildren", "AXPosition", "AXSize"].iter().filter_map(|n| cf_name(n)).collect();
    let refs: Vec<CfRef> = names.iter().map(|n| n.0).collect();
    let wanted = Held(CFArrayCreate(null(), refs.as_ptr(), refs.len() as isize, &raw const kCFTypeArrayCallBacks));
    let mut frame: Option<(f64, f64, f64, f64)> = None;
    let mut left = std::collections::VecDeque::from([Held(CFRetain(window.0))]);
    let mut seen = 0;
    while let Some(element) = left.pop_front() {
        seen += 1;
        if seen > MOST || began.elapsed() > TIME {
            return None;
        }
        let mut values: CfRef = null();
        if AXUIElementCopyMultipleAttributeValues(element.0, wanted.0, 0, &mut values) != 0 || values.is_null() {
            continue;
        }
        let values = Held(values);
        let value = |i: isize| if i < CFArrayGetCount(values.0) { CFArrayGetValueAtIndex(values.0, i) } else { null() };
        let pair = |i: isize, kind: u32| {
            let v = value(i);
            let mut pair = Point { x: 0.0, y: 0.0 };
            (!v.is_null() && CFGetTypeID(v) == AXValueGetTypeID() && ax_pair(v, kind, &mut pair as *mut Point as *mut c_void)).then_some(pair)
        };
        let role = cf_text(value(0)).unwrap_or_default();
        if let (Some(at), Some(size)) = (pair(5, 1), pair(6, 2)) {
            let place = (at.x, at.y, size.x, size.y);
            let (wx, wy, ww, wh) = *frame.get_or_insert(place);
            let (mx, my) = (at.x + size.x / 2.0, at.y + size.y / 2.0);
            // Scrolled out of sight, it has no height, or is past the edge.
            if seen > 1 && size.x >= 6.0 && size.y >= 6.0 && mx > wx && mx < wx + ww && my > wy && my < wy + wh {
                // What's typed into a field isn't what the field is called.
                let holds_text = matches!(role.as_str(), "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSecureTextField" | "AXSearchField");
                let name = cf_text(value(1)).or_else(|| cf_text(value(2))).or_else(|| cf_text(value(3)).filter(|_| !holds_text));
                if let Some(name) = name {
                    let takes_press = holds_text || matches!(role.as_str(), "AXButton" | "AXLink" | "AXRadioButton" | "AXCheckBox" | "AXMenuItem" | "AXMenuButton" | "AXPopUpButton" | "AXTab" | "AXCell" | "AXRow" | "AXDisclosureTriangle");
                    each(element.0, crate::names::Spot { role: role.clone(), name, x: at.x, y: at.y, w: size.x, h: size.y, takes_press });
                }
            }
        }
        if role == "AXWebArea" && !into_pages {
            continue;
        }
        let children = value(4);
        if !children.is_null() && CFGetTypeID(children) == CFArrayGetTypeID() {
            for i in 0..CFArrayGetCount(children) {
                left.push_back(Held(CFRetain(CFArrayGetValueAtIndex(children, i))));
            }
        }
    }
    frame
}

pub fn names_in_front() -> Option<Front> {
    names_of(front_pid().filter(|p| *p != std::process::id() as i32)?)
}

fn names_of(pid: i32) -> Option<Front> {
    let (mut spots, mut open) = (Vec::new(), Vec::new());
    unsafe {
        let in_front = window_by_number(pid)?;
        let window = walk(&in_front, true, |element, spot: crate::names::Spot| {
            if spot.is_tab() && is_on(element) {
                open.push(spots.len());
            }
            spots.push(spot);
        })?;
        Some(Front { pid, address: ax_text(in_front.0, "AXDocument"), window, spots, open })
    }
}

/// The apps that were asked for their names, and when someone last talked to George.
static ASKED: std::sync::Mutex<(Vec<i32>, Option<std::time::Instant>)> = std::sync::Mutex::new((Vec::new(), None));
/// How long after that they go on keeping them ready.
const KEPT_READY: std::time::Duration = std::time::Duration::from_secs(180);

/// Apps made with Electron describe their window only once something that reads screens asks.
fn describe_yourself(pid: i32, on: bool) -> bool {
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return false;
        }
        let app = Held(app);
        AXUIElementSetMessagingTimeout(app.0, 0.5);
        cf_name("AXManualAccessibility").is_some_and(|name| AXUIElementSetAttributeValue(app.0, name.0, if on { kCFBooleanTrue } else { kCFBooleanFalse }) == 0)
    }
}

pub fn ask_for_names() {
    let Some(pid) = front_pid().filter(|p| *p != std::process::id() as i32) else { return };
    // With VoiceOver on they do it anyway, and it isn't George's to turn off again.
    let voice_over: bool = unsafe {
        let workspace: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
        objc2::msg_send![workspace, isVoiceOverEnabled]
    };
    if voice_over {
        return;
    }
    let Ok(mut asked) = ASKED.lock() else { return };
    let watched = asked.1.replace(std::time::Instant::now()).is_some();
    if !asked.0.contains(&pid) && describe_yourself(pid, true) {
        asked.0.push(pid);
    }
    drop(asked);
    if !watched {
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(15));
            if ASKED.lock().map_or(true, |a| a.1.is_none_or(|at| at.elapsed() > KEPT_READY)) {
                return names_no_more();
            }
        });
    }
}

/// It's work for the app to keep that up, so it's let off once nobody is talking to George.
pub fn names_no_more() {
    let (asked, _) = ASKED.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
    for pid in asked {
        describe_yourself(pid, false);
    }
}

/// A tab of a browser's, that can be gone to.
pub struct Tab {
    pub spot: crate::names::Spot,
    element: Held,
}

/// Whether a tab is the open one, or a button of several the one that's chosen.
unsafe fn is_on(element: CfRef) -> bool {
    let Some(value) = ax_value(element, "AXValue").map(Held) else { return false };
    let kind = CFGetTypeID(value.0);
    let mut on = 0i32;
    kind == CFBooleanGetTypeID() && CFBooleanGetValue(value.0) || kind == CFNumberGetTypeID() && CFNumberGetValue(value.0, 3, &mut on as *mut i32 as *mut c_void) && on == 1
}

impl Tab {
    pub fn is_open(&self) -> bool {
        unsafe { is_on(self.element.0) }
    }

    pub fn go(&self) -> bool {
        unsafe { cf_name("AXPress").is_some_and(|press| AXUIElementPerformAction(self.element.0, press.0) == 0) }
    }
}

/// The tabs of an app that's running, in its window. Its pages aren't looked into.
pub fn tabs_of(app: &str) -> Vec<Tab> {
    let mut tabs = Vec::new();
    unsafe {
        let Some(window) = running(app).and_then(|pid| window_by_number(pid)) else { return tabs };
        walk(&window, false, |element, spot| {
            if spot.is_tab() {
                tabs.push(Tab { spot, element: Held(CFRetain(element)) });
            }
        });
    }
    tabs
}

/// The number of an app that's running, by its name.
fn running(app: &str) -> Option<i32> {
    unsafe {
        let workspace: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
        let apps: *mut objc2::runtime::AnyObject = objc2::msg_send![workspace, runningApplications];
        let count: usize = objc2::msg_send![apps, count];
        for i in 0..count {
            let one: *mut objc2::runtime::AnyObject = objc2::msg_send![apps, objectAtIndex: i];
            let name: *mut objc2::runtime::AnyObject = objc2::msg_send![one, localizedName];
            if name.is_null() {
                continue;
            }
            let text: *const std::ffi::c_char = objc2::msg_send![name, UTF8String];
            if !text.is_null() && std::ffi::CStr::from_ptr(text).to_string_lossy() == app {
                return Some(objc2::msg_send![one, processIdentifier]);
            }
        }
    }
    None
}

/// Needs the Accessibility permission for everything but the app's name; without it
/// the rest comes back empty.
pub fn front_context() -> FrontContext {
    const MAX_SELECTED: usize = 2000;
    let mut context = FrontContext { app: front_app(), ..Default::default() };
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return context;
        }
        if let Some(app) = ax_value(system, "AXFocusedApplication") {
            if let Some(window) = ax_value(app, "AXFocusedWindow") {
                context.window = ax_text(window, "AXTitle");
                CFRelease(window);
            }
            CFRelease(app);
        }
        if let Some(element) = ax_value(system, "AXFocusedUIElement") {
            let role = ax_text(element, "AXRole");
            // What's typed into a password field is nobody's business.
            if ax_text(element, "AXSubrole") != "AXSecureTextField" {
                let selected = ax_text(element, "AXSelectedText");
                context.selected = selected.chars().take(MAX_SELECTED).collect();
            }
            let label = [ax_text(element, "AXTitle"), ax_text(element, "AXDescription"), ax_text(element, "AXPlaceholderValue")]
                .into_iter()
                .find(|l| !l.is_empty())
                .unwrap_or_default();
            context.focused = if label.is_empty() { role } else { format!("{role} \"{label}\"") };
            CFRelease(element);
        }
        CFRelease(system);
    }
    context
}

/// The apps on this Mac: (name, where it is).
pub fn installed_apps() -> Vec<(String, String)> {
    let mine = format!("{}/Applications", home_dir());
    ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", &mine]
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().strip_suffix(".app")?.to_string();
            Some((name, e.path().to_string_lossy().into_owned()))
        })
        .collect()
}

fn open(args: &[&str]) -> bool {
    Command::new("/usr/bin/open").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Open an app by the name macOS knows it by, or bring it up if it's running.
pub fn open_app(name: &str) -> bool {
    open(&["-a", name])
}

/// Open an address in a browser of this name.
pub fn open_with(app: &str, address: &str) -> bool {
    open(&["-a", app, address])
}

/// Bring an app that's running to the front.
pub fn bring_up(app: &str) {
    open(&["-a", app]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_come_up_again() {
        assert_eq!(strokes(0, 36), [(36, true, 0), (36, false, 0)]);
        assert_eq!(strokes(0x10_0000, 0), [(55, true, 0x10_0000), (0, true, 0x10_0000), (0, false, 0x10_0000), (55, false, 0)]);
        let two = strokes(0x12_0000, 35);
        assert_eq!(two.len(), 6);
        assert_eq!(two.last().unwrap().2, 0);
    }

    /// Reads only. What's asked for is in NAMES, one to a line: cargo test --lib names_on_the_screen -- --ignored --nocapture
    #[test]
    #[ignore]
    fn names_on_the_screen() {
        // Another app than the one in front: APP=Claude.
        let app = std::env::var("APP").unwrap_or_else(|_| front_app());
        let pid = running(&app).expect("not running");
        describe_yourself(pid, true);
        let asked = std::time::Instant::now();
        while names_of(pid).map_or(0, |f| f.spots.len()) < 20 && asked.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        println!("{app} has them after {:?}; in front: {}", asked.elapsed(), front_app());
        for _ in 0..3 {
            let began = std::time::Instant::now();
            let front = names_of(pid).expect("no names");
            println!("{app}: {} names, {} of them take a press, in {:?}", front.spots.len(), front.spots.iter().filter(|s| s.takes_press).count(), began.elapsed());
        }
        let front = names_of(pid).unwrap();
        for said in std::env::var("NAMES").unwrap_or_default().lines() {
            let began = std::time::Instant::now();
            let found = crate::names::meant(&front.spots, said, Default::default(), front.window);
            println!("  {said} -> {} ({:?})", found.map(|s| s.name.as_str()).unwrap_or("(left to the model)"), began.elapsed());
        }
        // Past requests, one to a line as the window makes them out: where each would go.
        for line in std::env::var("ASKED").ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().lines() {
            let (asked, said) = line.split_once('\t').unwrap_or((line, ""));
            println!("  {said} => {}", crate::names::would_press(asked, &front.spots, front.window));
        }
        let began = std::time::Instant::now();
        let tabs = tabs_of("Google Chrome");
        println!("tabs of Google Chrome: {} in {:?}, of them open: {}", tabs.len(), began.elapsed(), tabs.iter().filter(|t| t.is_open()).count());
        describe_yourself(pid, false);
    }

    /// Reads only: cargo test --lib the_window_in_front_is_found -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_window_in_front_is_found() {
        let began = std::time::Instant::now();
        let middle = front_window_centre();
        println!("{}: {} in {:?}", front_app(), if middle.is_some() { "window found" } else { "no window" }, began.elapsed());
        assert!(middle.is_some());
    }
}
