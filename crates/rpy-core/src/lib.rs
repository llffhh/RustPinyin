//! `rpy-core` — config, state, style, host policy, placement, Shift tap, FFI guard,
//! the revision 3 seams (C-90 `resolve_caret`, C-91 `OutboundQueue`, C-92 `RetryGate`)
//! (design.md A.4) and the IPC protocol (`rpy_core::ipc`, design.md A.5).
//!
//! Portable logic lives here. The Windows-only parts (named pipes, identity checks) are in
//! `ipc` and are compiled only on Windows.

use std::collections::VecDeque;
use std::fmt;
use std::path::Path;

use rpy_engine::{FuzzyPair, Script};

pub mod ipc;
#[cfg(windows)]
pub mod win;

/// The closed set of error kinds of this crate (design.md A.11, E-13 to E-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CoreErrorKind {
    /// E-13: TOML syntax error, or the file exists but cannot be read or is not UTF-8.
    ConfigParse,
    /// E-14: unknown key, wrong type, out of range, wrong schema, or file too large.
    ConfigSchema,
    /// E-15: `state.toml` unreadable or invalid.
    StateInvalid,
}

/// Error type of the core crate. Closed taxonomy: E-13, E-14, E-15.
/// For E-14 the `Display` text names the offending key (C-37).
#[derive(Debug)]
pub struct CoreError {
    kind: CoreErrorKind,
    detail: String,
}

impl CoreError {
    fn new(kind: CoreErrorKind, detail: impl Into<String>) -> CoreError {
        CoreError {
            kind,
            detail: detail.into(),
        }
    }

    fn config_parse(detail: impl Into<String>) -> CoreError {
        CoreError::new(CoreErrorKind::ConfigParse, detail)
    }

    fn schema(detail: impl Into<String>) -> CoreError {
        CoreError::new(CoreErrorKind::ConfigSchema, detail)
    }

    fn state(detail: impl Into<String>) -> CoreError {
        CoreError::new(CoreErrorKind::StateInvalid, detail)
    }

    /// The design.md A.11 ID of this error, for example `"E-14"`.
    pub fn code(&self) -> &'static str {
        match self.kind {
            CoreErrorKind::ConfigParse => "E-13",
            CoreErrorKind::ConfigSchema => "E-14",
            CoreErrorKind::StateInvalid => "E-15",
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.detail)
    }
}

impl std::error::Error for CoreError {}

/// The `[appearance] theme` setting (C-37, C-42).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeSetting {
    System,
    Light,
    Dark,
}

/// Serde-free model of `config.toml` (C-37). Every field is one of the schema 1 keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// `[input] fuzzy`, in file order.
    pub fuzzy: Vec<FuzzyPair>,
    /// `[input] abbreviation`.
    pub abbreviation: bool,
    /// `[input] traditional_hotkey`.
    pub traditional_hotkey: bool,
    /// `[candidates] page_size`, 3 to 9.
    pub page_size: u8,
    /// `[dictionary] learning`.
    pub learning: bool,
    /// `[appearance] theme`.
    pub theme: ThemeSetting,
    /// `[appearance] font_size_pt`, 0 (default) or 9 to 24.
    pub font_size_pt: u8,
}

impl Config {
    /// Parses and validates `config.toml` text (C-37). Syntax errors give E-13; schema errors give E-14.
    pub fn parse(toml_text: &str) -> Result<Config, CoreError> {
        if toml_text.len() > MAX_CONFIG_BYTES {
            return Err(CoreError::schema("config.toml is larger than 64 KiB"));
        }
        let table: toml::Table = toml_text.parse().map_err(|e: toml::de::Error| {
            CoreError::config_parse(format!("config.toml syntax: {e}"))
        })?;
        let mut config = Config::default();
        for (key, value) in &table {
            match key.as_str() {
                "schema" => {
                    if value.as_integer() != Some(1) {
                        return Err(schema_at_line(
                            toml_text,
                            None,
                            "schema",
                            "schema must be 1 (key `schema`)",
                        ));
                    }
                }
                "input" => apply_section(toml_text, key, value, &mut config, apply_input)?,
                "candidates" => {
                    apply_section(toml_text, key, value, &mut config, apply_candidates)?
                }
                "dictionary" => {
                    apply_section(toml_text, key, value, &mut config, apply_dictionary)?
                }
                "appearance" => {
                    apply_section(toml_text, key, value, &mut config, apply_appearance)?
                }
                other => {
                    return Err(schema_at_line(
                        toml_text,
                        None,
                        other,
                        &format!("unknown key `{other}`"),
                    ));
                }
            }
        }
        Ok(config)
    }

