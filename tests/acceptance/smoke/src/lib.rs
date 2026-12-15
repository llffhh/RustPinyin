//! Shared helpers for the smoke E2E suite (design.md B.7). Windows-only.
//!
//! The suite runs on the staging VM against the installed MSI, in an interactive session:
//!   cargo test -p rpy-smoke -- --ignored --test-threads=1
//! Environment:
//! - `RPY_SMOKE_INSTALL_DIR` — install directory (default `%ProgramFiles%\RustPinyin`)
//! - `RPY_SMOKE_MSI` — path of the installed MSI (needed by the launch-condition and uninstall tests)
//! - `RPY_SMOKE_MSI_NEXT` — a higher-version MSI for the major-upgrade test
//!
//! Tests drive real apps with `SendInput` and read results through UI Automation.

#![cfg(windows)]
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use uiautomation::types::{ControlType, Handle, TreeScope};
use uiautomation::{UIAutomation, UIElement};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_BACK,
    VK_CONTROL, VK_ESCAPE, VK_LSHIFT, VK_OEM_2, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS,
    VK_RETURN, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SM_CXSCREEN, SM_CYSCREEN,
};
use windows::core::BOOL;

pub use rpy_tip::{CLSID_TEXT_SERVICE, GUID_PROFILE};

pub const SEC: Duration = Duration::from_secs(1);

// ---------------------------------------------------------------------------
// Environment
// ---------------------------------------------------------------------------

pub fn install_dir() -> PathBuf {
    match std::env::var_os("RPY_SMOKE_INSTALL_DIR") {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(std::env::var("ProgramFiles").expect("ProgramFiles")).join("RustPinyin"),
    }
}

#[track_caller]
pub fn env_path(var: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_else(|| panic!("{var} is not set (see the rpy-smoke crate docs)")))
}

pub fn local_app_data() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA")).join("RustPinyin")
}

pub fn config_path() -> PathBuf {
    local_app_data().join("shared").join("config.toml")
}

pub fn braced(g: &windows_core::GUID) -> String {
    format!("{{{g:?}}}").to_ascii_uppercase()
}

/// `0804:{CLSID}{PROFILE}`.
pub fn input_tip() -> String {
    format!("0804:{}{}", braced(&CLSID_TEXT_SERVICE), braced(&GUID_PROFILE))
}

pub fn powershell(script: &str) -> Output {
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .expect("powershell")
}

/// Makes RustPinyin the default input method for new windows.
pub fn select_ime() {
    let o = powershell(&format!(
        "Set-WinDefaultInputMethodOverride -InputTip '{}'",
        input_tip()
    ));
    assert!(
        o.status.success(),
        "select the IME: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

pub fn ctl(args: &[&str]) -> Output {
    Command::new(install_dir().join("rpy-ctl.exe"))
        .args(args)
        .output()
        .expect("run rpy-ctl.exe")
}

pub fn out_text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

pub fn wait_until(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + timeout;
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

// ---------------------------------------------------------------------------
// Windows and processes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Win(pub isize);

impl Win {
    pub fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
    pub fn class(self) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(self.hwnd(), &mut buf) };
        String::from_utf16_lossy(&buf[..n as usize])
    }
    pub fn title(self) -> String {
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(self.hwnd(), &mut buf) };
        String::from_utf16_lossy(&buf[..n as usize])
    }
    pub fn pid(self) -> u32 {
        let mut p = 0u32;
        unsafe { GetWindowThreadProcessId(self.hwnd(), Some(&mut p)) };
        p
    }
    pub fn visible(self) -> bool {
        unsafe { IsWindowVisible(self.hwnd()).as_bool() }
    }
    pub fn ex_style(self) -> u32 {
        unsafe { GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE) as u32 }
    }
    pub fn rect(self) -> (i32, i32, i32, i32) {
        let mut r = Default::default();
        unsafe { GetWindowRect(self.hwnd(), &mut r).expect("GetWindowRect") };
        (r.left, r.top, r.right, r.bottom)
    }
}

pub fn top_level_windows() -> Vec<Win> {
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<Win>)).push(Win(h.0 as isize)) };
        BOOL(1)
    }
    let mut v: Vec<Win> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut Vec<Win> as isize));
    }
    v
}

pub fn foreground() -> Win {
    Win(unsafe { GetForegroundWindow() }.0 as isize)
}

/// PIDs of running processes with this image name.
pub fn pids_of(image: &str) -> Vec<u32> {
    let o = Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/FO", "CSV", "/NH"])
        .output()
        .expect("tasklist");
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| l.split(',').nth(1).map(|p| p.trim_matches('"').parse::<u32>().ok()))
        .flatten()
        .collect()
}

