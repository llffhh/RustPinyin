//! `rpy-core` — config, state, style, host policy, placement, Shift tap, FFI guard,
//! the revision 3 seams (C-90 `resolve_caret`, C-91 `OutboundQueue`, C-92 `RetryGate`)
//! (design.md A.4) and the IPC protocol (`rpy_core::ipc`, design.md A.5).
//!
//! STUB written by the Phase 1.5 Reviewer so the locked acceptance suite compiles.
//! Every body is `todo!()`. The Coder implements the bodies and may add private
//! items and extra public helpers, but must not change or remove the public
//! signatures below (design.md A.1).

#![allow(unused_variables)]

use std::fmt;
use std::path::Path;

pub mod ipc;

/// Error type of the core crate. Closed taxonomy: E-13, E-14, E-15.
/// For E-14 the `Display` text names the offending key (C-37).
#[derive(Debug)]
pub struct CoreError {
    _todo: (),
}

impl CoreError {
    /// The design.md A.11 ID of this error, for example `"E-14"`.
    pub fn code(&self) -> &'static str {
        todo!()
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for CoreError {}

/// Serde model of `config.toml` (C-37). Fields are the Coder's choice.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    _todo: (),
}

impl Config {
    pub fn parse(toml_text: &str) -> Result<Config, CoreError> {
        todo!()
    }
    pub fn to_toml(&self) -> String {
        todo!()
    }
    pub fn engine_config(&self) -> rpy_engine::EngineConfig {
        todo!()
    }
}

impl Default for Config {
    fn default() -> Self {
        todo!()
    }
}

pub fn load_config(path: &Path) -> Result<Config, CoreError> {
    todo!()
}

/// Commented template; parses to `Config::default()`.
pub fn default_config_text() -> &'static str {
    todo!()
}

#[derive(Debug, Clone, PartialEq)]
pub struct UserState {
    pub script: rpy_engine::Script,
}

pub fn parse_state(text: &str) -> Result<UserState, CoreError> {
    todo!()
}

pub fn state_to_toml(s: &UserState) -> String {
    todo!()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Theme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub background: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub index: Rgba,
    pub arrow: Rgba,
    pub highlight_background: Rgba,
    pub highlight_text: Rgba,
    pub corner_radius_dip: f32,
    pub highlight_radius_dip: f32,
    pub padding_h_dip: f32,
    pub padding_v_dip: f32,
    pub candidate_spacing_dip: f32,
    pub label_gap_dip: f32,
    pub border_width_dip: f32,
    pub shadow: bool,
    pub font_family: &'static str,
    pub font_size_pt: f32,
    pub label_size_ratio: f32,
}

pub fn style(
    theme: Theme,
    script: rpy_engine::Script,
    accent: Option<Rgba>,
    font_size_pt: u8,
) -> Style {
    todo!()
}

/// WCAG 2.x relative-luminance contrast ratio.
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    todo!()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Integrity {
    Untrusted,
    Low,
    Medium,
    High,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeKind {
    Password,
    Pin,
    Private,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostTraits {
    pub app_container: bool,
    pub integrity: Integrity,
    pub secure_mode: bool,
    pub read_only: bool,
    pub scopes: Vec<ScopeKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrokerAccess {
    None,
    Connect,
    ConnectOrLaunch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HostPolicy {
    pub composition: bool,
    pub learning: bool,
    pub user_layer: bool,
    pub broker: BrokerAccess,
}

pub fn host_policy(t: &HostTraits, config_learning: bool) -> HostPolicy {
    todo!()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SizePx {
    pub w: i32,
    pub h: i32,
}

pub fn place_candidate_window(
    caret: RectPx,
    size: SizePx,
    work_area: RectPx,
    gap: i32,
) -> (i32, i32) {
    todo!()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawKeyEvent {
    pub vk: u16,
    pub down: bool,
    pub repeat: bool,
    pub time_ms: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
    pub mouse_button_down: bool,
}

pub struct ShiftTapDetector {
    _todo: (),
}

impl ShiftTapDetector {
    pub fn new() -> ShiftTapDetector {
        todo!()
    }
    pub fn feed(&mut self, e: &RawKeyEvent) -> bool {
        todo!()
    }
}

impl Default for ShiftTapDetector {
    fn default() -> Self {
        ShiftTapDetector::new()
    }
}

pub fn ffi_guard<F: FnOnce() -> i32 + std::panic::UnwindSafe>(f: F) -> i32 {
    todo!()
}

// ----------------------------------------------------------------------------- revision 3 seams (G-2)

/// Which rect `resolve_caret` chose (C-90).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaretSource {
    Host,
    LastGood,
    OwnerFallback,
}

/// C-90: decides which caret rect C-72 uses. Never panics.
pub fn resolve_caret(
    host_rect: Option<RectPx>,
    monitors: &[RectPx],
    last_good: Option<RectPx>,
    owner_client: RectPx,
) -> (RectPx, CaretSource) {
    todo!()
}

/// C-91: bounded FIFO that drops the oldest item when full.
pub struct OutboundQueue<T> {
    _todo: std::marker::PhantomData<T>,
}

impl<T> OutboundQueue<T> {
    pub fn new(capacity: usize) -> Self {
        todo!()
    }
    pub fn push(&mut self, item: T) -> Option<T> {
        todo!()
    }
    pub fn pop(&mut self) -> Option<T> {
        todo!()
    }
    pub fn len(&self) -> usize {
        todo!()
    }
    /// Extra helper (not in the contract); clippy's `len_without_is_empty`.
    pub fn is_empty(&self) -> bool {
        todo!()
    }
}

/// C-92: rate-limits reconnect attempts with an injected clock.
pub struct RetryGate {
    _todo: (),
}

impl RetryGate {
    pub fn new(interval_ms: u64) -> RetryGate {
        todo!()
    }
    pub fn should_try(&mut self, now_ms: u64) -> bool {
        todo!()
    }
}