    /// Serialises the config to TOML. `parse(to_toml(c)) == c` for every valid config (C-37).
    pub fn to_toml(&self) -> String {
        let fuzzy: Vec<String> = self
            .fuzzy
            .iter()
            .map(|p| format!("\"{}\"", fuzzy_name(*p)))
            .collect();
        format!(
            "schema = 1\n\n[input]\nfuzzy = [{}]\nabbreviation = {}\ntraditional_hotkey = {}\n\n\
             [candidates]\npage_size = {}\n\n[dictionary]\nlearning = {}\n\n[appearance]\n\
             theme = \"{}\"\nfont_size_pt = {}\n",
            fuzzy.join(", "),
            self.abbreviation,
            self.traditional_hotkey,
            self.page_size,
            self.learning,
            theme_name(self.theme),
            self.font_size_pt,
        )
    }

    /// The part of the config the engine needs (C-37).
    pub fn engine_config(&self) -> rpy_engine::EngineConfig {
        rpy_engine::EngineConfig {
            fuzzy: self.fuzzy.clone(),
            abbreviation: self.abbreviation,
            page_size: self.page_size,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            fuzzy: Vec::new(),
            abbreviation: false,
            traditional_hotkey: true,
            page_size: 5,
            learning: true,
            theme: ThemeSetting::System,
            font_size_pt: 0,
        }
    }
}

/// C-37: the largest config file accepted, in bytes.
const MAX_CONFIG_BYTES: usize = 64 * 1024;

/// Reads `config.toml`. A missing file (or a missing parent directory) gives the default config. A file
/// that exists but cannot be read, or is not UTF-8, gives E-13 (C-37). Files larger than 64 KiB give E-14
/// without reading the entire file into memory.
pub fn load_config(path: &Path) -> Result<Config, CoreError> {
    use std::io::Read;

    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => {
            return Err(CoreError::config_parse(format!(
                "cannot read {}: {e}",
                path.display()
            )));
        }
    };
    let mut bytes = Vec::new();
    if let Err(e) = file
        .take((MAX_CONFIG_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
    {
        return Err(CoreError::config_parse(format!(
            "cannot read {}: {e}",
            path.display()
        )));
    }
    if bytes.len() > MAX_CONFIG_BYTES {
        return Err(CoreError::schema("config.toml is larger than 64 KiB"));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| CoreError::config_parse(format!("{} is not UTF-8", path.display())))?;
    Config::parse(&text)
}

/// Commented template; parses to `Config::default()` (C-37, C-39).
pub fn default_config_text() -> &'static str {
    "# RustPinyin configuration (schema 1). Edit by hand; the broker never rewrites this file.\n\
     schema = 1\n\
     \n\
     [input]\n\
     # Any of \"z-zh\", \"c-ch\", \"s-sh\", \"l-n\", \"f-h\", \"r-l\", \"an-ang\", \"en-eng\", \"in-ing\",\n\
     # \"ian-iang\", \"uan-uang\".\n\
     fuzzy = []\n\
     abbreviation = false\n\
     # false turns Ctrl+Shift+F off, so the key reaches the application.\n\
     traditional_hotkey = true\n\
     \n\
     [candidates]\n\
     # 3 to 9.\n\
     page_size = 5\n\
     \n\
     [dictionary]\n\
     learning = true\n\
     \n\
     [appearance]\n\
     # \"system\", \"light\" or \"dark\".\n\
     theme = \"system\"\n\
     # 0 for the default 12 pt, otherwise 9 to 24.\n\
     font_size_pt = 0\n"
}