/// Lower-case module file names loaded in process `pid`.
pub fn modules_of(pid: u32) -> Vec<String> {
    let o = powershell(&format!(
        "(Get-Process -Id {pid}).Modules | ForEach-Object {{ $_.ModuleName }}"
    ));
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn kill_all(image: &str) {
    let _ = Command::new("taskkill").args(["/IM", image, "/F"]).output();
}

/// Starts a fresh Notepad process and returns its main window.
#[allow(clippy::zombie_processes)] // the app stays open for the test; it is not waited on
pub fn launch_notepad() -> Win {
    kill_all("notepad.exe");
    pause(500);
    let before: Vec<Win> = top_level_windows();
    let _ = Command::new("notepad.exe").spawn().expect("start notepad");
    let mut found = None;
    let ok = wait_until(15 * SEC, || {
        found = top_level_windows()
            .into_iter()
            .find(|w| w.class() == "Notepad" && w.visible() && !before.contains(w));
        found.is_some()
    });
    assert!(ok, "Notepad window did not appear");
    pause(1500);
    found.unwrap()
}

#[allow(clippy::zombie_processes)] // the app stays open for the test; it is not waited on
/// Starts `rpy-testhost.exe` (pass `env!("CARGO_BIN_EXE_rpy-testhost")`) with `arg` and returns
/// the window whose title is `title`.
pub fn launch_testhost(exe: &str, arg: Option<&str>, title: &str) -> Win {
    let mut cmd = Command::new(exe);
    if let Some(a) = arg {
        cmd.arg(a);
    }
    let child = cmd.spawn().expect("start rpy-testhost");
    let pid = child.id();
    let mut found = None;
    let ok = wait_until(15 * SEC, || {
        found = top_level_windows()
            .into_iter()
            .find(|w| w.pid() == pid && w.class() == "RpyTestHost" && w.title() == title && w.visible());
        found.is_some()
    });
    assert!(ok, "testhost window {title:?} did not appear");
    pause(1000);
    found.unwrap()
}

// ---------------------------------------------------------------------------
// UI Automation
// ---------------------------------------------------------------------------

pub fn uia() -> UIAutomation {
    UIAutomation::new().expect("UIAutomation")
}

pub fn element_of(w: Win) -> UIElement {
    uia()
        .element_from_handle(Handle::from(w.0))
        .expect("element_from_handle")
}

/// The first descendant of `w` with this AutomationId.
pub fn by_automation_id(w: Win, id: &str) -> UIElement {
    let a = uia();
    let root = element_of(w);
    let cond = a.create_true_condition().unwrap();
    root.find_all(TreeScope::Descendants, &cond)
        .unwrap_or_default()
        .into_iter()
        .find(|e| e.get_automation_id().map(|s| s == id).unwrap_or(false))
        .unwrap_or_else(|| panic!("no element with AutomationId {id:?}"))
}

/// Notepad's document element.
pub fn notepad_document(w: Win) -> UIElement {
    let a = uia();
    let root = element_of(w);
    let cond = a.create_true_condition().unwrap();
    root.find_all(TreeScope::Descendants, &cond)
        .unwrap_or_default()
        .into_iter()
        .find(|e| matches!(e.get_control_type(), Ok(ControlType::Document) | Ok(ControlType::Edit)))
        .expect("Notepad document element")
}

/// Text of an edit/document element (TextPattern, then ValuePattern).
pub fn text_of(e: &UIElement) -> String {
    if let Ok(tp) = e.get_pattern::<uiautomation::patterns::UITextPattern>()
        && let Ok(r) = tp.get_document_range()
        && let Ok(t) = r.get_text(-1)
    {
        return t.replace('\r', "");
    }
    if let Ok(vp) = e.get_pattern::<uiautomation::patterns::UIValuePattern>()
        && let Ok(v) = vp.get_value()
    {
        return v.replace('\r', "");
    }
    String::new()
}

pub fn focus(e: &UIElement) {
    e.set_focus().expect("set_focus");
    pause(400);
}

/// The candidate window (`IME_Candidate_Window`), if shown.
pub fn candidate_window() -> Option<UIElement> {
    let a = uia();
    let root = a.get_root_element().ok()?;
    let cond = a.create_true_condition().ok()?;
    let tops = root.find_all(TreeScope::Children, &cond).ok()?;
    for t in tops {
        if t.get_automation_id()
            .map(|s| s == "IME_Candidate_Window")
            .unwrap_or(false)
        {
            return Some(t);
        }
        if let Ok(kids) = t.find_all(TreeScope::Descendants, &cond)
            && let Some(k) = kids.into_iter().find(|k| {
                k.get_automation_id()
                    .map(|s| s == "IME_Candidate_Window")
                    .unwrap_or(false)
            })
            && !k.is_offscreen().unwrap_or(true)
        {
            return Some(k);
        }
    }
    None
}

pub fn wait_candidate_window(timeout: Duration) -> Option<UIElement> {
    let mut found = None;
    wait_until(timeout, || {
        found = candidate_window();
        found.is_some()
    });
    found
}

pub fn candidate_window_hidden_within(timeout: Duration) -> bool {
    wait_until(timeout, || candidate_window().is_none())
}

/// ListItem children of the candidate list.
pub fn candidate_items(list: &UIElement) -> Vec<UIElement> {
    let a = uia();
    let cond = a.create_true_condition().unwrap();
    list.find_all(TreeScope::Descendants, &cond)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| matches!(e.get_control_type(), Ok(ControlType::ListItem)))
        .collect()
}