/// Locates the 1-based line number of `key` inside optional `[section]` in `toml_text` (A.1, C-81).
fn find_key_line(toml_text: &str, section: Option<&str>, key: &str) -> Option<usize> {
    let mut current_section: Option<&str> = None;
    let mut section_header_line: Option<usize> = None;
    for (idx, raw_line) in toml_text.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.split(']').next())
            && !trimmed.starts_with("[[")
        {
            let name = inner.trim();
            current_section = Some(name);
            if section.is_none() && name == key {
                return Some(line_no);
            }
            if section == Some(name) {
                section_header_line = Some(line_no);
            }
            continue;
        }
        if current_section == section
            && let Some((lhs, _)) = trimmed.split_once('=')
        {
            let lhs = lhs.trim().trim_matches('"').trim_matches('\'');
            if lhs == key {
                return Some(line_no);
            }
        }
        // Also handle dotted keys like `input.page_size = 5` at top level.
        if current_section.is_none()
            && let Some(sec) = section
            && let Some((lhs, _)) = trimmed.split_once('=')
        {
            let expected = format!("{sec}.{key}");
            if lhs.trim() == expected {
                return Some(line_no);
            }
        }
    }
    section_header_line
}

fn schema_at_line(toml_text: &str, section: Option<&str>, key: &str, msg: &str) -> CoreError {
    match find_key_line(toml_text, section, key) {
        Some(line) => CoreError::schema(format!("line {line}: {msg}")),
        None => CoreError::schema(msg),
    }
}

fn apply_section(
    toml_text: &str,
    name: &str,
    value: &toml::Value,
    config: &mut Config,
    apply: fn(&str, &str, &str, &toml::Value, &mut Config) -> Result<(), CoreError>,
) -> Result<(), CoreError> {
    let Some(table) = value.as_table() else {
        return Err(schema_at_line(
            toml_text,
            None,
            name,
            &format!("`{name}` must be a table"),
        ));
    };
    for (key, v) in table {
        apply(toml_text, name, key, v, config)?;
    }
    Ok(())
}

fn key_error(toml_text: &str, section: &str, key: &str) -> CoreError {
    schema_at_line(
        toml_text,
        Some(section),
        key,
        &format!("unknown or invalid key `{section}.{key}`"),
    )
}

fn apply_input(
    toml_text: &str,
    section: &str,
    leaf: &str,
    value: &toml::Value,
    config: &mut Config,
) -> Result<(), CoreError> {
    match leaf {
        "fuzzy" => {
            let items = value
                .as_array()
                .ok_or_else(|| key_error(toml_text, section, leaf))?;
            let mut pairs = Vec::with_capacity(items.len());
            for item in items {
                let name = item
                    .as_str()
                    .ok_or_else(|| key_error(toml_text, section, leaf))?;
                pairs.push(
                    fuzzy_from_name(name).ok_or_else(|| key_error(toml_text, section, leaf))?,
                );
            }
            config.fuzzy = pairs;
            Ok(())
        }
        "abbreviation" => {
            config.abbreviation = value
                .as_bool()
                .ok_or_else(|| key_error(toml_text, section, leaf))?;
            Ok(())
        }
        "traditional_hotkey" => {
            config.traditional_hotkey = value
                .as_bool()
                .ok_or_else(|| key_error(toml_text, section, leaf))?;
            Ok(())
        }
        _ => Err(key_error(toml_text, section, leaf)),
    }
}

fn apply_candidates(
    toml_text: &str,
    section: &str,
    leaf: &str,
    value: &toml::Value,
    config: &mut Config,
) -> Result<(), CoreError> {
    match leaf {
        "page_size" => {
            let n = value
                .as_integer()
                .ok_or_else(|| key_error(toml_text, section, leaf))?;
            if !(3..=9).contains(&n) {
                return Err(schema_at_line(
                    toml_text,
                    Some(section),
                    leaf,
                    &format!("`{section}.{leaf}` must be 3 to 9"),
                ));
            }
            config.page_size = n as u8;
            Ok(())
        }
        _ => Err(key_error(toml_text, section, leaf)),
    }
}