pub fn candidate_names(list: &UIElement) -> Vec<String> {
    candidate_items(list)
        .iter()
        .map(|e| e.get_name().unwrap_or_default())
        .collect()
}

pub fn is_selected(item: &UIElement) -> bool {
    item.get_pattern::<uiautomation::patterns::UISelectionItemPattern>()
        .and_then(|p| p.is_selected())
        .unwrap_or(false)
}

pub fn rect_of(e: &UIElement) -> (i32, i32, i32, i32) {
    let r = e.get_bounding_rectangle().expect("BoundingRectangle");
    (r.get_left(), r.get_top(), r.get_right(), r.get_bottom())
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(n as usize, inputs.len(), "SendInput");
}

pub fn key_down(vk: VIRTUAL_KEY) {
    send(&[key_input(vk, false)]);
}

pub fn key_up(vk: VIRTUAL_KEY) {
    send(&[key_input(vk, true)]);
}

pub fn tap(vk: VIRTUAL_KEY) {
    key_down(vk);
    pause(30);
    key_up(vk);
    pause(60);
}

pub fn vk_for(c: char) -> VIRTUAL_KEY {
    match c {
        'a'..='z' => VIRTUAL_KEY(c.to_ascii_uppercase() as u16),
        '0'..='9' => VIRTUAL_KEY(c as u16),
        ' ' => VK_SPACE,
        ',' => VK_OEM_COMMA,
        '.' => VK_OEM_PERIOD,
        '/' => VK_OEM_2,
        '=' => VK_OEM_PLUS,
        '-' => VK_OEM_MINUS,
        '\'' => VK_OEM_7,
        _ => panic!("vk_for: unsupported char {c:?}"),
    }
}

/// Types lowercase letters, digits, space and , . = - ' as plain key presses (so TSF sees them).
pub fn type_keys(s: &str) {
    for c in s.chars() {
        tap(vk_for(c));
    }
    pause(300);
}

pub fn space() {
    tap(VK_SPACE);
    pause(300);
}

pub fn enter() {
    tap(VK_RETURN);
}

pub fn escape() {
    tap(VK_ESCAPE);
    pause(200);
}

pub fn backspace() {
    tap(VK_BACK);
}

/// A Shift tap: left Shift down and up within 100 ms (C-89).
pub fn shift_tap() {
    key_down(VK_LSHIFT);
    pause(60);
    key_up(VK_LSHIFT);
    pause(300);
}

/// Ctrl+Shift+F.
pub fn ctrl_shift_f() {
    key_down(VK_CONTROL);
    key_down(VK_LSHIFT);
    pause(30);
    tap(VirtualKeyF::F);
    key_up(VK_LSHIFT);
    key_up(VK_CONTROL);
    pause(400);
}

struct VirtualKeyF;
impl VirtualKeyF {
    const F: VIRTUAL_KEY = VIRTUAL_KEY(b'F' as u16);
}

/// Left click at screen coordinates.
pub fn click_at(x: i32, y: i32) {
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let nx = (x * 65535) / (w - 1).max(1);
    let ny = (y * 65535) / (h - 1).max(1);
    let m = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: nx,
                dy: ny,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send(&[m(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE)]);
    pause(100);
    send(&[
        m(MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE),
        m(MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE),
    ]);
    pause(400);
}

// ---------------------------------------------------------------------------
// Broker, config, registry, pixels, WinEvents
// ---------------------------------------------------------------------------

/// The broker's Status entry count, through a Ctl connection on the default pipe.
pub fn broker_entries() -> usize {
    use rpy_core::ipc::{Client, ClientKind, Request, Response};
    let (mut c, _) = match Client::connect(&rpy_core::ipc::default_pipe_name(), ClientKind::Ctl, 5_000) {
        Ok(v) => v,
        Err(e) => panic!("connect to the broker: {}", e.code()),
    };
    match c.request(&Request::Status, 5_000) {
        Ok(Response::Status { entries, .. }) => entries,
        Ok(other) => panic!("Status: {other:?}"),
        Err(e) => panic!("Status: {}", e.code()),
    }
}

/// Writes `config.toml` and returns the previous contents (restore with [`restore_config`]).
pub fn write_config(text: &str) -> Option<String> {
    let p = config_path();
    let old = std::fs::read_to_string(&p).ok();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, text).unwrap();
    old
}

pub fn restore_config(old: Option<String>) {
    match old {
        Some(t) => std::fs::write(config_path(), t).unwrap(),
        None => {
            let _ = std::fs::remove_file(config_path());
        }
    }
}

pub fn reg_query(key: &str, value: &str) -> Option<String> {
    let o = Command::new("reg")
        .args(["query", key, "/v", value, "/reg:64"])
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    text.lines()
        .find(|l| l.trim_start().starts_with(value) || (value.is_empty() && l.contains("(Default)")))
        .and_then(|l| {
            l.split("    ")
                .filter(|s| !s.trim().is_empty())
                .nth(2)
                .map(|s| s.trim().to_string())
        })
}

pub fn reg_key_exists(key: &str) -> bool {
    Command::new("reg")
        .args(["query", key, "/reg:64"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn reg_default(key: &str) -> Option<String> {
    let o = Command::new("reg")
        .args(["query", key, "/ve", "/reg:64"])
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .find(|l| l.contains("REG_SZ") || l.contains("REG_EXPAND_SZ"))
        .and_then(|l| {
            l.split("    ")
                .filter(|s| !s.trim().is_empty())
                .nth(2)
                .map(|s| s.trim().to_string())
        })
}

/// Screen pixel colour as (r, g, b).
pub fn pixel(x: i32, y: i32) -> (u8, u8, u8) {
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    unsafe {
        let dc = GetDC(None);
        let c = GetPixel(dc, x, y).0;
        ReleaseDC(None, dc);
        ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8)
    }
}

pub fn near(a: (u8, u8, u8), b: (u8, u8, u8), tol: i32) -> bool {
    (a.0 as i32 - b.0 as i32).abs() <= tol
        && (a.1 as i32 - b.1 as i32).abs() <= tol
        && (a.2 as i32 - b.2 as i32).abs() <= tol
}

/// Counts of EVENT_OBJECT_IME_SHOW / HIDE / CHANGE seen system-wide while the recorder lives.
pub struct ImeEvents {
    thread: u32,
}

static SHOW: AtomicU32 = AtomicU32::new(0);
static HIDE: AtomicU32 = AtomicU32::new(0);
static CHANGE: AtomicU32 = AtomicU32::new(0);

impl ImeEvents {
    pub fn start() -> ImeEvents {
        use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, EVENT_OBJECT_IME_CHANGE, EVENT_OBJECT_IME_HIDE, EVENT_OBJECT_IME_SHOW, GetMessageW, MSG,
            WINEVENT_OUTOFCONTEXT,
        };
        unsafe extern "system" fn cb(_: HWINEVENTHOOK, ev: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
            match ev {
                EVENT_OBJECT_IME_SHOW => SHOW.fetch_add(1, Ordering::SeqCst),
                EVENT_OBJECT_IME_HIDE => HIDE.fetch_add(1, Ordering::SeqCst),
                EVENT_OBJECT_IME_CHANGE => CHANGE.fetch_add(1, Ordering::SeqCst),
                _ => 0,
            };
        }
        SHOW.store(0, Ordering::SeqCst);
        HIDE.store(0, Ordering::SeqCst);
        CHANGE.store(0, Ordering::SeqCst);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let _hook = SetWinEventHook(
                EVENT_OBJECT_IME_SHOW,
                EVENT_OBJECT_IME_CHANGE,
                None,
                Some(cb),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let _ = tx.send(windows::Win32::System::Threading::GetCurrentThreadId());
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        });
        let thread = rx.recv().unwrap();
        ImeEvents { thread }
    }

    pub fn counts(&self) -> (u32, u32, u32) {
        (
            SHOW.load(Ordering::SeqCst),
            HIDE.load(Ordering::SeqCst),
            CHANGE.load(Ordering::SeqCst),
        )
    }
}

impl Drop for ImeEvents {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