fn apply_dictionary(
    toml_text: &str,
    section: &str,
    leaf: &str,
    value: &toml::Value,
    config: &mut Config,
) -> Result<(), CoreError> {
    match leaf {
        "learning" => {
            config.learning = value
                .as_bool()
                .ok_or_else(|| key_error(toml_text, section, leaf))?;
            Ok(())
        }
        _ => Err(key_error(toml_text, section, leaf)),
    }
}

fn apply_appearance(
    toml_text: &str,
    section: &str,
    leaf: &str,
    value: &toml::Value,
    config: &mut Config,
) -> Result<(), CoreError> {
    match leaf {
        "theme" => {
            config.theme = match value.as_str() {
                Some("system") => ThemeSetting::System,
                Some("light") => ThemeSetting::Light,
                Some("dark") => ThemeSetting::Dark,
                _ => return Err(key_error(toml_text, section, leaf)),
            };
            Ok(())
        }
        "font_size_pt" => {
            let n = value
                .as_integer()
                .ok_or_else(|| key_error(toml_text, section, leaf))?;
            if n != 0 && !(9..=24).contains(&n) {
                return Err(schema_at_line(
                    toml_text,
                    Some(section),
                    leaf,
                    &format!("`{section}.{leaf}` must be 0 or 9 to 24"),
                ));
            }
            config.font_size_pt = n as u8;
            Ok(())
        }
        _ => Err(key_error(toml_text, section, leaf)),
    }
}

fn fuzzy_name(p: FuzzyPair) -> &'static str {
    match p {
        FuzzyPair::ZZh => "z-zh",
        FuzzyPair::CCh => "c-ch",
        FuzzyPair::SSh => "s-sh",
        FuzzyPair::LN => "l-n",
        FuzzyPair::FH => "f-h",
        FuzzyPair::RL => "r-l",
        FuzzyPair::AnAng => "an-ang",
        FuzzyPair::EnEng => "en-eng",
        FuzzyPair::InIng => "in-ing",
        FuzzyPair::IanIang => "ian-iang",
        FuzzyPair::UanUang => "uan-uang",
    }
}

fn fuzzy_from_name(name: &str) -> Option<FuzzyPair> {
    Some(match name {
        "z-zh" => FuzzyPair::ZZh,
        "c-ch" => FuzzyPair::CCh,
        "s-sh" => FuzzyPair::SSh,
        "l-n" => FuzzyPair::LN,
        "f-h" => FuzzyPair::FH,
        "r-l" => FuzzyPair::RL,
        "an-ang" => FuzzyPair::AnAng,
        "en-eng" => FuzzyPair::EnEng,
        "in-ing" => FuzzyPair::InIng,
        "ian-iang" => FuzzyPair::IanIang,
        "uan-uang" => FuzzyPair::UanUang,
        _ => return None,
    })
}

fn theme_name(t: ThemeSetting) -> &'static str {
    match t {
        ThemeSetting::System => "system",
        ThemeSetting::Light => "light",
        ThemeSetting::Dark => "dark",
    }
}

/// The persisted script choice (C-40).
#[derive(Debug, Clone, PartialEq)]
pub struct UserState {
    pub script: Script,
}

/// Parses `state.toml` (C-40). Any problem gives E-15.
pub fn parse_state(text: &str) -> Result<UserState, CoreError> {
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| CoreError::state(format!("state.toml syntax: {e}")))?;
    let mut script = None;
    for (key, value) in &table {
        match key.as_str() {
            "schema" => {
                if value.as_integer() != Some(1) {
                    return Err(CoreError::state("state.toml schema must be 1"));
                }
            }
            "script" => {
                script = Some(match value.as_str() {
                    Some("simplified") => Script::Simplified,
                    Some("traditional") => Script::Traditional,
                    _ => {
                        return Err(CoreError::state(
                            "state.toml script must be \"simplified\" or \"traditional\"",
                        ));
                    }
                });
            }
            other => {
                return Err(CoreError::state(format!(
                    "unknown key `{other}` in state.toml"
                )));
            }
        }
    }
    match script {
        Some(script) => Ok(UserState { script }),
        None => Err(CoreError::state("state.toml has no script key")),
    }
}

/// Serialises the script choice (C-40).
pub fn state_to_toml(s: &UserState) -> String {
    let name = match s.script {
        Script::Simplified => "simplified",
        Script::Traditional => "traditional",
    };
    format!("schema = 1\nscript = \"{name}\"\n")
}

// ----------------------------------------------------------------------------- style (C-41, INV-19)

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

const DEFAULT_ACCENT: u32 = 0x0067C0;
const WHITE: u32 = 0xFFFFFF;
const BLACK: u32 = 0x000000;

fn rgb_hex(v: u32) -> Rgba {
    Rgba {
        r: (v >> 16) as u8,
        g: (v >> 8) as u8,
        b: v as u8,
        a: 255,
    }
}

/// The one built-in look (C-41). `accent` is the Windows accent colour, or the default blue.
pub fn style(theme: Theme, script: Script, accent: Option<Rgba>, font_size_pt: u8) -> Style {
    let (background, border, text, index) = match theme {
        Theme::Light => (0xFFFFFF, 0xD1D1D1, 0x1B1B1B, 0x6E6E6E),
        Theme::Dark => (0x2B2B2B, 0x454545, 0xF2F2F2, 0xA6A6A6),
    };
    let highlight_background = accent.unwrap_or_else(|| rgb_hex(DEFAULT_ACCENT));
    let highlight_text = if contrast_ratio(rgb_hex(WHITE), highlight_background)
        >= contrast_ratio(rgb_hex(BLACK), highlight_background)
    {
        rgb_hex(WHITE)
    } else {
        rgb_hex(BLACK)
    };
    Style {
        background: rgb_hex(background),
        border: rgb_hex(border),
        text: rgb_hex(text),
        index: rgb_hex(index),
        arrow: rgb_hex(index),
        highlight_background,
        highlight_text,
        corner_radius_dip: 8.0,
        highlight_radius_dip: 4.0,
        padding_h_dip: 10.0,
        padding_v_dip: 6.0,
        candidate_spacing_dip: 14.0,
        label_gap_dip: 4.0,
        border_width_dip: 1.0,
        shadow: true,
        font_family: match script {
            Script::Simplified => "Microsoft YaHei UI",
            Script::Traditional => "Microsoft JhengHei UI",
        },
        font_size_pt: if font_size_pt == 0 {
            12.0
        } else {
            f32::from(font_size_pt)
        },
        label_size_ratio: 0.85,
    }
}

/// WCAG 2.x relative-luminance contrast ratio.
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    fn linear(c: u8) -> f32 {
        let s = f32::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    fn luminance(c: Rgba) -> f32 {
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }
    let (x, y) = (luminance(a), luminance(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

// ----------------------------------------------------------------------------- host policy (C-44)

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

/// Result of reading a context's input scope (C-93, revision 4).
/// STUB added by the Phase 1.5 Reviewer for the revision 4 re-baseline; the Coder implements
/// `scopes_from_query` and must keep this public surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeQuery<'a> {
    Read(&'a [i32]),
    NotSet,
    Failed,
}

/// C-93: maps an input-scope query result to `HostTraits::scopes`. Never panics.
///
/// `Read` gives one kind per value, in order. `NotSet` gives no kinds (an ordinary field). `Failed` gives
/// `[Private]`, so an unreadable scope composes but never learns (INV-20, C-44).
pub fn scopes_from_query(q: ScopeQuery<'_>) -> Vec<ScopeKind> {
    match q {
        ScopeQuery::Read(values) => values.iter().map(|&v| scope_of_value(v)).collect(),
        ScopeQuery::NotSet => Vec::new(),
        ScopeQuery::Failed => vec![ScopeKind::Private],
    }
}

/// C-93: the kind of one `InputScope` value (the `IS_*` enumeration). Every other value, including negative
/// ones, is `Other`.
fn scope_of_value(v: i32) -> ScopeKind {
    match v {
        // IS_PASSWORD, IS_NUMERIC_PASSWORD
        31 | 63 => ScopeKind::Password,
        // IS_NUMERIC_PIN, IS_ALPHANUMERIC_PIN, IS_ALPHANUMERIC_PIN_SET
        64..=66 => ScopeKind::Pin,
        // IS_PRIVATE
        61 => ScopeKind::Private,
        _ => ScopeKind::Other,
    }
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

/// C-44: the first matching row wins.
pub fn host_policy(t: &HostTraits, config_learning: bool) -> HostPolicy {
    let has = |k: ScopeKind| t.scopes.contains(&k);
    let off = HostPolicy {
        composition: false,
        learning: false,
        user_layer: false,
        broker: BrokerAccess::None,
    };
    if has(ScopeKind::Password) || has(ScopeKind::Pin) || t.read_only {
        return off;
    }
    if t.secure_mode || t.integrity == Integrity::System {
        return HostPolicy {
            composition: true,
            ..off
        };
    }
    if t.app_container || matches!(t.integrity, Integrity::Low | Integrity::Untrusted) {
        return HostPolicy {
            composition: true,
            ..off
        };
    }
    if has(ScopeKind::Private) {
        return HostPolicy {
            composition: true,
            learning: false,
            user_layer: true,
            broker: BrokerAccess::Connect,
        };
    }
    match t.integrity {
        Integrity::High => HostPolicy {
            composition: true,
            learning: config_learning,
            user_layer: true,
            broker: BrokerAccess::Connect,
        },
        Integrity::Medium => HostPolicy {
            composition: true,
            learning: config_learning,
            user_layer: true,
            broker: BrokerAccess::ConnectOrLaunch,
        },
        // Unreachable for the table as written (every integrity level is covered above); the closed
        // answer is the most restrictive one.
        Integrity::Low | Integrity::Untrusted | Integrity::System => HostPolicy {
            composition: true,
            ..off
        },
    }
}

// ----------------------------------------------------------------------------- placement (C-43)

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

/// C-43: the top-left corner of a window of `size`, given the caret and the work area, in physical px.
pub fn place_candidate_window(
    caret: RectPx,
    size: SizePx,
    work_area: RectPx,
    gap: i32,
) -> (i32, i32) {
    let w_left = i64::from(work_area.left);
    let w_top = i64::from(work_area.top);
    let w_right = i64::from(work_area.right);
    let w_bottom = i64::from(work_area.bottom);
    let s_w = i64::from(size.w);
    let s_h = i64::from(size.h);
    let g = i64::from(gap);

    let x = if s_w > w_right - w_left {
        w_left
    } else {
        let max_x = w_right - s_w;
        i64::from(caret.left).max(w_left).min(max_x)
    };
    let below = i64::from(caret.bottom) + g;
    let y = if below + s_h <= w_bottom {
        below
    } else {
        let above = i64::from(caret.top) - g - s_h;
        if above >= w_top { above } else { w_top }
    };
    // A caret that sits wholly above the work area would otherwise leave the window above it. The
    // acceptance suite (core_policy c43_inside_work_area) requires y >= work.top whenever the window fits.
    let clamp = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    (clamp(x), clamp(y.max(w_top)))
}

// ----------------------------------------------------------------------------- Shift tap (C-89)

/// One raw key event as the TIP sees it (C-89).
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

const VK_SHIFT: u16 = 0x10;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const TAP_MAX_MS: u32 = 500;

fn is_shift(vk: u16) -> bool {
    matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

/// Detects a lone Shift tap (C-89). The state is the Shift key that went down and has not yet gone up,
/// with the time it went down.
#[derive(Debug, Default)]
pub struct ShiftTapDetector {
    pending: Option<(u16, u32)>,
}

impl ShiftTapDetector {
    pub fn new() -> ShiftTapDetector {
        ShiftTapDetector { pending: None }
    }

    /// Returns true exactly when this event completes a Shift tap (C-89).
    pub fn feed(&mut self, e: &RawKeyEvent) -> bool {
        // Auto-repeat of a Shift key is ignored entirely.
        if e.repeat && e.down && is_shift(e.vk) {
            return false;
        }
        match self.pending {
            Some((vk, went_down_at)) => {
                // Any other key event, or the other Shift, cancels the tap (C-89 rule 3).
                self.pending = None;
                if e.vk != vk || e.down {
                    return false;
                }
                let within = e.time_ms.wrapping_sub(went_down_at) <= TAP_MAX_MS;
                let clean_up = !e.ctrl && !e.alt && !e.win && !e.mouse_button_down;
                within && clean_up
            }
            None => {
                let clean_down = !e.ctrl && !e.alt && !e.win && !e.mouse_button_down;
                if is_shift(e.vk) && e.down && !e.repeat && clean_down {
                    self.pending = Some((e.vk, e.time_ms));
                }
                false
            }
        }
    }
}

// ----------------------------------------------------------------------------- FFI guard (C-45)

/// `E_FAIL`, returned when the guarded closure panics.
const E_FAIL: i32 = 0x8000_4005u32 as i32;

/// C-45: returns `f()`, or `E_FAIL` if `f` panics. No panic ever escapes.
pub fn ffi_guard<F: FnOnce() -> i32 + std::panic::UnwindSafe>(f: F) -> i32 {
    std::panic::catch_unwind(f).unwrap_or(E_FAIL)
}

// ----------------------------------------------------------------------------- revision 3 seams (G-2)

/// Which rect `resolve_caret` chose (C-90).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaretSource {
    Host,
    LastGood,
    OwnerFallback,
}

/// A rect is usable when it is not inverted, has positive height, and touches at least one monitor.
fn usable_host_rect(h: &RectPx, monitors: &[RectPx]) -> bool {
    h.left <= h.right
        && h.top < h.bottom
        && monitors.iter().any(|m| {
            h.left <= m.right && h.right >= m.left && h.top <= m.bottom && h.bottom >= m.top
        })
}

/// C-90: decides which caret rect C-72 uses. Never panics.
pub fn resolve_caret(
    host_rect: Option<RectPx>,
    monitors: &[RectPx],
    last_good: Option<RectPx>,
    owner_client: RectPx,
) -> (RectPx, CaretSource) {
    if let Some(h) = host_rect
        && usable_host_rect(&h, monitors)
    {
        return (h, CaretSource::Host);
    }
    if let Some(last) = last_good {
        return (last, CaretSource::LastGood);
    }
    (
        RectPx {
            left: owner_client.left,
            top: owner_client.bottom,
            right: owner_client.left,
            bottom: owner_client.bottom.saturating_add(1),
        },
        CaretSource::OwnerFallback,
    )
}

/// C-91: bounded FIFO that drops the oldest item when full.
#[derive(Debug)]
pub struct OutboundQueue<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> OutboundQueue<T> {
    /// A capacity of 0 is treated as 1.
    pub fn new(capacity: usize) -> Self {
        OutboundQueue {
            items: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    /// Appends `item`. On a full queue, removes and returns the oldest item first.
    pub fn push(&mut self, item: T) -> Option<T> {
        let evicted = if self.items.len() >= self.capacity {
            self.items.pop_front()
        } else {
            None
        };
        self.items.push_back(item);
        evicted
    }

    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Extra helper (not in the contract); clippy's `len_without_is_empty`.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// C-92: rate-limits reconnect attempts with an injected clock.
#[derive(Debug)]
pub struct RetryGate {
    interval_ms: u64,
    last: Option<u64>,
}

impl RetryGate {
    pub fn new(interval_ms: u64) -> RetryGate {
        RetryGate {
            interval_ms,
            last: None,
        }
    }

    /// True on the first call, and again once `interval_ms` has passed since the last true answer. A clock
    /// that goes backwards gives false and restarts the interval from `now_ms`.
    pub fn should_try(&mut self, now_ms: u64) -> bool {
        match self.last {
            None => {
                self.last = Some(now_ms);
                true
            }
            Some(prev) if now_ms < prev => {
                self.last = Some(now_ms);
                false
            }
            Some(prev) if now_ms >= prev.saturating_add(self.interval_ms) => {
                self.last = Some(now_ms);
                true
            }
            Some(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: u16, down: bool, time_ms: u32) -> RawKeyEvent {
        RawKeyEvent {
            vk,
            down,
            repeat: false,
            time_ms,
            ctrl: false,
            alt: false,
            win: false,
            mouse_button_down: false,
        }
    }

    #[test]
    fn a_quick_lone_shift_tap_is_detected_on_release() {
        let mut d = ShiftTapDetector::new();
        assert!(!d.feed(&key(VK_LSHIFT, true, 1000)));
        assert!(d.feed(&key(VK_LSHIFT, false, 1200)));
    }

    #[test]
    fn a_held_shift_is_not_a_tap() {
        let mut d = ShiftTapDetector::new();
        d.feed(&key(VK_RSHIFT, true, 0));
        assert!(!d.feed(&key(VK_RSHIFT, false, TAP_MAX_MS + 1)));
    }

    #[test]
    fn another_key_in_between_cancels_the_tap() {
        let mut d = ShiftTapDetector::new();
        d.feed(&key(VK_SHIFT, true, 0));
        assert!(!d.feed(&key(0x41, true, 50)));
        assert!(!d.feed(&key(VK_SHIFT, false, 100)));
    }

    #[test]
    fn a_modified_or_auto_repeated_shift_never_counts() {
        let mut d = ShiftTapDetector::new();
        let mut with_ctrl = key(VK_SHIFT, true, 0);
        with_ctrl.ctrl = true;
        d.feed(&with_ctrl);
        assert!(!d.feed(&key(VK_SHIFT, false, 100)));

        let mut repeating = key(VK_SHIFT, true, 0);
        repeating.repeat = true;
        assert!(!d.feed(&repeating));
        assert!(!d.feed(&key(VK_SHIFT, false, 100)));
    }

    #[test]
    fn outbound_queue_drops_the_oldest_item_when_full() {
        let mut q = OutboundQueue::new(2);
        assert!(q.is_empty());
        assert_eq!(q.push(1), None);
        assert_eq!(q.push(2), None);
        assert_eq!(q.push(3), Some(1));
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop(), Some(2));
        assert_eq!(q.pop(), Some(3));
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn a_zero_capacity_queue_holds_one_item() {
        let mut q = OutboundQueue::new(0);
        assert_eq!(q.push('a'), None);
        assert_eq!(q.push('b'), Some('a'));
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn retry_gate_allows_once_per_interval() {
        let mut g = RetryGate::new(1000);
        assert!(g.should_try(5_000));
        assert!(!g.should_try(5_999));
        assert!(g.should_try(6_000));
    }

    #[test]
    fn retry_gate_restarts_when_the_clock_goes_backwards() {
        let mut g = RetryGate::new(1000);
        assert!(g.should_try(10_000));
        assert!(
            !g.should_try(9_000),
            "a clock that goes back gives no retry"
        );
        assert!(!g.should_try(9_500));
        assert!(g.should_try(10_000));
    }

    #[test]
    fn contrast_ratio_is_symmetric_and_spans_black_on_white() {
        let black = Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let white = Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        let ratio = contrast_ratio(black, white);
        assert!(
            (ratio - 21.0).abs() < 0.01,
            "black on white is 21:1, got {ratio}"
        );
        assert!((contrast_ratio(white, black) - ratio).abs() < 1e-6);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn shift_tap_handles_u32_wraparound() {
        let mut d = ShiftTapDetector::new();
        assert!(!d.feed(&key(VK_LSHIFT, true, u32::MAX - 100)));
        assert!(d.feed(&key(VK_LSHIFT, false, 150)));
    }

    #[test]
    fn config_schema_error_includes_one_based_line_number() {
        let err = Config::parse("schema = 1\n\n[candidates]\npage_size = 99\n").unwrap_err();
        assert_eq!(err.code(), "E-14");
        let msg = err.to_string();
        assert!(msg.contains("line 4"), "expected line 4 in {msg}");
        assert!(msg.contains("page_size"), "expected key name in {msg}");
    }
}
