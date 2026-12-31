# design.md — RustPinyin: a Windows 11 Pinyin input method (TSF) in Rust

> **Tier:** Standard SDLC — Phase 1 (Architect), full feature path
> **Status:** APPROVED, revision 5. Revision 2 was approved by the user on 2026-12-05 ("Approve with defaults"), and the revision 3 amendment on 2026-12-05 ("Approve revision 3", including Q-13 with its default). The revision 4 amendment (the user's decisions on the Coder round 2 questions; see "What changed in revision 4") was approved by the user on 2026-12-05 ("Approve revision 4"). Revision 5 (release 0.1.2; see "What changed in revision 5") was approved by the user on 2026-12-31 ("計劃核準"), with the defaults for Q-14 and Q-15. **Revision 6 (release 0.1.2; see "What changed in revision 6") is AWAITING USER APPROVAL.** The text below already contains it; until it is approved, revision 5 is the approved contract.
> **Date:** 2026-12-05; revisions 5 and 6 drafted 2026-12-31
> **Original request (verbatim):** "Windows 11 Pinyin input method in Rust (TSF), with features like Google Pinyin 2: full and double pinyin, candidate window, learned user dictionary, optional word lists, skins, and settings app"
> **Revision 2: the user's changes (verbatim):** "1. I want this to be an open source, first will only put on my github, later might think to put on the microsoft store. 2. full pinyin only 3. no special skin, just japanese style. 4. no special word list, just system dictionary is fine plus learned user dictionary 5. change between simplification and traditional by quick key. 6. no app is display on the screen. 7. user can only use shift to change ENG or CH and SH+CTRL+F to change between simplification and traditional. 8. when typing as chineese, use chineese punctuation and english be english punctuation."
> **Clarifications the user chose:** Item 6 means no Settings app and no toolbar: only the candidate window appears, and only while typing. Any remaining options live in a config file. Item 3 means one built-in look, horizontal, clean and minimal, similar in feel to the Windows Japanese IME, following light and dark mode. There is no skin format, and no Microsoft branding or assets are copied.

### What changed from revision 1

| Revision 1 | Revision 2 |
|---|---|
| Shuangpin (Microsoft, Xiaohe, Ziranma) and Appendix S | **Removed.** Full pinyin only |
| Skin file format, validation, user skins | **Removed.** One built-in horizontal style with light and dark themes (C-41) |
| CC-CEDICT optional word list | **Removed.** System lexicon + learned user dictionary only |
| Slint Settings app | **Removed.** Options are in `config.toml`, edited by hand. User-dictionary chores go through a small console tool, `rpy-ctl` (Q-10) |
| Mode button / language-bar item, Ctrl+`.` punctuation toggle, `ITfFnConfigure` | **Removed.** No UI except the candidate window (C-69) |
| Vertical layout, configurable paging keys, punctuation toggle | **Removed.** Horizontal only, fixed paging keys, punctuation follows the mode |
| — | **Added:** Simplified/Traditional output toggled with Ctrl+Shift+F, using OpenCC data (Apache-2.0), persisted per user (C-18, C-19, C-25, C-40, C-54, C-60) |
| — | **Added:** exact rule for telling a Shift tap from Shift held with other keys (C-17, C-89) |
| Clause and error IDs | **Renumbered from scratch.** Revision 1 IDs are retired and must not be referenced. Clauses run C-01–C-89 and are unique, but are not in strict reading order: C-80–C-83 (`rpy-ctl`) sit in A.5 and C-89 (the Shift-tap rule) sits in A.4. Errors run E-01–E-30 and invariants INV-01–INV-19 |

### What changed in revision 3 (Phase 1.5 feedback; approved by the user on 2026-12-05)

| Gap | Change |
|---|---|
| **G-1** Error IDs are not visible through the API | **Accepted, with one adjustment.** A.1 now requires a `code()` method returning the A.11 ID on every public error type, `Display` text that names the offending key for E-14, and fixed derive rules. The adjustment: error types derive only `Debug`, not `Clone` or `PartialEq`, because they can wrap `std::io::Error`, which is neither. Types that contain an error value (`LineError`, `ImportReport`) therefore derive only `Debug`. `Response::Error.code` carries the same `"E-xx"` string |
| **G-2** Clauses that cannot be triggered without fault injection or hardware | Decided item by item; see B.7a. Three items get **pure-function seams** in `rpy-core`: C-90 caret fallback (E-27), C-91 outbound queue, C-92 retry gate (both for C-65). Everything else is **verified outside the acceptance suite** by Auditor review plus a manual check. **No fault-injection seam is added to any binary**, so nothing can be switched on in a release build |
| Ranking (C-10, C-11) | Clarified: only the relative orders the clauses state are contractual. Absolute scores are not |
| `load_config` | Clarified: a missing file returns `Ok(Config::default())`. An existing file that cannot be read, or is not UTF-8, gives E-13 (whose meaning is widened to match) |
| `rpy-dictc` | Defined its metadata (`id`, `license`, `source`), an optional `--source` flag, and its exit codes: 0 success, 1 data or I/O error, 2 usage error (C-28) |
| Line numbers | All line numbers are 1-based, and a header line counts as line 1 (A.1) |
| Pipe name override | `rpy-ctl` (and only `rpy-ctl`) honours the `RPY_PIPE_NAME` environment variable. Tests use `default_pipe_name()` plus a unique suffix (C-80) |
| Rate limit | A `Learn` over the limit gets `Response::Error{"E-18"}`, is not stored, and is counted (C-49, E-18) |
| Borderline syllables (C-03, C-04) | Only clear-cut cases are contractual. The tests assert only those |
| `has_prefix` | Defined: true when some entry has at least `pattern.len()` syllables and its first `pattern.len()` syllables match the pattern element by element |
| `rpy-ctl` config dir | `rpy-ctl` has no config-directory override flag |
| Binary locations in tests | `RPY_BIN_DIR`, defaulting to `<workspace root>/target/release` (B.7) |
| Stub rules | The Reviewer's stubs at the baseline commit are normative for public signatures, derives and `code()` methods. The Coder must not add `#[must_use]` to contracted functions (A.1) |

New IDs: C-90, C-91, C-92. No ID was retired or reused.

### What changed in revision 4 (Coder round 2 questions, decided by the user; approved by the user on 2026-12-05)

| # | User decision (verbatim) | Change |
|---|---|---|
| 1 | "Direct2D (Recommended)" | **No design change.** B.1 already pins Direct2D + DirectWrite; the Coder's different renderer is a deviation to fix. B.1 now names the `windows` crate features this needs: `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_DirectWrite`, `Win32_Graphics_Dxgi_Common` and `Win32_Graphics_Gdi` |
| 2 | "Compose, don't learn (Recommended)" | An input scope the TIP cannot read is treated as **private**: it composes normally, learns nothing, and sends no `Learn` records. **New C-93** adds `ScopeQuery` and `scopes_from_query` to `rpy-core`, a pure mapping in which a failed query yields `[Private]`. **C-44** gains a note, **C-58** must use C-93, and **new INV-20** states the guarantee. INV-16 is unchanged |
| 3 | "Drop both from design (Recommended)" | `thiserror` and `embed-resource` are removed from B.1 and the allowed dependencies. Error types use hand-written `Display`/`Error` impls whose text has the form `E-xx: detail`. `rpy-tip`'s `build.rs` runs `rc.exe` from Windows SDK 10.0.26100.0 to compile the icon and version resource, and passes the `.def` file to the linker for the DLL exports |
| 4 | "Build in CI only (Recommended)" | The MSI is built only by a GitHub Actions job on `windows-2025`, with the .NET SDK and WiX 7.0.1 installed as a dotnet tool, not on the developer PC (B.8). The `task.md` installer item becomes "WiX sources + CI build job" |
| — | (recorded, no decision needed) | **C-28 note:** dict lines whose syllables are well-formed but outside the C-01 inventory are skipped and counted, not treated as E-30; essay-only words with no settled reading are dropped and counted. Today's data: about 193k essay-only words dropped, 44 dict lines skipped |

New IDs: C-93, INV-20. Changed: C-28 (note only), C-44 (note), C-58. No ID was retired or reused.

### What changed in revision 5 (release 0.1.2; approved by the user on 2026-12-31)

The user asked for two things: Simplified mode must output Simplified, and common words that contain a character with several readings must be available. The user approved both approaches; the details below are the Architect's.

| Topic | Change |
|---|---|
| Storage | Revisions 1–4 assumed Simplified storage, but the shipped lexicon holds Traditional text in Taiwan forms. The contract now says so. Text is stored and learned as **source text** (A.1) and converted only for display. Changed: C-10, C-11, C-14, C-15, C-29 (wording) |
| Simplified output | **New C-94:** Simplified mode converts source text with OpenCC Traditional-to-Simplified data. 著 is resolved by its reading: `zhu` stays 著 (著作), any other reading gives 着 (看着) |
| Traditional output | **C-19, new C-95:** Traditional mode shows source text as stored. Only a word that holds a Simplified-only character (an imported 发展, for example) still goes through `s2t`. This ends errors such as 證明瞭, 傢夥, 幹擾 and 幹預 |
| Missing words | **New C-96:** readings under 5% are ignored when deriving readings of essay-only words. If several common readings remain, each combination is included, at most 8 per word, and less likely readings get a lower weight |
| Spelling pairs in the essay | **New C-97:** the Taiwan table gains six rows (among them 覈→核). When the essay gives 于是 and 於是 the same weight, the Traditional spelling ranks first. No word is dropped: an automatic drop would also delete valid words such as 公布, and 考核 in favour of 考覈 |
| Files | A second converter, `t2s.rpyconv`, ships beside `s2t.rpyconv`. Changed: A.2 and A.3 signatures, C-18, C-25, C-27, C-28, C-66, C-84, B.1a, B.4 |
| Limits | C-24 stays at 20 ms p99, now with both converters loaded. **New C-98** limits file sizes, MSI size and lexicon load time |
| Upgrade and downgrade | **New C-100:** no store, protocol or file-format change, so 0.1.1 and 0.1.2 parts work together and a downgrade keeps every learned word |
| Release checksum | **New C-99:** the `.sha256` file has LF line endings |
| Invariants | INV-07 and INV-18 reworded for source text (INV-08 already covers `to_simplified`, as "every later conversion"). **New INV-21, INV-22** |

Unchanged on purpose: the default script, `state.toml`, `config.toml`, the hotkeys, the error taxonomy (no new error; E-04 also covers a converter for the wrong direction), and C-22, C-31, C-35, C-40, C-54 and C-60. No mode, setting or Hong Kong variant is added.

New IDs: C-94 to C-100, INV-21, INV-22, J-10, D-12. No ID was retired or reused.

### What changed in revision 6 (release 0.1.2; awaiting user approval)

After revision 5 was approved, the user asked for low memory use: "因為chrome的記憶體用量也很多，我想讓這個輸入法能夠輕量化". Memory per app must therefore go down compared with 0.1.1, not up. This replaces the Q-15 default. The Reviewer also found three gaps in revision 5.

| Topic | Change |
|---|---|
| Memory per app | **New C-101:** the system lexicon and both converters together keep at most 16 MiB, and loading them never needs more than 40 MiB. For comparison, the coordinator measured 31.3 MiB kept and a 43.5 MiB peak for the 0.1.1 lexicon alone, and 64.3 MiB kept if the larger lexicon used the 0.1.1 structure |
| Several windows in one app | **New C-102:** all TIP instances in a process share one copy, which is freed when the last one deactivates. In 0.1.1 each UI thread loads its own |
| Same candidates | **New INV-23:** the compact form must return exactly the entries that the pattern rule describes |
| Files on disk | Unchanged: format version 1 (C-100), read into memory, not mapped (**new D-13**). B.1 and B.2 still named `memmap2`, which 0.1.1 had removed; corrected |
| `verify_checksum` | C-27 clarified: the checksum is verified while loading, so no copy of the file has to be kept |
| INV-21 | Reworded. It was false for five words, because the OpenCC data itself outputs such a character for them. Those five are now a closed list |
| C-96 | Defined: a weight without `%`, and the case where every kept reading has share 0 |

New IDs: R-13, C-101, C-102, INV-23, D-13. Changed: C-27, C-66 (pointer), C-96, INV-21, D-03 (note), B.1, B.2, B.5, B.7, B.7a, Q-15. No ID was retired or reused.

---

## 0. Scope

### 0.1 Milestones

**M1, this feature (Q-01 confirms the cut):**
- A TSF text service DLL for **x64** processes on Windows 11 (build 22000 or later). It works in Win32, WinUI/UWP and AppContainer hosts.
- **Full pinyin:** `'` separator, initials-only abbreviation (`bj` gives 北京), 11 fuzzy pairs, a sentence candidate built from single words, ranking, paging, picking a word for part of the input and learning the resulting phrase.
- **Hotkeys:** Shift tap switches Chinese/English; Ctrl+Shift+F switches Simplified/Traditional. Punctuation follows the mode.
- **Dictionaries:** a system lexicon (Rime luna-pinyin + essay, LGPL-3.0) and a learned user dictionary (learn, delete an entry, import, export, clear, backups, recovery from corruption).
- **Candidate window:** one horizontal row, flat and minimal, light and dark themes, never activated, follows the caret, per-monitor DPI, multi-monitor, accessible through UI Automation (UIA), and supports the UI-element protocol.
- **Processes:** a per-user broker with no window (the only writer of user data), `config.toml` for the few options, and a console tool `rpy-ctl` for user-dictionary import, export and clear.
- **Packaging:** a per-machine MSI built with WiX and published as a GitHub release, unsigned or self-signed (Q-05, resolved).

**Later milestones (not in this feature):**
- **M2:** x86 (32-bit apps) and ARM64/ARM64EC DLLs; opt-in read-only sharing of the user dictionary with sandboxed hosts; Taiwan and Hong Kong Traditional variants (OpenCC `s2tw`/`s2hk`); moving the candidate window out from under the touch keyboard; Windows search integration.
- **M3, Microsoft Store listing:** the signed MSI submitted through Partner Center's MSI/EXE path (B.8 lists what this needs).
- **Possible future ideas only, not planned:** shuangpin, a bigram sentence model, prediction (联想), a symbol panel.

**Out of scope for every milestone:** cloud candidates, telemetry, and any network access from the TIP, the broker or `rpy-ctl`.

### 0.2 Requirements and the clauses that cover them

| Req | Requirement | Clauses |
|-----|-------------|---------|
| R-01 | A TSF text service in Rust that loads in every kind of host (Win32, UWP/WinUI, AppContainer) | C-55–C-69, C-84–C-87, INV-14, INV-15 |
| R-02 | Full pinyin, with segmentation, fuzzy options, ranking, paging and selection keys | C-01–C-15, C-20–C-24 |
| R-03 | Candidate window: horizontal, Japanese-IME-like minimal style, follows light and dark | C-41–C-43, C-70–C-79, INV-19 |
| R-04 | Learned user dictionary (frequency and recency, import, export, clear) | C-14, C-15, C-22, C-29–C-36, C-47–C-53, C-80 |
| R-05 | System dictionary only (no optional word lists), including common words with multi-reading characters | C-26–C-28, C-66, C-96–C-98 |
| R-06 | Simplified/Traditional output, switched with Ctrl+Shift+F | C-18, C-19, C-25, C-40, C-54, C-60, C-94, C-95, C-97, INV-18, INV-21, INV-22 |
| R-07 | The only user controls are a Shift tap (Chinese/English) and Ctrl+Shift+F (Simplified/Traditional) | C-17, C-89, C-59, C-60, C-69 |
| R-08 | Chinese punctuation in Chinese mode, English punctuation in English mode | C-16 |
| R-09 | No app or toolbar on screen; options in a config file | C-37–C-39, C-69, C-80–C-83 |
| R-10 | Privacy: password fields, no learning where it is not allowed, no network, no logging of typed text | C-44, C-63, C-93, INV-10–INV-13, INV-16, INV-20 |
| R-11 | Install, uninstall, registration; open source on GitHub, Store later | C-55–C-57, C-84–C-88, C-99, C-100, B.8 |
| R-12 | Robustness: never crash the host; handle corrupt data | C-23, C-27, C-32, C-45, C-68, INV-04, INV-08, INV-09 |
| R-13 | Lightweight: low memory use in every app that loads the input method (revision 6) | C-98, C-101, C-102, INV-23 |

---

# Section A — Contracts

## A.1 Conventions

- **Crates (package names are part of the contract; the acceptance tests `use` them):**
  - `rpy-engine` (lib `rpy_engine`)
  - `rpy-dict` (lib `rpy_dict`, feature `store`)
  - `rpy-core` (lib `rpy_core`)
  - `rpy-broker` (lib `rpy_broker` + bin `rpy-broker`)
  - `rpy-tip` (crate types `cdylib` + `rlib`, lib `rpy_tip`, DLL `rpy_tip.dll`)
  - `rpy-ctl` (bin, console)
  - `rpy-dictc` (bin, build tool)
- The signatures below are **the public surface the tests compile against**. The Coder may add private items and extra public helpers, but must not change or remove these. Type names are normative; field order is not.
- "Must not panic" means the function returns normally for every input. Errors are values from the closed taxonomy in A.11.
- Lengths are in Rust `char`s unless stated otherwise. Times are Unix seconds (`u64`).
- **Line numbers are 1-based** everywhere: `LineError.line`, E-10, E-13/E-14 reports, E-30, `Response::Imported.first_errors`, `rpy-ctl` output. A header line counts as line 1.
- **Error identification (revision 3, G-1).**
  - Every public error type (`EngineError`, `DictError`, `CoreError`, `IpcError`, `BrokerError`) has `pub fn code(&self) -> &'static str`, which returns the A.11 ID exactly as written there, for example `"E-14"`.
  - Each also implements `std::fmt::Display` and `std::error::Error`. Its fields are private and its shape is the Coder's choice.
  - The `Display` text of E-14 contains the name of the offending config key (for example `page_size`), and E-13/E-14 include the 1-based line when one is known.
  - Over IPC, `Response::Error { code }` carries the same `"E-xx"` string.
- **Derives (revision 3, G-1).**
  - Public data structs derive `Debug, Clone, PartialEq`.
  - Public enums derive `Debug, Clone, Copy, PartialEq, Eq, Hash`, except enums that hold non-`Copy` data (for example `SyllablePattern`, `Request`, `Response`), which derive `Debug, Clone, PartialEq` (and `Eq` where every field allows it).
  - `Syllable` additionally derives `PartialOrd, Ord`.
  - Error types derive only `Debug`. Any type that contains an error value (`LineError`, `ImportReport`) derives only `Debug`.
  - Handles and services (`Engine`, `UserStore`, `CompiledLexicon`, `CompiledConverter`, `Client`, `BrokerHandle`, `ShiftTapDetector`, `OutboundQueue`, `RetryGate`) need no derives beyond what their stubs show.
  - Where the Reviewer's stub at the baseline commit shows a more specific derive list, the stub is normative.
- **Stub rules for the Coder.** Keep every public signature, derive and `code()` method in the baseline stubs under `crates/`. Do not add `#[must_use]` to contracted functions or types. Replace the `todo!()` bodies; private items and extra public helpers are allowed.
- **Source text and displayed text (revision 5).** "Source text" is text as stored in the lexicons, the user store and the session overlay. The shipped lexicon holds Traditional text in Taiwan forms. User entries may be in either script. "Displayed text" is what the user sees: source text rendered for the current script by C-94 (Simplified) or C-19 (Traditional).

## A.2 `rpy-engine` — pure Rust input engine (no Windows dependency)

```rust
pub struct Syllable(/* opaque, Copy, Eq, Ord, Hash */);
impl Syllable {
    pub fn parse(s: &str) -> Option<Syllable>;   // canonical toneless spelling, ü written "v"; also accepts "lue"/"nue"
    pub fn as_str(self) -> &'static str;
    pub fn initial(self) -> Initial;
    pub fn all() -> &'static [Syllable];
}
pub enum Initial { B, P, M, F, D, T, N, L, G, K, H, J, Q, X, Zh, Ch, Sh, R, Z, C, S, Y, W, Zero }
pub enum FuzzyPair { ZZh, CCh, SSh, LN, FH, RL, AnAng, EnEng, InIng, IanIang, UanUang }

pub struct EngineConfig {
    pub fuzzy: Vec<FuzzyPair>,   // duplicates ignored; default empty
    pub abbreviation: bool,      // default false
    pub page_size: u8,           // 3..=9, default 5
}
impl Default for EngineConfig;

pub struct LexEntry { pub text: String, pub syllables: Vec<Syllable>, pub weight: u32, pub last_used: Option<u64> }
impl LexEntry { pub fn parse(text: &str, pinyin: &str, weight: u32) -> Result<LexEntry, EngineError>; }

pub enum SyllablePattern { AnyOf(Vec<Syllable>), Initial(Initial) }
pub trait LexiconSource: Send + Sync {
    fn kind(&self) -> SourceKind;
    fn lookup(&self, pattern: &[SyllablePattern], out: &mut Vec<LexEntry>);
    /// True when some entry has at least pattern.len() syllables and its first pattern.len()
    /// syllables match pattern element by element (an entry of exactly pattern.len() counts).
    fn has_prefix(&self, pattern: &[SyllablePattern]) -> bool;
}
pub trait ScriptConverter: Send + Sync {
    fn to_traditional(&self, simplified: &str) -> String;
    /// C-95: true when the text holds a Simplified-only character. The provided body is used by MemoryConverter.
    fn is_simplified(&self, text: &str) -> bool { self.to_traditional(text) != text }
}
pub trait SimplifiedConverter: Send + Sync {          // revision 5
    fn to_simplified(&self, traditional: &str) -> String;
}
pub struct MemoryLexicon;
impl MemoryLexicon { pub fn new(kind: SourceKind, entries: Vec<LexEntry>) -> MemoryLexicon; }
pub struct MemoryConverter;   // test implementation using the C-25 algorithm; implements both converter traits
impl MemoryConverter { pub fn new(phrases: Vec<(String, String)>, chars: Vec<(char, char)>) -> MemoryConverter; }

pub enum SourceKind { System, User, Sentence, Literal }
pub struct LexiconSet {
    pub system: Option<Arc<dyn LexiconSource>>,
    pub user: Option<Arc<dyn LexiconSource>>,
    pub converter: Option<Arc<dyn ScriptConverter>>,        // Simplified to Traditional (s2t)
    pub simplifier: Option<Arc<dyn SimplifiedConverter>>,   // Traditional to Simplified (t2s), revision 5
}

pub enum Key { Letter(char), Digit(u8), Punct(char), Space, Enter, Escape, Backspace, Delete, Tab,
               Left, Right, Up, Down, PageUp, PageDown, Home, End, ShiftTap, Other }
pub struct KeyEvent { pub key: Key, pub shift: bool, pub ctrl: bool, pub alt: bool }
pub enum InputMode { Chinese, English }
pub enum Script { Simplified, Traditional }

pub struct LearnRecord { pub text: String, pub syllables: Vec<Syllable> }   // text is source text, never displayed text
pub struct KeyOutcome { pub handled: bool, pub commit: Option<String>, pub learn: Option<LearnRecord>,
                        pub forget: Option<LearnRecord>, pub changed: bool }
pub struct CandidateView { pub text: String /* displayed */, pub label: String, pub source: SourceKind, pub covers_all: bool }
pub struct CompositionView {
    pub composing: bool,
    pub inline_text: String,            // displayed text of the selected prefix + remaining raw input as typed
    pub candidates: Vec<CandidateView>, // current page only
    pub highlighted: usize,
    pub page: usize,
    pub has_prev_page: bool,
    pub has_next_page: bool,
}

pub struct SyllableEdge { pub start: usize, pub end: usize, pub pattern: SyllablePattern, pub fuzzy: bool, pub partial: bool }
pub fn syllable_graph(input: &str, fuzzy: &[FuzzyPair], abbreviation: bool) -> Vec<SyllableEdge>;
pub fn chinese_punctuation(c: char) -> Option<&'static str>;   // the C-16 table without quote alternation

pub struct Engine;
impl Engine {
    pub fn new(config: EngineConfig, sources: LexiconSet) -> Result<Engine, EngineError>;
    pub fn set_config(&mut self, config: EngineConfig) -> Result<(), EngineError>;
    pub fn set_sources(&mut self, sources: LexiconSet);
    pub fn set_learning(&mut self, enabled: bool);
    pub fn mode(&self) -> InputMode;
    pub fn set_mode(&mut self, mode: InputMode);
    pub fn script(&self) -> Script;
    pub fn set_script(&mut self, script: Script);
    pub fn would_handle(&self, key: &KeyEvent) -> bool;
    pub fn handle_key(&mut self, key: &KeyEvent) -> KeyOutcome;
    pub fn select(&mut self, index_on_page: usize) -> KeyOutcome;
    pub fn page(&mut self, forward: bool) -> KeyOutcome;
    pub fn reset(&mut self);
    pub fn view(&self) -> CompositionView;
}
```

- **C-01 Syllable inventory.** `Syllable::all()` is the standard Hanyu Pinyin syllable table without tones (GB/T 16159), plus `er`. It excludes the interjection-only syllables `m`, `n`, `ng`, `hm`, `hng` and `ê`. ü is written `v` after l and n (`lv`, `lve`, `nv`, `nve`) and `u` after j, q, x and y. `parse` accepts exactly the inventory, plus `lue` and `nue` as other spellings of `lve` and `nve`. Anything else returns `None`, including uppercase and tone digits.
- **C-02 Syllable graph.** For every span `input[i..j]` that spells a syllable, `syllable_graph` returns an edge `AnyOf([s])` with `fuzzy=false`. When `abbreviation` is true, it also returns an `Initial` edge for every span that is an initial: one letter from `bpmfdtnlgkhjqxrzcsyw`, or `zh`, `ch` or `sh`.
- **C-03 Partial last syllable.** If the input ends with a span `input[i..]` that is a proper prefix of at least one syllable but is not itself a syllable or an initial, the graph has an edge to the end with `partial=true` and `AnyOf` set to every syllable starting with that prefix. Example: `zhon` gives an edge for `zhong`.
- **C-04 Separator.** `'` is a forced boundary: no edge spans it. A leading `'` or a repeated `'` is accepted and ignored. Each `'` stays in `inline_text`.
- **C-05 Fuzzy pairs.** For each enabled pair, a syllable spelled with either side also matches the other side, when the result is in the inventory. The extra syllables join the same span's `AnyOf` and set `fuzzy=true`. Initial pairs: z/zh, c/ch, s/sh, l/n, f/h, r/l. Final pairs: an/ang, en/eng, in/ing, ian/iang, uan/uang.
- **Note on C-03 and C-04.** Only clear-cut cases are contractual: a span that is unambiguously a proper prefix of an inventory syllable (C-03), and `'` placement (C-04). How borderline spans are split, where a syllable and an initial-plus-partial reading compete, is the Coder's choice, provided C-02 and C-10 hold.
- **C-06 Graph bounds.** `syllable_graph` never panics, accepts up to 64 chars, and returns edges sorted by `(start, end)`. Characters other than `a..=z` and `'` produce no edges.
- **C-07 Starting a composition.** In Chinese mode, while idle, `Letter(c)` with `c` in `a..=z` and no Ctrl or Alt starts a composition. An uppercase `Letter` while idle is not handled. In English mode no key is handled except `ShiftTap` (C-17).
- **C-08 Editing.** While composing: a lowercase letter or `'` is appended to the raw input, and an uppercase letter is appended as a literal segment. `Backspace` removes the last raw char; when the raw input is empty but part of the input has been converted (C-14), it undoes the latest partial selection. When nothing is left, the composition ends with no commit. Raw input is capped at 64 chars; extra chars are handled and ignored.
- **C-09 Candidate list.** The list is: (1) the whole-input candidate (C-10); then (2) every distinct lexicon word matched by a path of edges starting at the first unconverted position, ordered by C-11. Duplicates are removed by **displayed** text, keeping the higher-ranked one. The list holds at least the first 200 candidates when that many exist.
  - **Note (revision 5).** Several source texts can display the same Simplified text (後 and 后 both show 后). Ranking comes first, then duplicates are removed. The survivor's source text, syllables and `source` are the ones used for selection, learning and forgetting. Entries with the same source text but different syllables are duplicates only if their displayed text is equal (著 can show as 着 or 著, C-94).
- **C-10 Whole-input (sentence) candidate.** Candidate #1 covers the whole remaining input (`covers_all=true`). It is the best-scoring path of lexicon words, with literal raw text for spans no word matches. Its source is the word's source if the path is one word, `Sentence` if it is several words, and `Literal` if no word matched. Tie-break rules:
  1. Among paths whose words all have equal weight, fewer words win.
  2. If still tied, fewer fuzzy, abbreviation or partial edges win.
  3. If still tied, the lower source text in code-point order wins.

  Only these relative orders are contractual (this note also applies to C-11). The scoring function and absolute scores are the Coder's choice.
- **C-11 Ranking.** The rest of the list is ordered by these rules, in order:
  1. Input chars covered, most first.
  2. For equal coverage: entries learned in this engine session (newest first), then user-layer entries by `last_used` (newest first), then system entries by `weight` (highest first).
  3. A match with no fuzzy, abbreviation or partial edge comes before one with any.
  4. Source text in code-point order.

  Exception: if a session-learned or user entry covers the whole input, the most recently learned such entry is candidate #1, ahead of the sentence candidate (INV-07).
- **C-12 Paging and highlight.** A page shows at most `page_size` candidates, labelled `"1"`..`"9"`. The highlight goes back to index 0 of page 0 whenever the list changes.
  - Next page: `PageDown`, `/` or `Down`. Previous page: `PageUp`, `.` or `Up`.
  - `Left` and `Right` move the highlight; moving past either end of a page continues onto the neighbouring page.
  - Paging past the first or last page is handled and does nothing.
- **C-13 Selection and commit keys (while composing).**
  - `Digit(k)` with `1 <= k <=` the number of candidates on the page selects candidate k. Any other digit is handled and does nothing.
  - `Space` selects the highlighted candidate.
  - `Enter` commits `inline_text` as shown, with no learning.
  - `Escape` ends the composition and commits nothing.
  - `Tab`, `Home`, `End` and `Delete` without Ctrl are handled and do nothing.
  - Keys with Ctrl or Alt are not handled (except C-15), and the composition is left unchanged.
- **C-14 Partial selection and phrase building.** Selecting a candidate that does not cover the whole remaining input converts that part:
  - Its displayed text becomes the selected prefix, the raw input it covered is consumed, and the candidates are computed again for the rest.
  - When nothing remains, the concatenated **displayed** texts are committed. What is committed is exactly what was shown (INV-18).
  - The commit learns one `LearnRecord`: the concatenated **source** texts with the syllables of the selected entries, in order (subject to C-15). Example: picking 发展 in Simplified mode commits 发展 and learns the lexicon's 發展.
- **C-15 Learning records.** A commit made by selecting candidates produces `learn = Some(record)` only if:
  - learning is enabled (`set_learning(true)`; the default is false);
  - the source text is 1..=32 chars;
  - no part of it came from a `Literal` segment;
  - every syllable is in the inventory.

  Commits by `Enter`, by `ShiftTap`, and of punctuation never learn. `Ctrl+Delete` while composing, with a highlighted candidate whose source is `User` or session-learned, removes it from the session overlay and returns `forget = Some(record)` (source text). On any other candidate it is handled and does nothing. If another learned entry displays the same text (後面 and 后面 in Simplified), it then takes the removed one's place; a second `Ctrl+Delete` removes that one.
- **C-16 Punctuation follows the mode.**
  - **Chinese mode, idle:** these `Punct` chars are handled and committed straight away as `chinese_punctuation` maps them: `,`→`，` `.`→`。` `?`→`？` `!`→`！` `;`→`；` `:`→`：` `(`→`（` `)`→`）` `<`→`《` `>`→`》` `[`→`【` `]`→`】` `\`→`、` `^`→`……` `_`→`——` `$`→`￥` `~`→`～` `` ` ``→`·`.
  - **Quotes:** `"` alternates `“` and `”`, and `'` alternates `‘` and `’`, each starting with the opening mark. The alternation state is kept per engine.
  - **Chinese mode, composing:** a mapped punctuation key (other than `.`, `/` and `'`, which C-04 and C-12 use) commits the highlighted candidate (with learning per C-15) followed by the mapped text, as one `commit`.
  - **Other keys:** punctuation not in the table is not handled.
  - **English mode:** no punctuation is handled, so the host receives the ASCII char.
  - **Script:** punctuation is the same in Simplified and Traditional.
- **C-17 Chinese/English switch.** `ShiftTap` toggles the mode. If a composition is in progress, the toggle first commits `inline_text` as shown, with no learning, and then switches. A new engine starts in Chinese mode. `set_mode` switches without committing and drops any composition.
- **C-18 Script switch.** `set_script` changes the script and does not end a composition: the candidate texts and the selected prefix in `inline_text` are re-rendered in the new script, and the highlight and page are kept. A new engine starts in `Simplified`. If the converter the script needs is missing (`converter = None` in Traditional, `simplifier = None` in Simplified), source text is shown unconverted (the TIP reports the failure, see C-66).
- **C-19 Traditional output (revision 5).** With `Script::Traditional`, source text is displayed **as stored**, with one exception: words for which `converter.is_simplified` is true (C-95) are displayed as `converter.to_traditional(source)`. Consecutive lexicon words of that kind convert as one run; a word that is not of that kind is never part of a run. Literal segments are not converted.
  - With the shipped data, 證明了, 傢伙, 干擾, 干預, 考核, 公里 and 皇后 are displayed unchanged, and an imported 发展 is displayed as 發展.
  - An imported word without a Simplified-only character (C-95), such as 于是 or 看着, stays as it is.
  - Every learned or imported entry is offered in both scripts, whichever script it was learned in.
- **C-20 would_handle.** `would_handle(k)` returns exactly the `handled` value that `handle_key(k)` would return in the current state, and changes nothing.
- **C-21 Configuration changes.** `set_config` validates (E-01). On success it applies the config and drops any composition with no commit; on failure the engine is unchanged. `set_sources` applies from the next composition. `Engine::new` fails only with E-01. An empty `LexiconSet` is valid (every candidate is then literal).
- **C-22 Session overlay.** Every `LearnRecord` emitted is added to an in-memory overlay straight away and ranks per C-11. `set_sources` keeps the overlay, but drops entries that the new user layer already holds with an equal or newer `last_used` position.
- **C-23 Robustness.** No `Engine` method panics for any sequence of key events, configs, scripts or sources. At most 10,000 entries are considered per lookup.
- **C-24 Latency.** In a release build on the CI reference runner, with the full system lexicon and both converters loaded, in either script, `handle_key` returns in ≤ 20 ms at p99 for inputs of up to 32 chars. (Revision 5: the limit is unchanged. It must be measured again with the C-96 lexicon.)
- **C-25 Conversion algorithm.** `to_traditional` and `to_simplified` follow the same rule, each with its own tables. The conversion scans left to right. At each position it takes the longest key in the phrase table that matches there and emits that key's first value. If no phrase matches, it maps the char through the character table (first value) or, if the char is not in the table, keeps it unchanged. `MemoryConverter` and the compiled converter (C-27) both follow this rule. The output never panics, and every char that is in neither table is preserved, in the same order.
- **C-94 Simplified output (revision 5).** With `Script::Simplified` and a `simplifier`, displayed text is made from source text in two steps:
  1. **著 by reading.** In a word with exactly one syllable per char, each 著 whose own syllable is not `zhu` becomes 着. A 著 read `zhu` stays 著. In a word where the counts differ (possible only for imports), 著 is left alone. The word's stored syllables decide, not the letters typed.
  2. The result goes through `simplifier.to_simplified` (C-25). Consecutive lexicon words convert as one run. Literal segments are not converted.

  Examples with the shipped data: 看著 `kan zhe` → 看着, 著急 `zhao ji` → 着急, 著作 `zhu zuo` → 著作, 著名 `zhu ming` → 著名, 發展 → 发展, 後 → 后, 乾坤 → 乾坤. Text that is already Simplified stays as it is. With `simplifier = None`, neither step runs (C-18).
- **C-95 Simplified-only characters (revision 5).** For `CompiledConverter`, `is_simplified(text)` is true exactly when `text` holds a char that has a row in the character table and is not itself one of that row's values. With the `s2t` data, 发, 说 and 没 are such chars; 干, 后, 里, 于, 制, 板, 核 and 了 are not, because they are also valid Traditional characters. `MemoryConverter` uses the provided body in A.2.

## A.3 `rpy-dict` — data files and the user store

```rust
pub struct LexiconMeta { pub kind: DataKind, pub id: String, pub license: String, pub source: String }
pub enum DataKind { SystemLexicon, UserLayer, Converter }
pub struct CompiledLexicon;   // implements rpy_engine::LexiconSource
impl CompiledLexicon {
    pub fn open(path: &Path) -> Result<CompiledLexicon, DictError>;
    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledLexicon, DictError>;
    pub fn meta(&self) -> &LexiconMeta;
    pub fn len(&self) -> usize;
    pub fn verify_checksum(&self) -> Result<(), DictError>;
}
pub struct CompiledConverter; // implements rpy_engine::ScriptConverter and SimplifiedConverter; the file decides the direction
impl CompiledConverter {
    pub fn open(path: &Path) -> Result<CompiledConverter, DictError>;
    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledConverter, DictError>;
    pub fn meta(&self) -> &LexiconMeta;                     // revision 5; id is "s2t" or "t2s"
}
pub fn compile_lexicon(meta: &LexiconMeta, entries: &[LexEntry]) -> Result<Vec<u8>, DictError>;
pub fn compile_converter(meta: &LexiconMeta, phrases: &[(String, Vec<String>)], chars: &[(char, Vec<char>)]) -> Result<Vec<u8>, DictError>;

#[cfg(feature = "store")] pub struct UserStore;
pub struct UserEntry { pub text: String, pub syllables: Vec<Syllable>, pub count: u32, pub last_used: u64 }
pub struct OpenReport { pub recovered: Option<Recovery> }
pub enum Recovery { FromBackup { backup_time: u64 }, Empty }
pub struct LineError { pub line: usize, pub error: DictError }
pub struct ImportReport { pub added: usize, pub merged: usize, pub skipped: Vec<LineError> }
impl UserStore {
    pub fn open(dir: &Path) -> Result<(UserStore, OpenReport), DictError>;
    pub fn learn(&mut self, rec: &LearnRecord, now: u64) -> Result<(), DictError>;
    pub fn forget(&mut self, rec: &LearnRecord) -> Result<bool, DictError>;
    pub fn entries(&self) -> Result<Vec<UserEntry>, DictError>;
    pub fn export(&self, out: &mut dyn std::io::Write) -> Result<usize, DictError>;
    pub fn import(&mut self, input: &mut dyn std::io::BufRead) -> Result<ImportReport, DictError>;
    pub fn clear(&mut self) -> Result<(), DictError>;
    pub fn backup_now(&self, now: u64) -> Result<(), DictError>;
    pub fn restore_latest_backup(&mut self, now: u64) -> Result<u64, DictError>;
    pub fn compile_layer(&self) -> Result<Vec<u8>, DictError>;
}
```

- **C-26 Data file format.** `.rpylex` (lexicons and the user layer) and `.rpyconv` (converter) are versioned little-endian binaries. The layout is the Coder's choice, but each must carry: a magic (`RPYLEX` or `RPYCNV`), format version 1, the `LexiconMeta`, an entry count, and an xxh3-64 checksum of the body. `compile_*` followed by `from_bytes` round-trips every entry exactly.
- **C-27 Safe opening.** `open` and `from_bytes` check the magic, the version and every structural offset and length before returning `Ok`. Bounds are checked on every later access, so a file changed on disk cannot cause out-of-bounds reads or panics. A wrong magic or version gives E-04. A failed structural check, or a failed `verify_checksum`, gives E-05. (Revision 6: `open` and `from_bytes` also verify the body checksum before returning `Ok`, and give E-05 on a mismatch. On a loaded lexicon, `verify_checksum` reports that result; it does not need the file's bytes to be kept.) An unreadable or missing file gives E-03. A converter whose `meta().id` is not the one the caller needs is treated by the TIP as E-04 (C-66).
- **C-28 Build tool `rpy-dictc` (build time only).**
  - `rpy-dictc rime --dict <luna_pinyin.dict.yaml> --essay <essay.txt> --out system.rpylex` builds the system lexicon. It takes the dict's word/reading pairs, weighted by essay frequency (or by the dict weight when the essay has none). Readings for essay-only words are derived from the dict's character readings by C-96; a word that holds a character with no reading is dropped and counted. Texts are normalised by C-97.
    - Optional, revision 5: `--t2s-phrases <TSPhrases.txt> --t2s-chars <TSCharacters.txt>` turn on the C-97 tie rule. Give both or neither; one alone is a usage error. The release build gives both.
  - `rpy-dictc opencc --phrases <STPhrases.txt> --chars <STCharacters.txt> --out s2t.rpyconv` builds the converter from OpenCC's tab-separated format (`key<TAB>value1 value2 …`).
    - Optional, revision 5: `--direction s2t|t2s`, default `s2t`. With `t2s`, the inputs are `TSPhrases.txt` and `TSCharacters.txt`. Any other value is a usage error.
  - Malformed input lines are reported with their line number and fail the build (E-30).
  - **Metadata:**

    | Output | `kind` | `id` | `license` | `source` |
    |---|---|---|---|---|
    | `rime` | `SystemLexicon` | `"system"` | `"LGPL-3.0"` | the `--source` text, or `"rime-luna-pinyin + rime-essay (unpinned)"` |
    | `opencc` | `Converter` | `"s2t"` | `"Apache-2.0"` | the `--source` text, or `"OpenCC (unpinned)"` |
    | `opencc --direction t2s` | `Converter` | `"t2s"` | `"Apache-2.0"` | the `--source` text, or `"OpenCC (unpinned)"` |

    Both subcommands accept an optional `--source <text>` (non-empty). The release build passes the upstream names and pinned commits from `data/sources/SOURCES.toml`, for example `"rime-luna-pinyin@<sha> + rime-essay@<sha>"`.
  - **Exit codes:** 0 on success. 1 on a data or I/O error: E-30 for a malformed line (the message names the 1-based line), E-03 for a missing or unreadable input file. 2 on a usage error (unknown subcommand, or a missing or unknown flag). It never panics on bad input. On failure no output file is left behind.
  - Output is deterministic: the same inputs and the same `--source` give byte-identical files.
  - **Note (revision 4):** a dict line that is structurally valid but whose syllables are outside the C-01 inventory (for example `m`, `ng`, `hm`) is skipped and counted, not E-30. E-30 is only for structurally malformed lines. Skipped and dropped counts are printed on success; they are informational, not contractual. With today's pinned data, about 193k essay-only words are dropped and 44 dict lines are skipped. (Revision 5: with C-96 only words holding a character with no reading are dropped, about 100 with today's data.)
- **C-96 Readings of essay-only words (revision 5).** An essay-only word is one that is not in the Rime dict. Dict words keep exactly the readings the dict lists, rare ones included, with weights as before.
  1. **Common readings.** A character's readings and their shares come from its single-character dict lines. A reading is common when its share is at least 5%. A line with no weight has share 100%. A weight written without `%` is read as a percentage all the same (`繰 zao 0` is 0%). If every reading is below 5%, the ones with the highest share are the common ones.
  2. **著 and 着.** In the essay, 著 has the single reading `zhu`, and 着 has its common readings other than `zhu`. The upstream files spell the two apart in this way; the rule applies before C-97 merges the characters.
  3. **Combinations.** The word gets one entry for each combination of its characters' common readings.
  4. **Weight.** Start with the word's essay weight. For each character, left to right, multiply by the share of the reading used, divide by the highest share among the readings kept for that character by steps 1 and 2, and round down. Shares are integers in hundredths of a percent. If the highest share among a character's kept readings is 0, those readings count as equally likely and the character leaves the weight unchanged. The result is at least 1, unless the essay weight is 0, which stays 0. The likeliest combination therefore keeps the full essay weight.
  5. **Bound.** At most 8 entries per word. Combinations are extended left to right, and after each character only the 8 best are kept, by weight (highest first), then syllable order. Reaching the bound never drops the word.
  6. A single-character essay entry gets no derived reading: either it is a dict word, or it has no reading and is dropped.
  7. **Coverage.** With the pinned data, each of the 1,000 multi-character essay words with the highest weights is in the lexicon with at least one reading.

  Known limitation: a word whose correct reading uses a rare reading (under 5%) and that is not in the dict is offered only under the common reading.
- **C-97 Spelling normalisation in `rpy-dictc` (revision 5).**
  - **Taiwan table.** The one-to-one character table shipped in 0.1.1 (for example 爲→為, 裏→裡, 着→著), plus 覈→核, 糉→粽, 脣→唇, 癡→痴, 皁→皂 and 竈→灶. These six agree with OpenCC's own Taiwan list.
  - **Where it applies.** To every lexicon text, and to the *values* of the `s2t` tables. In the `t2s` tables, each phrase and character *key* is also accepted in its normalised form, unless the file already has a row for that form. The `t2s` *values* are never normalised.
  - **霉.** The `s2t` character row of 霉 also lists 霉 as its last value, so 倒霉 is not a Simplified spelling under C-95.
  - **Tie rule.** Let S be the `t2s` conversion. For an essay-only word W with S(W) = W, and another word V in the lexicon with S(V) = W and the same essay weight, V's weight is raised by one (saturating) before C-96 step 4. So 於是, 老闆 and 製作 rank ahead of 于是, 老板 and 制作 in Traditional. Both spellings stay in the lexicon. In Simplified they show as one candidate (C-09).
- **C-98 Data size and load time (revision 5).** With the pinned data: `system.rpylex` is at most 24 MiB, `t2s.rpyconv` at most 1 MiB, and the MSI at most 20 MiB. In a release build on the CI reference runner, the median of 5 runs of `CompiledLexicon::open` on `system.rpylex` is at most 500 ms.
- **C-101 Memory for the system data (revision 6).** With the pinned data, in a release build, loading `system.rpylex`, `s2t.rpyconv` and `t2s.rpyconv` one after another with `open`, and keeping all three:
  - **Kept:** at most 16 MiB of live heap once all three are loaded. No copy of a whole file is kept.
  - **Peak:** live heap never exceeds 40 MiB at any moment during the loading, file buffers included.
  - **After dropping all three:** at most 64 KiB more live heap than before.
  - **How it is measured:** live heap is the bytes requested from the Rust global allocator minus the bytes returned, relative to the start of the measurement. A counting allocator in a test binary of its own, with nothing else running, gives the same numbers on every run. Not counted: allocator overhead, the DLL image, Direct2D and other Windows memory, and the user layer, which grows with what the user has learned.
  - C-24 and C-98 hold at the same time, with the same code.
- **C-29 User store, single writer.** `UserStore::open(dir)` keeps every file under `dir`. In production only the broker calls it (INV-12). Entries hold source text exactly as it was learned or imported, in either script. The store never converts, rewrites or merges entries because of their script.
- **C-30 Learn.** Validates the record (E-12). If `(text, syllables)` exists, it increments `count` (saturating) and sets `last_used = max(old, now)`; otherwise it inserts the entry with `count=1` and `last_used=now`. Above 200,000 entries it evicts in ascending `(count, last_used)` order.
- **C-31 Forget.** Removes the `(text, syllables)` entry and returns whether it existed. An invalid record gives E-12.
- **C-32 Corruption handling.** On `open`, if the integrity check fails (E-07):
  - The store file is moved to `dir/corrupt/` under a timestamped name and is never deleted.
  - If a backup exists, the newest one is restored (`FromBackup`); otherwise an empty store is created (`Empty`).
  - `open` returns `Ok` with that report.

  A store whose schema is newer than this build understands gives E-08 and is left untouched.
- **C-33 Backups.** `backup_now` writes a consistent copy to `dir/backup/` and keeps the 3 newest. The broker calls it at most once per calendar day (before that day's first write) and before any schema migration. `restore_latest_backup` first moves the current store to `dir/replaced/` (timestamped), then restores the newest backup and returns its time. With no backup it fails with E-06.
- **C-34 Export format.** UTF-8. The first line is `# rustpinyin-userdict v1`; then `text<TAB>syllables separated by spaces<TAB>count<TAB>last_used`, one line per entry, sorted by `(text, syllables)`. `export` returns the number of entries written.
- **C-35 Import.** Reads the C-34 format. The header is required, and a missing header, non-UTF-8 input or more than 50 MiB gives E-09 for the whole file.

  A line is invalid (E-10: skipped and reported) if:
  - the text is empty, longer than 32 chars, or contains control chars;
  - a syllable is invalid, or there are 0 or more than 32 syllables;
  - the count or time does not parse.

  For each valid line: if the entry exists, `count` becomes existing + imported (saturating) and `last_used` the later of the two; otherwise the entry is inserted. The whole import is one transaction, so on E-06 or E-09 nothing changes.
- **C-36 Clear.** Removes every entry. Backups are kept, so a clear can be undone only with `restore_latest_backup`.

## A.4 `rpy-core` — config, state, style, host policy, placement, Shift tap, FFI guard

```rust
pub struct Config { /* serde model of config.toml, see C-37 */ }
impl Config { pub fn parse(toml_text: &str) -> Result<Config, CoreError>; pub fn to_toml(&self) -> String;
              pub fn engine_config(&self) -> rpy_engine::EngineConfig; }
impl Default for Config;
pub fn load_config(path: &Path) -> Result<Config, CoreError>;
pub fn default_config_text() -> &'static str;          // commented template; parses to Config::default()

pub struct UserState { pub script: rpy_engine::Script }
pub fn parse_state(text: &str) -> Result<UserState, CoreError>;
pub fn state_to_toml(s: &UserState) -> String;

pub enum Theme { Light, Dark }
pub struct Rgba { pub r: u8, pub g: u8, pub b: u8, pub a: u8 }
pub struct Style { pub background: Rgba, pub border: Rgba, pub text: Rgba, pub index: Rgba, pub arrow: Rgba,
                   pub highlight_background: Rgba, pub highlight_text: Rgba,
                   pub corner_radius_dip: f32, pub highlight_radius_dip: f32, pub padding_h_dip: f32, pub padding_v_dip: f32,
                   pub candidate_spacing_dip: f32, pub label_gap_dip: f32, pub border_width_dip: f32, pub shadow: bool,
                   pub font_family: &'static str, pub font_size_pt: f32, pub label_size_ratio: f32 }
pub fn style(theme: Theme, script: rpy_engine::Script, accent: Option<Rgba>, font_size_pt: u8) -> Style;
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32;         // WCAG 2.x relative-luminance ratio

pub enum Integrity { Untrusted, Low, Medium, High, System }
pub enum ScopeKind { Password, Pin, Private, Other }
pub struct HostTraits { pub app_container: bool, pub integrity: Integrity, pub secure_mode: bool,
                        pub read_only: bool, pub scopes: Vec<ScopeKind> }
pub enum BrokerAccess { None, Connect, ConnectOrLaunch }
pub struct HostPolicy { pub composition: bool, pub learning: bool, pub user_layer: bool, pub broker: BrokerAccess }
pub fn host_policy(t: &HostTraits, config_learning: bool) -> HostPolicy;

pub struct RectPx { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
pub struct SizePx { pub w: i32, pub h: i32 }
pub fn place_candidate_window(caret: RectPx, size: SizePx, work_area: RectPx, gap: i32) -> (i32, i32);

pub struct RawKeyEvent { pub vk: u16, pub down: bool, pub repeat: bool, pub time_ms: u32,
                         pub ctrl: bool, pub alt: bool, pub win: bool, pub mouse_button_down: bool }
pub struct ShiftTapDetector;
impl ShiftTapDetector { pub fn new() -> ShiftTapDetector; pub fn feed(&mut self, e: &RawKeyEvent) -> bool; }

pub fn ffi_guard<F: FnOnce() -> i32 + std::panic::UnwindSafe>(f: F) -> i32;

// Revision 3 seams (G-2): pure logic that the TIP must use, testable without TSF
pub enum CaretSource { Host, LastGood, OwnerFallback }
pub fn resolve_caret(host_rect: Option<RectPx>, monitors: &[RectPx], last_good: Option<RectPx>,
                     owner_client: RectPx) -> (RectPx, CaretSource);
pub struct OutboundQueue<T>;
impl<T> OutboundQueue<T> { pub fn new(capacity: usize) -> Self; pub fn push(&mut self, item: T) -> Option<T>;
                           pub fn pop(&mut self) -> Option<T>; pub fn len(&self) -> usize; }
pub struct RetryGate;
impl RetryGate { pub fn new(interval_ms: u64) -> RetryGate; pub fn should_try(&mut self, now_ms: u64) -> bool; }

// Revision 4: input-scope mapping (C-93)
pub enum ScopeQuery<'a> { Read(&'a [i32]), NotSet, Failed }
pub fn scopes_from_query(q: ScopeQuery<'_>) -> Vec<ScopeKind>;
```

- **C-37 Config schema (`config.toml`, schema 1).**
  ```toml
  schema = 1
  [input]
  fuzzy = []                  # any of "z-zh","c-ch","s-sh","l-n","f-h","r-l","an-ang","en-eng","in-ing","ian-iang","uan-uang"
  abbreviation = false
  traditional_hotkey = true   # false turns Ctrl+Shift+F off (it then reaches the app)
  [candidates]
  page_size = 5               # 3..=9
  [dictionary]
  learning = true
  [appearance]
  theme = "system"            # "system" | "light" | "dark"
  font_size_pt = 0            # 0 = default 12, otherwise 9..=24
  ```
  - A missing key takes its default.
  - An unknown key, a wrong type, an out-of-range value, `schema` other than 1, or a file over 64 KiB gives E-14 (naming the key). TOML syntax errors give E-13.
  - `parse(to_toml(c)) == c` for every valid `c`.
  - `default_config_text()` parses to `Config::default()`.
  - `load_config(path)`: a missing file returns `Ok(Config::default())`. A file that exists but cannot be read, or is not UTF-8, gives E-13. Otherwise it behaves like `parse`.
- **C-38 Live config pickup in the TIP.** Each TIP instance applies a changed `config.toml` no later than the start of its next composition, never in the middle of one. If the file is missing, it uses `Config::default()`. If it is invalid, it keeps the last valid config (or the default), and the broker logs the error code. The TIP never writes the config.
- **C-39 Config file creation and broker pickup.** If `config.toml` does not exist when the broker starts, the broker writes `default_config_text()` to it. The broker never rewrites an existing config; the user edits it by hand. The broker re-reads the config within 1 s of a change, and while `learning = false` it rejects `Learn` with E-18.
- **C-40 Persisted script state (`state.toml`).** The Simplified/Traditional choice is per user and survives restarts. It lives in `%LOCALAPPDATA%\RustPinyin\shared\state.toml` (`schema = 1`, `script = "simplified" | "traditional"`) and only the broker writes it (C-54). Each TIP reads it at activation and at the start of each composition when the file has changed. A missing or invalid file (E-15) means `Simplified`. `parse_state(state_to_toml(s)) == s`.
- **C-41 Built-in candidate style.** `style()` returns the one look. There is no skin format and no Microsoft asset or branding.
  - **Shape and spacing:** flat, one horizontal row; corner radius 8 DIP; highlight radius 4 DIP; padding 10 DIP horizontal and 6 DIP vertical; candidate spacing 14 DIP; gap between label and text 4 DIP; 1 DIP border; a subtle shadow.
  - **Font:** `Microsoft YaHei UI` for Simplified and `Microsoft JhengHei UI` for Traditional; default size 12 pt, or `font_size_pt` when it is non-zero; labels at 0.85× the size.
  - **Light theme:** background `#FFFFFF`, border `#D1D1D1`, text `#1B1B1B`, labels and arrows `#6E6E6E`.
  - **Dark theme:** background `#2B2B2B`, border `#454545`, text `#F2F2F2`, labels and arrows `#A6A6A6`.
  - **Highlight:** background is the Windows accent colour passed in `accent`, or `#0067C0` when `accent` is `None`; highlight text is `#FFFFFF`, or `#000000` when that gives the higher contrast against the accent.
  - **Contrast:** INV-19.
- **C-42 Theme selection.** With `theme = "system"`, the TIP follows the Windows app mode (light or dark) read at the start of each composition. `"light"` and `"dark"` force that theme. The accent colour is read at the same time.
- **C-43 Candidate window placement.** `place_candidate_window` returns the top-left corner, in physical px, for a window of `size`, given the caret rect `caret` and the work area of the monitor nearest to the caret:
  - x is `caret.left`, clamped to `[work.left, work.right - w]` (or `work.left` if the window is wider than the work area);
  - y is `caret.bottom + gap`; if that overflows `work.bottom`, then `caret.top - gap - h`; if that is above `work.top`, then `work.top`.
- **C-44 Host policy table.** The first matching row wins.

  | Condition | composition | learning | user_layer | broker |
  |-----------|-------------|----------|------------|--------|
  | `scopes` has `Password` or `Pin`, or `read_only` | false | false | false | None |
  | `secure_mode`, or `integrity == System` | true | false | false | None |
  | `app_container`, or `integrity` is Low or Untrusted | true | false | false | None |
  | `scopes` has `Private` | true | false | true | Connect |
  | `integrity == High` | true | `config_learning` | true | Connect |
  | `integrity == Medium` | true | `config_learning` | true | ConnectOrLaunch |

  **Note (revision 4).** An input scope that cannot be read reaches this table as `ScopeKind::Private` (C-93), so it hits the `Private` row: it composes, does not learn, and uses `Connect`. This changes no row of the table.

- **C-45 FFI guard.** `ffi_guard(f)` returns `f()`, or `0x80004005` (E_FAIL) if `f` panics. No panic ever escapes.
- **C-89 Shift tap rule.** `feed` returns `true` exactly when all of these hold for the event sequence:
  1. A Shift key (VK 0x10, 0xA0 or 0xA1) went down (non-repeat) while Ctrl, Alt and Win were all up and no mouse button was down.
  2. The same Shift key went up (this event) at most 500 ms after it went down.
  3. In between, no other key went down or up. Repeat events for that Shift are ignored.
  4. At the moment it went up, no mouse button was down, and Ctrl, Alt and Win were all up.

  Any other key event between the down and the up cancels the tap.- **C-90 Caret resolution (revision 3).** `resolve_caret` decides which caret rect C-72 uses.
  - It returns `(host_rect, Host)` when `host_rect` is `Some` and usable. Usable means `left <= right`, `top < bottom` (a zero-width caret is fine), and the rect intersects or touches at least one rect in `monitors`.
  - Otherwise it returns `(last_good, LastGood)` when `last_good` is `Some`.
  - Otherwise it returns `(RectPx { left: owner_client.left, top: owner_client.bottom, right: owner_client.left, bottom: owner_client.bottom + 1 }, OwnerFallback)`.
  - It never panics, even with an empty `monitors`, in which case no host rect is usable.
  - The TIP reports E-27 (`Diag`) whenever the source is not `Host`, and stores the rect as the new `last_good` only when the source is `Host`.
- **C-91 Outbound queue (revision 3).** `OutboundQueue::new(capacity)` keeps items in FIFO order.
  - `push` on a full queue removes and returns the oldest item, then appends the new one. Otherwise it returns `None`.
  - `len()` never exceeds `capacity`. A capacity of 0 is treated as 1.
  - The TIP's Learn and SetScript queue is `OutboundQueue::new(256)` (C-65).
- **C-92 Retry gate (revision 3).** `RetryGate::new(interval_ms)`.
  - The first `should_try` returns `true`. After a `true` at time `t`, it returns `true` again only for `now_ms >= t + interval_ms`, and that becomes the new `t`.
  - If `now_ms` is earlier than `t` (the clock went backwards), it returns `false` and sets `t = now_ms`.
  - The TIP's broker reconnect uses `RetryGate::new(30_000)` (C-65).
- **C-93 Input-scope mapping (revision 4).** `scopes_from_query` turns the result of reading a context's input scope into the `scopes` of `HostTraits`. It never panics.
  - `Read(values)`: one `ScopeKind` per value, in order. `31` (IS_PASSWORD) and `63` (IS_NUMERIC_PASSWORD) give `Password`. `64` (IS_NUMERIC_PIN), `65` (IS_ALPHANUMERIC_PIN) and `66` (IS_ALPHANUMERIC_PIN_SET) give `Pin`. `61` (IS_PRIVATE) gives `Private`. Every other value, including negative ones, gives `Other`. An empty slice gives an empty `Vec`.
  - `NotSet` (the context has no input-scope property, or its value is empty) gives an empty `Vec`: an ordinary field.
  - `Failed` (getting the property, its value, the `ITfInputScope` interface, or `GetInputScopes` returned an error) gives `vec![Private]`. With C-44, the field composes but never learns.
  - Accepted risk: a password field whose scope cannot be read composes normally. The user chose this over turning the IME off ("Compose, don't learn"). `feed` never panics. Known limitation: a Shift+click that starts and ends inside the 500 ms window is not visible to a TSF text service and can count as a tap.

## A.5 `rpy-broker`, `rpy-ctl` and the IPC protocol (`rpy_core::ipc`)

```rust
pub const PROTOCOL_VERSION: u32 = 1;
pub enum ClientKind { Tip, Ctl }
pub enum Request {
    Hello { protocol: u32, kind: ClientKind },
    Learn { record: LearnRecordWire }, Forget { record: LearnRecordWire }, SetScript { script: String },
    GetUserLayer,
    Export { path: String }, Import { path: String }, Clear, RestoreLatestBackup, Status, Shutdown,
    Diag { code: String, count: u32 },
}
pub enum Response {
    Welcome { protocol: u32, generation: u64 },
    UserLayer { generation: u64, mapping: String, size: u64 }, UserLayerChanged { generation: u64 },
    Exported { entries: usize }, Imported { added: usize, merged: usize, skipped: usize, first_errors: Vec<(usize, String)> },
    Cleared, Restored { backup_time: u64 },
    Status { entries: usize, generation: u64, learning: bool, script: String, last_error: Option<String>,
             last_backup: Option<u64>, recovered: Option<String>, config_error: Option<String> },
    Ok, Error { code: String },
}
pub struct LearnRecordWire { pub text: String, pub syllables: Vec<String> }
pub fn encode_frame(msg: &impl serde::Serialize) -> Result<Vec<u8>, IpcError>;
pub fn decode_frame<T: serde::de::DeserializeOwned>(buf: &[u8]) -> Result<T, IpcError>;
pub fn default_pipe_name() -> String;   // includes the user SID and the session id
pub struct Client;
impl Client {
    pub fn connect(pipe_name: &str, kind: ClientKind, timeout_ms: u32) -> Result<(Client, u64), IpcError>;
    pub fn request(&mut self, req: &Request, timeout_ms: u32) -> Result<Response, IpcError>;
    pub fn poll_notification(&mut self) -> Option<Response>;
}
// rpy_broker
pub struct BrokerOptions { pub data_dir: PathBuf, pub shared_dir: PathBuf, pub pipe_name: String }
pub struct BrokerHandle; impl BrokerHandle { pub fn shutdown(self); }
pub fn start(opts: BrokerOptions) -> Result<BrokerHandle, BrokerError>;
```

- **C-46 Framing.** A frame is a 4-byte little-endian length followed by a UTF-8 JSON body of at most 1 MiB, holding a `Request` or `Response` with an external `"type"` tag. `decode_frame` rejects oversized, truncated, invalid or unknown frames with E-19.
- **C-47 Publishing the user layer.**
  - The broker publishes the user dictionary as a `UserLayer` `.rpylex` in a read-only, session-local named shared-memory section. The section's DACL grants only the owning user.
  - `GetUserLayer` returns the section's name, size and generation.
  - After every successful Learn, Forget, Import, Clear or Restore, a new generation is published within 1 s and `UserLayerChanged` is pushed to every Tip client.
  - Clients map the section read-only and read it with the same bounds checking as C-27.
- **C-48 Handshake and authorisation.**
  - The first frame must be `Hello` with the current `PROTOCOL_VERSION`; otherwise the broker replies `Error{E-17}` and disconnects.
  - A client is accepted only if its process token has the broker's user SID, is not an AppContainer, and has Medium integrity or higher. Otherwise the broker replies `Error{E-18}` and disconnects.
  - `Learn`, `Forget` and `SetScript` are for Tip clients only. `Export`, `Import`, `Clear`, `RestoreLatestBackup` and `Shutdown` are for Ctl clients only. A request from the wrong kind gets `Error{E-18}`.
- **C-49 Message validation.**
  - `Learn` and `Forget` records go through the C-15 checks; an invalid one gets `Error{E-12}`.
  - Each client may send at most 50 `Learn` messages per second. Each `Learn` over the limit gets `Response::Error{"E-18"}`, is not stored, and is counted.
  - `SetScript.script` must be `"simplified"` or `"traditional"` (E-19 otherwise).
  - `Export` and `Import` paths must be absolute local file paths: no `\\?\` or `\\.\` prefix, no UNC path, and no `:` after the drive letter. Otherwise the reply is `Error{E-22}`.
- **C-50 Server identity.** `Client::connect` checks that the pipe server runs under the same user SID, is not an AppContainer, and has Medium integrity or higher. Otherwise it fails with E-20 and sends nothing.
- **C-51 Single instance.** Only one broker serves a pipe name. The pipe is created first-instance-only. A second start, or a squatted name, gives E-21, and the second instance exits with code 0.
- **C-52 Broker executable.** `rpy-broker.exe [--data-dir <p>] [--shared-dir <p>] [--pipe-name <n>]`.
  - Defaults: `%LOCALAPPDATA%\RustPinyin\data`, `%LOCALAPPDATA%\RustPinyin\shared` and `default_pipe_name()`.
  - It creates missing directories with the ACLs in B.6 and creates the default config (C-39).
  - It has **no visible window, no console window, no tray icon and no notifications**.
  - It exits on `Shutdown` from a Ctl client or when the user session ends.
- **C-53 Status, restore, logging.** `Status` reports: the entry count, the generation, the effective learning flag, the persisted script, the last error code, the last backup time, any startup recovery (`"FromBackup"` or `"Empty"`), and the current config error code if there is one. `RestoreLatestBackup` calls C-33, publishes a new generation and replies `Restored` (or `Error{E-06}`). The broker logs to `data\logs\broker.log` (rotated 1 MiB × 3) under INV-13.
- **C-54 SetScript.** The broker writes `state.toml` atomically with the new script and replies `Ok`. The latest request wins.
- **C-80 `rpy-ctl` console tool.** `rpy-ctl <command>` connects as a Ctl client and starts the broker once if it is not running. Commands:
  - `status`
  - `export <file>`
  - `import <file>` (prints added, merged and skipped counts, plus the first 10 skipped line numbers with their error codes)
  - `clear --yes`
  - `restore-backup --yes`
  - `config-path` (prints the full path of `config.toml`)

  Without `--yes`, a destructive command does nothing and exits 2.

  **Pipe name.** `rpy-ctl` uses `default_pipe_name()`, unless the environment variable `RPY_PIPE_NAME` is set and non-empty, in which case it uses that name (tests point it at a test broker this way). The server identity check (C-50) still applies. No other component reads `RPY_PIPE_NAME`: the TIP and the broker ignore it (the broker takes `--pipe-name`). `rpy-ctl` has no config-directory override flag; `config-path` always prints the per-user default. Exit codes: 0 success, 1 failure (prints the E-xx code and a one-line message), 2 usage error. It prints no typed text except what the user asked to export into the file.
- **C-81 `rpy-ctl check-config`.** Validates `config.toml` with C-37. It prints `OK` and exits 0, or prints the error code, the key and the line, and exits 1.
- **C-82 `rpy-ctl enable`.** Calls `InstallLayoutOrTip` with `0804:{CLSID}{PROFILE}` for the current user: exit 0, or E-29 and exit 1.
- **C-83 `rpy-ctl delete-my-data --yes`.** Sends `Shutdown`, waits up to 5 s for the broker to exit, then deletes `%LOCALAPPDATA%\RustPinyin\`. Prints what it removed.

## A.6 `rpy-tip` — the TSF text service DLL

```rust
pub const CLSID_TEXT_SERVICE: GUID = {B7E3A1C4-5D2F-4E86-9B0A-3C7F1D2E8A65};
pub const GUID_PROFILE:       GUID = {E4C2F9A7-1B3D-4A58-8C6E-0F9D2B7A1C34};
pub const GUID_DISPLAY_ATTRIBUTE_INPUT: GUID = {5A1D7E3C-9F42-4B0E-A6C8-2D4E7F9B1A53};
pub const GUID_PRESERVED_KEY_SCRIPT:    GUID = {C93B5E17-2A6D-4F08-B1E4-7D85A0C3F962};
pub const LANGID_ZH_CN: u16 = 0x0804;
pub struct RegistrationPlan { pub clsid: GUID, pub profile: GUID, pub langid: u16, pub description: String,
                              pub icon_index: u32, pub threading_model: &'static str, pub categories: Vec<GUID> }
pub fn registration_plan() -> RegistrationPlan;
pub mod data {                                          // revision 6: public so that C-102 can be tested
    pub struct SystemData { pub lexicon: Option<Arc<dyn LexiconSource>>,
                            pub converter: Option<Arc<dyn ScriptConverter>>,        // s2t
                            pub simplifier: Option<Arc<dyn SimplifiedConverter>>,   // t2s
                            pub failures: Vec<&'static str> }                       // one E-code per file that failed
    pub fn load_system(data_dir: Option<&Path>) -> SystemData;
}
// DLL exports: DllGetClassObject, DllCanUnloadNow, DllRegisterServer, DllUnregisterServer
```

- **C-55 Registration plan.** `registration_plan()` returns the GUIDs above, langid 0x0804, description `"RustPinyin"`, the index of the branding icon embedded in the DLL, threading model `"Apartment"`, and exactly these categories:
  - GUID_TFCAT_TIP_KEYBOARD
  - GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER
  - GUID_TFCAT_TIPCAP_UIELEMENTENABLED
  - GUID_TFCAT_TIPCAP_SECUREMODE
  - GUID_TFCAT_TIPCAP_COMLESS
  - GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT
  - GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT
  - GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT
- **C-56 DllRegisterServer.** When run elevated, it:
  - writes the in-proc COM registration (HKLM, `InprocServer32` = the DLL's own full path, `ThreadingModel=Apartment`);
  - registers the profile through `ITfInputProcessorProfileMgr::RegisterProfile` (enabled by default, branding icon from the DLL);
  - registers every C-55 category through `ITfCategoryMgr`.

  It writes no TSF registry keys directly and is idempotent. On failure it rolls back and returns a failing HRESULT (E-23).
- **C-57 DllUnregisterServer.** Removes everything C-56 added. It is idempotent and returns S_OK when nothing is registered.
- **C-58 Activation.**
  - **Setup:** `ActivateEx` creates one engine per TIP instance. It advises the key event sink, the thread-manager event sink, the focused context's text-edit and layout sinks, and the OPENCLOSE and INPUTMODE_CONVERSION compartment sinks. It registers the preserved key Ctrl+Shift+F (C-60).
  - **Host traits:** it derives `HostTraits` from the process token and from `ITfThreadMgrEx::GetActiveFlags` (secure, immersive, UI-element-only). On every focus change it also reads the focused context's InputScope, turning the result into `scopes` with `scopes_from_query` (C-93), and reads TF_SD_READONLY. It then applies `host_policy`.
  - **Initial state:** it loads `config.toml` and `state.toml`.
  - **Deactivate:** unadvises everything, unpreserves the key, destroys the window and closes the broker connection.
- **C-59 Key handling.**
  - **Mapping:** `OnTestKeyDown` and `OnKeyDown` map the virtual key, the modifiers and the active layout's character (`ToUnicodeEx`) to `rpy_engine::Key`. VK_PACKET 0xF003/0xF004 from the touch keyboard map to `PageDown`/`PageUp`.
  - **Shift tap:** every key-down and key-up is fed to a `ShiftTapDetector` (C-89). A detected tap is delivered to the engine as `ShiftTap`. The Shift key events themselves are never eaten, so apps still see Shift.
  - **Eating keys:** `OnTestKeyDown` returns `would_handle`, and `OnKeyDown` eats the key exactly when `handled` is true. When the policy says `composition = false`, or the OPENCLOSE compartment is closed, no key is eaten and Shift taps are ignored.
- **C-60 Ctrl+Shift+F.** When `traditional_hotkey = true` and the policy allows composition, Ctrl+Shift+F is a TSF preserved key. Pressing it toggles the engine script (C-18) in both Chinese and English mode and is not passed to the app.
  - **Broker allowed** (`host_policy.broker != None`): the TIP also sends `SetScript`, so other processes pick up the change at their next composition start.
  - **Broker not allowed:** the change applies only to that TIP instance until `state.toml` changes.
  - **Hotkey disabled or composition not allowed:** the key is not preserved and reaches the app.
- **C-61 Composition.**
  - When the engine starts composing, the TIP starts a TSF composition at the selection and shows `inline_text` with the display attribute GUID_DISPLAY_ATTRIBUTE_INPUT (dotted underline), with the caret at its end.
  - On `commit`, the composition range is replaced by the committed text, the composition ends, and the caret goes after it.
  - All writes happen in read-write edit sessions. If the host refuses one (E-26), the engine is reset and the key is passed through.
- **C-62 Host-ended composition and focus loss.** If the host ends the composition, or focus moves to another context, the engine is reset without learning, whatever inline text is in the document stays, and the candidate window hides.
- **C-63 Privacy in the TIP.** The TIP opens no network connection and writes no file. It keeps typed text in memory only, for the composition and the session overlay. It sends a `LearnRecord` only when the committing context's policy allows learning. `Diag` carries error codes and counts only.
- **C-64 Compartments, no UI.** The NATIVE bit of the conversion-mode compartment matches the mode (set means Chinese); a change made by the system is applied to the engine (`set_mode`). A closed OPENCLOSE compartment means the IME is off. New TIP instances start open and in Chinese mode.
- **C-65 Broker client.** Follows `host_policy.broker`:
  - `ConnectOrLaunch` starts `<install>\rpy-broker.exe` if connecting fails, then retries once.
  - `Connect` never launches the broker. `None` never touches the pipe.
  - IPC never blocks the UI thread for more than 50 ms in total per key press.
  - Learn and SetScript messages are queued in an `OutboundQueue` of 256 (C-91; the oldest are dropped first).
  - If the broker is unavailable (E-16) or speaks another protocol (E-17), the TIP runs without the user layer and without learning, and retries at a later composition start, at most once every 30 s, gated by `RetryGate::new(30_000)` (C-92).
- **C-66 Data loading.** The TIP opens `<install>\data\system.rpylex`, `<install>\data\s2t.rpyconv` and `<install>\data\t2s.rpyconv` read-only (C-27), whichever script is active. Instances in one process share the loaded data (C-102).
  - If the lexicon fails (E-03, E-04 or E-05), composition still works with the user layer and literal fallback.
  - If a converter fails, or its `meta().id` is not `"s2t"` or `"t2s"` as expected (E-04), only the script that needs it is affected: it shows source text (C-18). Without `t2s`, Simplified mode shows Traditional words, as 0.1.1 does.
  - Each failure is reported to the broker as its own `Diag` when a connection exists.
- **C-102 One copy per process (revision 6).** TIP instances get the system data only through `data::load_system`, which shares it within the process:
  - **Sharing:** while anyone still holds a file's data, another `load_system` for the same directory returns that same data and does not read the file again. With the pinned data, such a further call adds at most 1 MiB of live heap (measured as in C-101).
  - **Two threads at once:** if two UI threads load at the same time, each file is loaded once; the second thread waits for the first. No COM or window call is made while loading or waiting.
  - **Release:** `Deactivate` releases the instance's hold. When the last holder is gone, the data is freed, to within 64 KiB of the live heap before the first load. The next activation reads the files again.
  - **Failures:** a file that failed is not remembered. The next `load_system` tries it again, and each call reports its own failures (C-66). A panic during one load does not break later loads.
  - **Unloading the DLL:** shared data does not count as use of the DLL. It never makes `DllCanUnloadNow` return S_FALSE.
  - **Upgrade:** no data file stays open after loading, so the installer can replace it. A running app keeps the data it loaded until its last instance deactivates, at the latest when the app restarts.
- **C-67 UI-element protocol.** For each candidate list the TIP calls `ITfUIElementMgr::BeginUIElement` with an `ITfCandidateListUIElement`. If the host answers `pbShow = FALSE`, the TIP draws nothing itself and keeps the element updated instead. `EndUIElement` is called when the list closes.
- **C-68 Never crash the host.** Every DLL export and COM method body runs inside `ffi_guard`. After a caught panic (E-24), that instance resets, hides its window and passes every key through until it is deactivated. The DLL is built with `panic = "unwind"`. It never changes the process DPI awareness, error mode, unhandled-exception filter, or any other process-wide state.
- **C-69 No UI except the candidate window.** The TIP adds no language-bar item, no mode button, no floating toolbar, no tray icon, no notification, no dialog and no menu. It does not implement `ITfFnConfigure`, so Windows Settings shows no "options" page for it. The only window it creates is the candidate window, and only while candidates exist (C-71). What Windows itself still shows: the taskbar input indicator shows the language and the profile's branding icon whenever the IME is selected. That is Windows UI, not ours, and the branding icon is required for it. The Chinese/English mode is not shown anywhere (Q-09).

## A.7 Candidate window (in `rpy-tip`)

- **C-70 Window type.** A top-level popup with WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE and WS_EX_TOPMOST. Its owner is `ITfContextView::GetWnd`, or the focus window when that fails or returns null. It never takes focus or activation (mouse activation returns MA_NOACTIVATE) and never appears in the taskbar or Alt+Tab.
- **C-71 Visibility.** Shown exactly when the engine is composing, the candidate list is not empty, and C-67 did not hand the list to the host. Hidden otherwise: when the composition ends, on focus change, on deactivation, and after a caught panic.
- **C-72 Position.** Placed with `place_candidate_window` and a 2-DIP gap. The caret rect comes from `ITfContextView::GetTextExt` for the composition end, converted to physical screen px and passed through `resolve_caret` (C-90) together with the monitor rects, the last good rect and the owner window's client rect. When the source is not `Host`, E-27 is reported. The window moves on every layout change and every composition update.
- **C-73 DPI.** Every DIP value is scaled by the DPI of the monitor the window is on. The window is created under the per-monitor-v2 thread DPI context. The process DPI awareness is never changed (INV-15).
- **C-74 Layout and look.** One horizontal row with no preedit line (the pinyin is shown inline in the document). Each candidate is drawn as `label` + label gap + `text`. The highlighted candidate sits on a rounded `highlight_background` bar. Small `‹` and `›` arrows at the right end show `has_prev_page` and `has_next_page` (hidden when false). Colours, metrics, font and shadow come from `style()` (C-41) for the current theme, script, accent and font size. If the font is missing, the window falls back to DirectWrite's system font fallback.
- **C-75 Mouse.** Clicking a candidate calls `Engine::select`, clicking an arrow calls `Engine::page`, and the mouse wheel pages.
- **C-76 Accessibility (UIA).** The list element has AutomationId `IME_Candidate_Window` and one ListItem per candidate on the page.
  - Each item's Name is the candidate's displayed text, and SelectionItem.IsSelected is true only for the highlighted one.
  - The list raises MenuOpened when shown, MenuClosed when hidden, and SelectionItem_ElementSelected when the highlight changes.
  - The list's BoundingRectangle equals the window rect.
- **C-77 WinEvents.** The window raises EVENT_OBJECT_IME_SHOW, EVENT_OBJECT_IME_HIDE and EVENT_OBJECT_IME_CHANGE when it is shown, hidden, and moved or resized.
- **C-78 Rendering failure.** A lost device is recreated. If rendering keeps failing (E-25), the window stays hidden and inline composition continues.
- **C-79 Pickup timing.** The theme, accent, script font and config are read only at the start of a composition (C-38, C-42). The exception is Ctrl+Shift+F, which re-renders straight away (C-18).

## A.8 Installer (WiX MSI)

- **C-84 Install.** A per-machine x64 MSI. It refuses Windows builds below 22000 and non-x64 operating systems (E-28).
  - **Files**, under `%ProgramFiles%\RustPinyin\`: `bin\<version>\rpy_tip.dll`, `rpy-broker.exe`, `rpy-ctl.exe`, `data\system.rpylex`, `data\s2t.rpyconv`, `data\t2s.rpyconv` (revision 5), `licenses\…` (the project licences, NOTICE, the Rime LGPL-3.0 text and source files, the OpenCC Apache-2.0 text and NOTICE).
  - **Registration:** `DllRegisterServer` is called from a 64-bit process after the files are in place.
  - **Broker start:** the MSI adds `HKLM\…\Run` `RustPinyinBroker`.
  - **Enable for the installing user:** an option that is on by default does this (the C-82 mechanism, run as that user).
  - **Nothing else:** no Start-menu entries, no desktop shortcuts, no PATH change.
  - **Silent install:** `msiexec /qn` is supported.
- **C-85 ACLs.** The install directory grants Read & Execute to ALL APPLICATION PACKAGES (S-1-15-2-1) and ALL RESTRICTED APPLICATION PACKAGES (S-1-15-2-2), inherited by every file. Only Administrators, SYSTEM and TrustedInstaller can write.
- **C-86 Uninstall.** `DllUnregisterServer` runs before any file is removed. Then the Run value and the install directory are removed. A DLL still loaded in a running process is removed at the next restart. Per-user data under `%LOCALAPPDATA%\RustPinyin\` is kept; this is documented in the README, and `rpy-ctl delete-my-data` removes it. After uninstall, new processes do not load the TIP.
- **C-87 Upgrade.** A major upgrade installs into a new `bin\<version>\` directory and points the COM registration at it, so running processes keep the old DLL. The old directory is removed once it is unlocked (at the latest after a restart). The old broker is sent `Shutdown` and the new one is started for the installing user.
- **C-88 Signing (M1).** M1 GitHub releases are **unsigned** or signed with a self-signed certificate for personal use, as the user chose. The release notes say Windows SmartScreen and Smart App Control may warn about or block an unsigned installer, and how to install a self-signed certificate. The release pipeline has an optional signing step (signtool, SHA-256, RFC 3161 timestamp) that is skipped when no certificate is configured. A Store listing needs a trusted certificate (B.8).
- **C-99 Checksum file (revision 5).** The build writes `<msi name>.sha256` beside the MSI. It is ASCII with no BOM and holds one line: the lowercase SHA-256 of the final MSI (after signing, if any), two spaces, the MSI's file name, and one LF. It holds no CR, so `sha256sum -c` accepts it.
- **C-100 Mixed versions and downgrade (revision 5).** Release 0.1.2 keeps `PROTOCOL_VERSION = 1`, `.rpylex` and `.rpyconv` format version 1, the store's `user_version = 1`, and the `state.toml` and `config.toml` schemas.
  - **0.1.2 TIP with a 0.1.1 broker** (until sign-out): learning, forgetting, the user layer and the script switch all work, because records are plain text to the broker.
  - **0.1.1 TIP still loaded in a running app:** it can read the 0.1.2 `system.rpylex` and `s2t.rpyconv`, and shows text as 0.1.1 did until the app restarts.
  - **Existing learned words:** nothing is migrated or rewritten. Every entry stays in the store and is offered in both scripts.
  - **Downgrade to 0.1.1:** uninstall 0.1.2 and install 0.1.1. The store opens with every entry, including those learned under 0.1.2.

## A.9 Invariants

- **INV-01 Determinism.** The same config, sources, script, overlay and key sequence give the same outcomes and views.
- **INV-02 would_handle has no side effects** and agrees with `handle_key` in every state.
- **INV-03 Page shape.** `candidates.len() <= page_size`; labels are `"1"..=len`; `highlighted < len` whenever the list is not empty. While composing, the list is never empty and no displayed text appears twice across all pages.
- **INV-04 Total engine.** No random sequence of up to 1,000 key events, script switches and mode switches, under any valid config, panics. The raw input never exceeds 64 chars.
- **INV-05 Idle after commit or escape.** After `commit = Some`, or after `Escape`, `composing` is false.
- **INV-06 No learning when disabled.** With `set_learning(false)`, `learn` is always `None`.
- **INV-07 Just learned goes first.** With learning on, after a commit for input I that learned the source text T, typing I again gives T, displayed for the current script, as candidate #1, in either script.
- **INV-08 Data readers are total.** For any bytes, `CompiledLexicon::from_bytes` and `CompiledConverter::from_bytes` return `Ok` or E-04/E-05, and every later lookup or conversion returns without panicking.
- **INV-09 Parsers are total.** `Config::parse`, `parse_state`, `UserStore::import`, `decode_frame` and `ShiftTapDetector::feed` never panic.
- **INV-10 Export and import round-trip.** Exporting, then importing into an empty store, gives the same set of `(text, syllables, count, last_used)`.
- **INV-11 No network.** `rpy_tip.dll`, `rpy-broker.exe` and `rpy-ctl.exe` import none of `ws2_32`, `winhttp`, `wininet`, `urlmon`, `webio`, `dnsapi` or `iphlpapi`. Their resolved dependency trees contain no HTTP, TLS or socket crate (reqwest, hyper, ureq, isahc, curl, rustls, native-tls, openssl, tokio with `net`, mio with `net`).
- **INV-12 Writers.** Only the broker writes under `%LOCALAPPDATA%\RustPinyin\data\`, and under `shared\` only `state.toml` and the initial `config.toml`. `rpy-ctl` writes only the export file the user named, and deletes data only through `delete-my-data`. `rpy-tip` writes nothing.
- **INV-13 No typed text in logs.** Logs and `Diag` messages hold only timestamps, component names, levels, error-code IDs and numbers. A canary string that is typed, learned, imported or exported never appears in any log file or `Diag` message.
- **INV-14 Sandboxed and secure hosts.** Where the policy has `broker = None`, the TIP opens no pipe and reads nothing under `data\`. It reads only `<install>\…` and `shared\config.toml` and `shared\state.toml`.
- **INV-15 No process-wide side effects.** Loading, activating and deactivating the TIP leaves the host's DPI awareness, error mode and unhandled-exception filter unchanged.
- **INV-16 Password fields.** In a Password or Pin scope: no key is eaten, no composition starts, no window is shown, nothing is learned, and Ctrl+Shift+F reaches the app.
- **INV-17 Portability and isolation.** `rpy-engine`, `rpy-dict` (all features) and the non-`cfg(windows)` parts of `rpy-core` build and pass their tests on `x86_64-unknown-linux-gnu`. `rpy-engine` does not depend on the `windows` crates. `rpy-tip` does not link SQLite.
- **INV-18 What you see is what you commit.** Every committed text from selection equals the concatenation of the displayed texts the user selected. Every `LearnRecord.text` is the source text. Switching the script never changes the user store.
- **INV-21 Simplified mode outputs Simplified (revision 5, reworded in revision 6).** With the shipped data, for every `system.rpylex` entry displayed in Simplified, the displayed text holds no char that has a row in the `t2s` character table and is not itself one of that row's values. The only exceptions are the five texts for which the `t2s` data itself emits such a char, as the value of the phrase or character row matched at that position (C-25). They are displayed exactly so: 八濛山 → 八濛山, 薴 → 苧, 薴悴 → 苧悴, 薴烯 → 苧烯 and 薺薴 → 荠苧. The list is closed: any other text that breaks the rule is a defect.
- **INV-22 Traditional mode does not rewrite Traditional text (revision 5).** For any source text for which `is_simplified` is false, the text displayed in Traditional equals the source text. With the shipped data this holds for each of the 1,000 multi-character essay words with the highest weights, after C-97.
- **INV-23 Compact data gives the same results (revision 6).** For any entries that `compile_lexicon` accepts, in any order and with duplicates (the user layer arrives unsorted), and any pattern:
  - `CompiledLexicon::lookup` returns exactly the entries whose syllable count equals the pattern's length and whose syllables match it element by element, each as often as it was given, with text, syllables, `weight` and `last_used` unchanged. If more than 10,000 entries match, it returns 10,000 of them (C-23). The order is not contractual, but it is the same on every call.
  - `has_prefix` is true exactly as A.2 defines it, and `len()` is the number of entries given.
  - `CompiledConverter` gives the same output as `MemoryConverter` with the same rows (first values), for any text.
- **INV-20 Unreadable input scope composes but never learns (revision 4).** For every `HostTraits` whose `scopes` equal `scopes_from_query(ScopeQuery::Failed)`, with any integrity, `app_container`, `secure_mode` and `config_learning`, and `read_only = false`: `host_policy` returns `learning == false`. When `app_container`, `secure_mode` and Low/Untrusted/System integrity are all false, it also returns `composition == true`. The TIP therefore emits no `LearnRecord` and sends no `Learn` message for such a field.
- **INV-19 Style contrast.** For both themes: `contrast_ratio(text, background) >= 7.0` and `contrast_ratio(index, background) >= 4.5`. For every accent colour, including `None`: `contrast_ratio(highlight_text, highlight_background) >= 4.5`, or, when no choice of white or black reaches 4.5, whichever of the two is higher.

## A.10 Visible-surface summary (for R-09)

| What appears on screen | When | Owner |
|---|---|---|
| Inline composition (dotted underline) in the document | While typing pinyin | Host document, written by the TIP |
| Candidate window (one row) | While candidates exist | TIP |
| Taskbar input indicator with the branding icon | Whenever the IME is the selected input method | Windows |
| `rpy-ctl` output | Only when the user runs it in a terminal | User's terminal |
| Nothing else (no settings app, toolbar, tray icon, notifications, dialogs) | — | — |

## A.11 Closed error taxonomy

Every error type maps to exactly one ID. IPC and log codes are the IDs themselves (`"E-16"`).

| ID | Name | Raised by | Meaning | What happens |
|----|------|-----------|---------|--------------|
| E-01 | ConfigInvalid | engine | `EngineConfig` out of range | Err; the engine is unchanged |
| E-02 | InvalidPinyin | engine | `LexEntry::parse` got an unknown syllable, empty text or empty pinyin | Err |
| E-03 | DataIo | dict | Lexicon or converter file missing or unreadable | Fallback per C-66 |
| E-04 | DataFormat | dict, tip | Wrong magic or version, or a converter for the wrong direction (C-66) | Same as E-03 |
| E-05 | DataCorrupt | dict | Structural check or checksum failed | Same as E-03 |
| E-06 | UserStoreIo | dict/broker | I/O or SQLite failure, or no backup to restore | Rolled back; logged; shown by `rpy-ctl status` |
| E-07 | UserStoreCorrupt | dict | Integrity check failed | Recovery per C-32 |
| E-08 | UserStoreVersionTooNew | dict | Schema is newer than this build | The store is untouched; no user layer |
| E-09 | ImportFormat | dict | Bad header, not UTF-8, or too large | The whole import is rejected |
| E-10 | ImportLine | dict | An invalid line | Skipped and reported |
| E-11 | ExportIo | broker | Cannot write the export file | Err to `rpy-ctl`; partial file deleted |
| E-12 | EntryInvalid | dict/broker | Learn or forget record breaks C-15 | Rejected |
| E-13 | ConfigParse | core | TOML syntax error, or the config file exists but cannot be read or is not UTF-8 | Last valid config kept |
| E-14 | ConfigSchema | core | Unknown key, wrong type, out of range, wrong schema, or file too large | Last valid config kept; names the key |
| E-15 | StateInvalid | core | `state.toml` unreadable or invalid | Script is Simplified |
| E-16 | BrokerUnavailable | ipc | Connect or request timeout, or no pipe | TIP degrades (C-65); `rpy-ctl` exits 1 |
| E-17 | ProtocolMismatch | ipc | Different protocol version | Disconnect; treated as E-16 |
| E-18 | Unauthorized | broker | Identity check failed, wrong client kind, learning off, or Learn rate limit exceeded | Disconnect (identity), or reject the request with `Error{"E-18"}` |
| E-19 | FrameInvalid | ipc | Bad frame or bad field value | The broker disconnects the client |
| E-20 | ServerIdentityInvalid | ipc client | The pipe server fails C-50 | Client sends nothing; treated as E-16 |
| E-21 | BrokerAlreadyRunning | broker | Pipe already served or squatted | Second instance exits 0 |
| E-22 | PathInvalid | broker | Export or import path breaks C-49 | Rejected |
| E-23 | RegistrationFailed | tip | COM, profile or category registration failed | Rolled back; the installer aborts |
| E-24 | Internal | tip | Panic caught by `ffi_guard` | Pass-through mode (C-68); `Diag` |
| E-25 | RenderFailed | tip | Rendering keeps failing | Window hidden; inline composition continues |
| E-26 | EditSessionFailed | tip | Host refused an edit session | Engine reset; the key passes through |
| E-27 | CaretUnavailable | tip | GetTextExt failed or gave an unusable rect (`resolve_caret` source is not `Host`) | Fallback position per C-90 |
| E-28 | InstallPrerequisite | installer | OS build below 22000 or not x64 | Install refused |
| E-29 | ProfileEnableFailed | ctl/installer | `InstallLayoutOrTip` failed | Message; the user can add the IME in Windows Settings |
| E-30 | SourceDataInvalid | dictc | Malformed upstream data line | Build fails with exit code 1 and the 1-based line number |

There are no other errors. Policy outcomes (pass-through in password fields, no learning in sandboxed hosts) are behaviour, not errors.

---

# Section B — Blueprint

## B.1 Stack summary (pinned)

| Layer | Choice | Version |
|-------|--------|---------|
| Licence | Open source on GitHub, **MIT OR Apache-2.0** (dual) for all project code. Bundled data keeps its own licence (B.1a) | — |
| Language | Rust, edition 2024, `rust-toolchain.toml` | 1.100.1 |
| Targets | `x86_64-pc-windows-msvc` (ships). `x86_64-unknown-linux-gnu` is used only for the INV-17 portability check | — |
| Native toolchain | MSVC v143 build tools + Windows SDK (rc.exe, signtool) | Windows SDK 10.0.26100.0 |
| Windows API | `windows` crate (TSF `Win32_UI_TextServices`, COM, Win32 UI and HiDPI, Direct2D, DirectWrite, UIA provider, Security and Authorization, Pipes, Memory, `UI_ViewManagement` for the accent colour and theme) | 0.101.0 |
| COM macros | `windows-core` | 0.101.0 |
| Candidate rendering | Direct2D + DirectWrite into a DIB, `UpdateLayeredWindow` | — |
| User dictionary store | SQLite 3 in WAL mode, **broker only** | `rusqlite` 0.44.0 (`bundled`) |
| Lexicon and converter storage | Own `.rpylex`/`.rpyconv`, read into compact in-memory structures (C-101, D-13) | `xxhash-rust` 0.8.21 (`xxh3`) |
| Config and state | TOML | `toml` 1.2.3, `serde` 1.0.230 (`derive`) |
| IPC | Length-prefixed JSON over a message-mode named pipe | `serde_json` 1.0.157 (was 1.0.154; bumped 2026-12-13 for RUSTSEC-2026-0649, -0650, -0659, user-approved) |
| Errors | Hand-written `Display` + `std::error::Error` impls (no crate). `Display` text has the form `E-xx: detail`, where `E-xx` is `code()` (revision 4) | — |
| Resources (icon, version info) and DLL exports | `rpy-tip`'s `build.rs` runs `rc.exe` from the Windows SDK to compile the `.rc` (branding icon, version info) into a `.res` for the linker, and passes the `.def` file (the four DLL exports) to the linker. No crate (revision 4) | Windows SDK 10.0.26100.0 |
| Test framework | `cargo test` (libtest), `proptest`, `tempfile` | 1.12.0, 3.27.0 |
| E2E framework | `uiautomation` + `SendInput` (through `windows`), driving inbox Notepad and `rpy-testhost` | 0.26.0 |
| Lint | `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings` | toolchain |
| Auth | OS identity only (pipe token checks, C-48 and C-50) | — |
| Installer | WiX Toolset MSI (`wix` .NET tool). The project is non-commercial open source, so WiX's Open Source Maintenance Fee does not apply (Q-04, resolved) | 7.0.1 |
| Signing | M1: unsigned or self-signed (C-88). Store milestone: a certificate that chains to the Microsoft Trusted Root Program | — |
| CI | GitHub Actions: `windows-2025` (build, lint, acceptance); `ubuntu-24.04` (INV-17) | — |
| Deploy target | GitHub Release: MSI for Windows 11 x64, build 22000 or later | — |
| Staging | A clean Windows 11 x64 VM or Windows Sandbox with the MSI installed, in an interactive session (Q-07) | — |
| **Acceptance test directory** | **`tests/acceptance/`** (package `rpy-acceptance`); smoke E2E in **`tests/acceptance/smoke/`** (package `rpy-smoke`) | — |

Removed since revision 1: `slint`, `slint-build`, `png`. Removed in revision 4: `thiserror`, `embed-resource`. Removed in release 0.1.1, recorded here in revision 6: `memmap2`.

**Direct2D feature set (revision 4 clarification).** The `windows` 0.101.0 features for the candidate window renderer include `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_DirectWrite`, `Win32_Graphics_Dxgi_Common` and `Win32_Graphics_Gdi` (for the DIB and `UpdateLayeredWindow`). The renderer is Direct2D + DirectWrite as pinned above; GDI drawing is not a substitute.

**Allowed dependencies:** exactly the crates in this table, plus whatever they pull in transitively. Any other direct dependency needs a `design.md` revision.

### B.1a Bundled data (vendored in `data/sources/`, pinned in `data/sources/SOURCES.toml`)

| Data set | Use | Licence | Pin |
|----------|-----|---------|-----|
| `rime/rime-luna-pinyin` (`luna_pinyin.dict.yaml`) | System lexicon readings | LGPL-3.0 | Commit SHA + SHA-256 per file |
| `rime/rime-essay` (`essay.txt`) | System lexicon frequencies | LGPL-3.0 | Commit SHA + SHA-256 |
| `BYVoid/OpenCC` (`data/dictionary/STPhrases.txt`, `STCharacters.txt`) | Simplified→Traditional converter (OpenCC standard `s2t`, C-97 forms), for entries in Simplified spelling (C-19) | Apache-2.0 | Commit SHA + SHA-256 |
| `BYVoid/OpenCC` (`data/dictionary/TSPhrases.txt`, `TSCharacters.txt`), revision 5 | Traditional→Simplified converter (`t2s`), and the C-97 tie rule at build time | Apache-2.0 | The same commit as the row above + SHA-256 |

**Licence analysis (Q-03, resolved: open source, MIT OR Apache-2.0):**
- **MIT OR Apache-2.0 code with LGPL-3.0 data.** These are compatible when the data ships as a separate work, which it does: `system.rpylex` is a separate data file, not linked into any binary. The project code stays MIT OR Apache-2.0. The compiled lexicon and its Rime sources are distributed under LGPL-3.0.
- **What we do to meet LGPL-3.0:**
  - Ship the LGPL-3.0 and GPL-3.0 texts.
  - Ship the upstream source files and the exact commit.
  - Ship `rpy-dictc` (in the repo) so anyone can rebuild or replace the file.
  - Put no technical barrier on replacing it: it sits under Program Files, where an administrator can replace it.
- **Apache-2.0 (OpenCC).** Fully compatible. We ship the licence text and the NOTICE, and keep attribution in `licenses\` and the README.
- **GitHub release.** No issue.
- **Later Microsoft Store listing: low risk, with one thing to check.**
  - An IME can only go to the Store through the MSI/EXE path (B.8), so the same MSI and the same licence files are delivered.
  - Users install to Program Files, so the replaceable-file property holds.
  - Partner Center lets the publisher supply its own licence terms, so no Store terms add restrictions on top of LGPL-3.0.
  - The remaining risk is interpretive: the LGPL is a licence written for libraries, here applied to data.
  - If you want no copyleft at all in the Store build, the fallback is a permissive lexicon: `mozillazg/pinyin-data` + `phrase-pinyin-data` (MIT) with frequencies from the jieba dictionary (MIT). It is weaker at choosing readings for polyphonic characters. Recommendation: keep Rime for M1 and revisit before the Store milestone (no decision needed now).

## B.2 Components

```
             +--------------- any host process (untrusted: Win32 / WinUI / UWP / AppContainer / elevated) ---------------+
 TSF keys -->| rpy_tip.dll [Rust cdylib, windows 0.101]                                                                 |
             |  TSF glue: TextInputProcessorEx, KeyEventSink + ShiftTapDetector, preserved key Ctrl+Shift+F,            |
             |            composition + display attribute, compartments, UIElement   (no language-bar items)            |
             |  CandidateWindow: layered one-row popup, D2D/DirectWrite, built-in Style, UIA provider, WinEvents        |
             |  rpy-engine (pure Rust) + rpy-dict readers (lexicon, s2t, t2s: one copy per process; user layer)         |
             |  rpy-core (config, state, policy, placement)   BrokerClient (only when policy.broker != None)            |
             +--------+------------------------------+------------------------------------+-----------------------------+
                      | read-only                    | read-only                          | named pipe + read-only shared-memory user layer
                      v                              v                                    v
   %ProgramFiles%\RustPinyin\ (admin-writable;   %LOCALAPPDATA%\RustPinyin\shared\    +---------------------------------------+
   readable by AppContainers)                    config.toml (user edits by hand),     | rpy-broker.exe  [no window, Medium IL,|
   bin\<ver>\rpy_tip.dll, rpy-broker.exe,        state.toml (broker writes)            |  one per user session, HKLM Run]      |
   rpy-ctl.exe, data\system.rpylex,              readable by AppContainers             |  UserStore (rusqlite) -> data\        |
   data\s2t.rpyconv, data\t2s.rpyconv, licenses\                                       |  user layer, state.toml, backups, logs|
                                                                                       +-------------------^-------------------+
                                                     rpy-ctl.exe (console, user-run) ---- named pipe ------+
   Build time: rpy-dictc (Rime + OpenCC sources -> .rpylex / .rpyconv).   Install: WiX MSI (elevated) -> Program Files, HKLM COM + TSF profile, HKLM Run.
```

| Component | Crate | Runs in | Responsibility |
|-----------|-------|---------|----------------|
| Engine | `rpy-engine` | inside the TIP | A.2. Pure logic, no I/O |
| Dictionary | `rpy-dict` | TIP (readers only), broker (`store`), dictc | A.3 |
| Core | `rpy-core` | TIP, broker, ctl | A.4 and the IPC types |
| TIP | `rpy-tip` | every host process | A.6, A.7 |
| Broker | `rpy-broker` | own process, Medium IL, no UI | A.5; the only writer of `data\` and `state.toml` |
| Ctl | `rpy-ctl` | user's terminal | C-80–C-83 |
| Dict compiler | `rpy-dictc` | build machine | C-28 |
| Installer | `installer/` (WiX) | msiexec, elevated | A.8 |

### Decision notes

- **D-01 Engine in-process, user data behind a broker.** Microsoft's IME requirements say an IME loaded into an app container is bound by its rules, that read-only dictionaries belong under Program Files, and that getting around AppContainer rules can get an IME treated as malware. So the engine, the lexicon and the converter run in-process, which works in every host even when the broker is down. The learned dictionary has a single writer at Medium integrity and is shared only with same-user, non-sandboxed processes.
- **D-02 Sandboxed hosts get no learned words in M1** (Q-02). They get the system lexicon and Traditional conversion, but not the user layer, and they learn nothing. An opt-in read-only copy is planned for M2.
- **D-03 Shared memory for the user layer**, so the many processes that load the TIP do not each hold a copy. (Note, revision 6: since 0.1.1 the TIP copies the section and builds its own reader, so each instance does hold a copy of the learned words. It is normally small, and it gets the compact form of C-101 too, because the reader is the same.)
- **D-04 SQLite in the broker only.** WAL crash safety, an integrity check, transactional import and online backup. It is never linked into host processes.
- **D-05 No Settings app; config file plus `rpy-ctl`** (user item 6). Options are few and edited by hand, with a commented template the broker creates and `rpy-ctl check-config` for validation. The original request asked for user-dictionary import, export and clear; a console tool provides them without putting any app on screen (Q-10).
- **D-06 OpenCC standard `s2t` data for Traditional.** It is Apache-2.0, is the de facto standard, and has phrase-level conversion (for example 头发 → 頭髮 and 发展 → 發展). Conversion is applied when text is displayed, so learning carries across scripts (C-19) and switching scripts is instant and lossless. Hong Kong variants are M2. **Revision 5:** storage is source text, not Simplified text, and `s2t` is now used only for entries in Simplified spelling (D-12).
- **D-07 Script persisted per user through the broker.** Users expect the S/T choice to be global and to survive restarts. The TIP cannot write files (it runs in sandboxed hosts), so the broker writes `state.toml` into the AppContainer-readable `shared\` directory, and every TIP, sandboxed ones included, reads it there. Chinese/English mode is per TIP instance and is not persisted; each instance starts in Chinese, which matches Microsoft's guidance to default the IME mode to on.
- **D-08 Shift-tap rule.** Shift is never eaten, so app shortcuts and selection keep working. The 500 ms limit and the "no other key, no modifier, no mouse button down" rules filter out Shift used as a modifier (C-89).
- **D-09 Ctrl+Shift+F as a TSF preserved key.** That is the TSF way to claim a global hotkey before the app sees it. It conflicts with some app shortcuts (VS Code "Find in Files", the Word font dialog), so `traditional_hotkey = false` gives the key back (Q-11).
- **D-10 No language-bar item** (user item 6). TSF does not require one. Indicator compatibility needs only the profile's branding icon and the SYSTRAYSUPPORT and IMMERSIVESUPPORT categories. As a result, the current Chinese/English mode is not visible anywhere (Q-09).
- **D-11 MSI through WiX, per-machine.** MSIX cannot register an in-process TSF text service. A versioned DLL folder avoids restarts on upgrade. The same MSI serves a later Store listing (B.8).
- **D-12 The lexicon stays Traditional; Simplified is produced at output (revision 5).** Traditional to Simplified is nearly lossless, while the reverse has to guess (了 or 瞭, 干 or 幹). Keeping Traditional storage also leaves every word learned under 0.1.1 valid without a migration.
  - **著/着.** Merging 着 into 著 for Taiwan loses a distinction that Simplified needs. The reading brings it back: in the Rime dict's words, 著 is read `zhu` and 着 is read `zhe`, `zhao` or `zhuo`. This was chosen over a generated phrase list, because it also covers single characters, sentences and words the user already learned.
  - **`s2t` still ships.** Imported Simplified entries need it in Traditional mode, and a 0.1.1 DLL still loaded in a running app opens it.
- **D-13 Compact memory, not a mapped file (revision 6).** Mapping `system.rpylex` would let all apps share its pages, but:
  - it needs `unsafe` code, and a read error on a mapped page raises an exception inside the host app, which `ffi_guard` cannot catch (C-68; this is why 0.1.1 dropped it);
  - an open mapping keeps Windows from replacing the file during an upgrade;
  - the version 1 file is not searchable in place, so a new format would be needed, and a 0.1.1 DLL still running could not read it (C-100).

  A compact private copy plus sharing within the process (C-102) meets the goal without these risks. The cost: each app still holds its own copy, within C-101.

## B.3 Trust boundaries

| ID | Boundary | Untrusted side | Where input becomes trusted / authorisation |
|----|----------|----------------|---------------------------------------------|
| TB-1 | Host ↔ TIP | The host: bogus rects, refused edit sessions, ended compositions, odd call orders | Rect validation (C-72); InputScope honoured for privacy (C-44); `ffi_guard` on every entry point (C-68) |
| TB-2 | TIP ↔ broker (pipe) | Any same-user process can connect | Identity check (C-48), validation and rate limit (C-49), frame limits (C-46); client checks the server (C-50) |
| TB-3 | `rpy-ctl` ↔ broker | Same as TB-2 | Operations limited by client kind (C-48); path checks (C-49) |
| TB-4 | Files ↔ readers | `config.toml` (user-edited; parsed in every host, sandboxed ones included), `state.toml`, import files, Program Files data | Size limits and total parsers (C-37, C-40, C-35, INV-09); data files bounds-checked (C-27) |
| TB-5 | Shared-memory user layer ↔ TIP | Written by the broker, read-only to clients | Owner-only DACL (C-47); bounds-checked reads |
| TB-6 | Installer ↔ system | Runs elevated | Writes only Program Files, the COM and TSF registration (through the APIs), and HKLM Run (C-84–C-87) |

**Security signals, resolved in coding:**
1. Keystrokes are sensitive. Password and PIN scopes turn the IME off (INV-16). Private scopes, the secure desktop and sandboxed hosts never learn (C-44). No network (INV-11). No typed text in logs (INV-13).
2. A same-user Medium-integrity process can read or poison the user dictionary through the broker. This is accepted: such a process could already read the SQLite file.
3. A malformed `config.toml` or `state.toml` is parsed in every host: size limits and total parsers.
4. Pipe squatting before the broker starts is blocked by the first-instance pipe (C-51) and the server check (C-50).
5. Processes that allow only Microsoft-signed DLLs will not load the TIP. This is a documented known limitation.

**Logical completeness:** the error taxonomy is closed (A.11). There is one writer per file (INV-12), and the user layer uses immutable generations. Retry rules are defined (C-65), as are host-ended compositions (C-62), Shift-tap ambiguity (C-89), the S/T toggle mid-composition (C-18) and its persistence (C-40), and fallbacks for an invalid config, state or data file.

## B.4 Persistence map and migration

| Data | Location | Format | Writer | Readers | ACL |
|------|----------|--------|--------|---------|-----|
| System lexicon | `%ProgramFiles%\RustPinyin\data\system.rpylex` | `.rpylex` v1 | Installer | TIP | C-85 |
| S→T converter | `…\data\s2t.rpyconv` | `.rpyconv` v1 | Installer | TIP | C-85 |
| T→S converter (revision 5) | `…\data\t2s.rpyconv` | `.rpyconv` v1 | Installer | TIP | C-85 |
| Config | `%LOCALAPPDATA%\RustPinyin\shared\config.toml` | TOML schema 1 | Broker (template, once), then the user by hand | TIP, broker, ctl | B.6 shared |
| Script state | `…\shared\state.toml` | TOML schema 1 | Broker | TIP | B.6 shared |
| User dictionary | `…\data\userdict.sqlite3` (+WAL/SHM) | SQLite, `user_version = 1`; one row per `(text, syllables)` with count, last_used, created | Broker | Broker | B.6 data |
| Backups / corrupt / replaced | `…\data\backup\`, `…\data\corrupt\`, `…\data\replaced\` | SQLite copies | Broker | User (manual recovery) | B.6 data |
| User layer | Session-local named section per generation | `.rpylex` v1 (UserLayer) | Broker | TIP (Medium and High hosts) | Owner SID only |
| Logs | `…\data\logs\broker.log` | Text, 1 MiB × 3 | Broker | User | B.6 data |

**Migration:** this is the first release, so no data exists yet. Publisher Phase 4's forward/backward check becomes: install, uninstall, reinstall, and confirm the user dictionary and `state.toml` survive. Rules for later releases:
- User-store changes are additive only and bump `user_version`. The broker runs them after a C-33 backup.
- Rollback means reinstalling the old version. The old broker sees the newer schema, raises E-08 and runs without a user layer; `rpy-ctl restore-backup --yes` returns to the pre-migration copy.
- Renames and type changes use expand-contract over two releases.
- `config.toml` and `state.toml` schemas change only together with a reader that accepts both versions.
- Data files are replaced by the installer, never migrated.

**Release 0.1.2 (revision 5):** no migration. The store schema and its contents are untouched (C-29, C-100). Publisher check on staging, or on the user's PC: with words learned under 0.1.1, install 0.1.2, confirm that they appear in both scripts and learn one more word; then go back to 0.1.1 and confirm that `rpy-ctl status` still counts every entry.

## B.5 Process model

- The TIP is created per GUI thread by TSF (apartment-threaded). Each instance has one engine, at most one broker connection, and at most one candidate window. The instances in a process share one read-only copy of the system lexicon and the converters (C-102).
- The broker is started by HKLM Run at logon, by a TIP in a Medium host (C-65), or by `rpy-ctl`. It never starts from elevated, sandboxed or secure-desktop hosts. It has one instance per user session and never shows UI.

## B.6 File-system ACLs

- `%LOCALAPPDATA%\RustPinyin\shared\`: owner, SYSTEM and Administrators have Full Control; **S-1-15-2-1 and S-1-15-2-2 have Read & Execute**, inherited by children. It holds no personal data, only the options and the script choice.
- `%LOCALAPPDATA%\RustPinyin\data\`: the profile default (owner, SYSTEM, Administrators). No AppContainer access.
- Program Files: C-85.

## B.7 Testing

**Acceptance (locked; written by the Reviewer in Phase 1.5)** is the package `rpy-acceptance` in `tests/acceptance/`. Every test names its C-, E- or INV- ID.
- **Portable tests** (engine, dict, core, including the conversion algorithm, the Shift-tap detector, style contrast, placement and policy) use fixtures in `tests/acceptance/fixtures/`: MemoryLexicon and MemoryConverter data, small Rime, essay and OpenCC excerpts, configs, state files and import files. They run on Windows and Linux.
- **Windows-only tests** (`#[cfg(windows)]`):
  - The broker and IPC, started in-process with `rpy_broker::start` on a unique pipe and temporary directories.
  - `registration_plan`.
  - The `rpy-ctl` exit codes, using the binary from `RPY_BIN_DIR`. Tests that need a broker start one on `default_pipe_name()` plus a unique suffix and point `rpy-ctl` at it through `RPY_PIPE_NAME` (C-80).
  - INV-11, by reading PE import tables from the binaries in `RPY_BIN_DIR`.
  - The INV-13 canary.
- **Binary locations:** every test that runs a built binary (`rpy-broker`, `rpy-ctl`, `rpy-dictc`, `rpy_tip.dll`) finds it in `RPY_BIN_DIR`, defaulting to `<workspace root>/target/release`. Build first with `cargo build --release --workspace`.
- **Seams (revision 3):** C-90, C-91 and C-92 are portable tests of pure `rpy-core` functions.
- **Release-only tests:** C-24 latency, using the real data from `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER` and, from revision 5, `RPY_T2S_CONVERTER`. The parts of C-19, C-94 to C-98, INV-21 and INV-22 that speak of the shipped or pinned data use the same variables. A missing variable fails the test.
- **Memory tests (revision 6), release-only, same variables:** C-101 on Linux and Windows, and the memory limits of C-102 on Windows, through `rpy_tip::data::load_system`. Each runs in a test binary of its own with a counting global allocator.
- **INV-23** is a portable property test against a plain scan of the entries. (`MemoryLexicon` looks only at its first 10,000 entries, so it is a valid reference only for sets up to that size.) A release-only run repeats it on `system.rpylex` with a fixed set of patterns, abbreviations included.
- **CI only, on the built MSI (revision 5):** the MSI size (C-98), the `t2s.rpyconv` file (C-84) and the checksum file (C-99).
- **Commands:** `cargo test -p rpy-acceptance` and `cargo test -p rpy-acceptance --release`. Before Phase 2 the tests fail to compile, which counts as red.

**Smoke E2E** (`tests/acceptance/smoke/`, package `rpy-smoke`, Phase 4 only). All tests are `#[ignore]` and run with `cargo test -p rpy-smoke -- --ignored --test-threads=1` on the staging VM, against the installed MSI found through `RPY_SMOKE_INSTALL_DIR` (default `%ProgramFiles%\RustPinyin`).
- **Test host:** the package builds `rpy-testhost.exe`, a Win32 window with a normal edit box and an `IS_PASSWORD` edit box (set with `SetInputScope`), which can relaunch itself inside an AppContainer.
- **How the tests drive it:** select the IME with `Set-WinDefaultInputMethodOverride -InputTip "0804:{CLSID}{PROFILE}"`, type with `SendInput`, and read document text and the candidate list through UIA (`IME_Candidate_Window`).

**Primary user journeys (one smoke test each):**
- **J-01 Full pinyin, no extra UI.** In Notepad, type `nihao`, then Space. Notepad contains `你好`. After the commit, no visible top-level window belongs to `rpy-broker.exe`, and the candidate window is hidden.
- **J-02 Candidate window and paging.** Type `shi`. `IME_Candidate_Window` appears one row high, on the caret's monitor. Press `/`, then `3`. The committed text equals the Name of item 3 on page 2.
- **J-03 Learning.** Type `shi` and commit candidate 4 (text X). Type `shi` again: candidate 1 is X. Press Space: X is committed.
- **J-04 Shift tap and punctuation follow the mode.** Type `ni`, tap Shift: `ni` is committed and the mode is English. Type `ok,`: the text gains `ok,` (ASCII comma). Tap Shift, type `,`: the text gains `，`.
- **J-05 Ctrl+Shift+F.** Press Ctrl+Shift+F, type `fazhan`, then Space: `發展` is committed. Start a new Notepad process, type `fazhan`, then Space: `發展` again (the state persisted). Press Ctrl+Shift+F, type `fazhan`, then Space: `发展`.
- **J-06 Config pickup.** Write `config.toml` with `page_size = 7`. In Notepad, type `shi`: the candidate window shows 7 items.
- **J-07 Password field.** In the testhost password box, type `nihao`: no candidate window appears and the box receives the raw keys.
- **J-08 Sandboxed host.** In the testhost running inside an AppContainer, type `nihao`, then Space: the text is `你好`, and the broker's `Status` entry count does not change.
- **J-09 Uninstall.** Uninstall the MSI. The 0804 profile is no longer listed, and a new Notepad process does not load `rpy_tip.dll`.
- **J-10 Simplified output and a multi-reading word (revision 5).** In Simplified mode, type `xuexi`, then Space: `学习` is committed. Press Ctrl+Shift+F, type `xuexi`, then Space: `學習` is committed.

## B.7a Clauses verified outside the acceptance suite (revision 3, G-2)

The acceptance suite is the gate for everything except the items below. **Decision rule:** a pure-function seam was chosen wherever the logic can be lifted out of the TSF or Win32 callback at no cost and with no release risk (option a). Anything that needs a live TSF host misbehaving, GPU device loss, specific hardware, or a person watching is reclassified (option b). **No fault-injection switch (cargo feature or environment variable) is added to `rpy-tip`, `rpy-broker` or `rpy-ctl`.** A DLL loaded into every process on the machine should have no hidden mode, and keeping it out removes the risk of one being enabled in a release build.

| Item | Choice | How it is verified | Why |
|---|---|---|---|
| E-27 / C-72 caret fallback | **(a) seam** | C-90 `resolve_caret`, acceptance-tested. Auditor checks the TIP calls it and reports E-27 | The decision is pure logic. Only `GetTextExt` itself needs a host |
| C-65 queue bound and retry interval | **(a) seam** | C-91 `OutboundQueue` and C-92 `RetryGate`, acceptance-tested. Auditor checks the TIP uses them with 256 and 30,000 ms | Cheap to lift out, and deterministic with an injected clock |
| C-65 "≤ 50 ms on the UI thread per key press" | (b) | Auditor review: all pipe I/O happens off the UI thread or with timeouts that sum to 50 ms or less. Manual check: with the broker suspended, typing in Notepad does not stall | A timing bound inside a live host; flaky in CI |
| E-25, C-78 render failure | (b) | Auditor review of the device-lost and recreate path, and of "hidden window, inline continues". Manual check: unplug or disable the display adapter driver on the staging VM, if possible | Needs GPU device loss |
| E-26 edit session refused | (b) | Auditor review: a refused or failed `RequestEditSession` resets the engine and passes the key through | Needs a misbehaving TSF host. Inbox hosts do not refuse |
| E-29 `InstallLayoutOrTip` failure | (b) | Auditor review of the error mapping (exit 1, prints E-29). Manual check: run `rpy-ctl enable` with the IME unregistered | One API-call error path; forcing it needs system state changes |
| C-68 panic inside a TSF callback | (b) | `ffi_guard` semantics are acceptance-tested (C-45). Auditor checks that every export and COM method body is wrapped, that `panic = "unwind"` is set for `rpy-tip`, and that the pass-through state exists | Triggering a real panic in a callback needs a fault seam, which is rejected above |
| C-88 signing step | (b) | Auditor reviews the release pipeline. The Publisher (Phase 4) confirms an unsigned build when no certificate is configured | Pipeline behaviour, not code |
| C-63 TIP side (no files written, text only in memory) and INV-12 TIP part | (b) | INV-11 (no network) stays an acceptance test. Auditor review: `rpy-tip` has no file-write, registry-write (outside `DllRegisterServer`) or logging calls. Manual check: Process Monitor during J-01 shows no writes by the host from `rpy_tip.dll` | Absence of writes cannot be asserted from outside a live host without tracing |
| C-64 compartments | (b) | Auditor review. Manual check: toggling the conversion mode with the system shortcut is reflected, and a Shift tap updates the compartment (inspected with a TSF compartment viewer, or by observing J-04 behaviour) | Needs a TSF thread manager in a real host |
| C-102 inside the DLL (revision 6) | (a) + (b) | Sharing, release, retry and memory are acceptance-tested through `data::load_system`. Auditor review: activation gets the data only there, `Deactivate` drops every reference (engine included), loading makes no COM or window call, and the sharing state does not count in `DllCanUnloadNow` | The DLL's own heap cannot be counted from outside |
| C-73 multi-monitor DPI | (b) | Placement maths is acceptance-tested (C-43). Manual check on real hardware with two monitors at different scaling (for example 100% and 150%): the window renders crisply at the right size on each and follows the caret across | Needs physical monitors; VMs usually have one virtual display |
| C-76 UIA events | (b) | The static UIA tree (AutomationId, Names, IsSelected, BoundingRectangle) is checked by smoke J-02. Manual check: Accessibility Insights for Windows (event recording) shows MenuOpened, MenuClosed and SelectionItem_ElementSelected; Narrator reads candidates | Event delivery timing makes automated assertions flaky |

**Who runs the manual checks:** the Auditor records its review per item in its Phase 3 report. The manual checks form a checklist that the user (or the orchestrator on the staging VM, for items that do not need hardware) runs in Phase 4 before the production release, with the results recorded in the Phase 4 report. The multi-monitor check (C-73) needs the user's own machine.

## B.8 Packaging, signing and the Microsoft Store (later)

- **M1 (GitHub release):**
  - Pipeline: build the workspace → build `system.rpylex`, `s2t.rpyconv` and `t2s.rpyconv` with `rpy-dictc` from the vendored sources → optional signing → WiX 7.0.1 MSI → attach to a GitHub Release with SHA-256 checksums (C-99).
  - **The MSI is built in CI only (revision 4).** A GitHub Actions job on `windows-2025` installs the .NET SDK and WiX 7.0.1 as a dotnet tool (`dotnet tool install wix --version 7.0.1`), builds the MSI from the WiX sources in `installer/`, and uploads it as a workflow artifact (and, for tagged releases, to the GitHub Release). Developers do not need WiX or the .NET SDK locally; the staging VM gets the MSI from the CI artifact.
  - Builds are unsigned or self-signed (C-88). Staging uses a self-signed certificate trusted on the VM.
  - Any signing credentials stay in CI, never in the agent session.
- **Data vendoring needs network access, which the Coder does not have.** Before Phase 2, the orchestrator (with your OK, Q-06) downloads the pinned Rime and OpenCC files into `data/sources/` and records their commits and SHA-256 values.
- **What a Microsoft Store listing would need (M3; nothing to do now):**
  1. **Packaging:** MSIX cannot register an in-process TSF text service, so the listing must use Partner Center's **MSI/EXE app** path. That means submitting this MSI, hosted at a versioned HTTPS URL whose binary never changes after submission, with silent install supported (C-84 already does this).
  2. **Signing:** the MSI and every PE file inside it must be Authenticode-signed with a certificate that chains to a CA in the Microsoft Trusted Root Program. Self-signed certificates are rejected, and the Store does not re-sign MSI/EXE submissions. Options: Azure Artifact Signing, or an OV/EV certificate.
  3. **Updates:** Store-managed updates are not available on the MSI/EXE path. Updates come from new submissions, or an updater, which would need its own approval for network access.
  4. **Listing requirements:** a Partner Center developer account, a privacy policy (ours says nothing is collected or sent), an age rating, and passing certification (up to about three business days).
  5. **Licences:** see the B.1a analysis (low risk; revisit the LGPL data before submitting).

## B.9 Open questions

**Resolved in revision 2 (user answers):**
- **Q-03 Licence → resolved.** Open source on GitHub, MIT OR Apache-2.0, with Rime LGPL-3.0 data kept as separate files. The Store risk is assessed in B.1a. The Slint and word-list parts are gone along with those features.
- **Q-04 WiX → resolved.** The project is non-commercial open source, so WiX is fine.
- **Q-05 Signing → resolved for M1.** Unsigned or self-signed builds for personal use. The Store needs a Trusted Root certificate (B.8).
- **Removed:** shuangpin, skins, word lists, the Settings app, the mode button.

**Resolved at approval (2026-12-05, the user: "Approve with defaults"):**
- **Q-01 M1 cut → resolved: yes.** x64 only; no 32-bit apps until M2.
- **Q-02 Sandboxed apps → resolved: yes.** No learned words and no learning in AppContainer apps (Start search, Store apps) in M1.
- **Q-06 Data download → resolved: yes.** The orchestrator downloads the pinned Rime and OpenCC data files before Phase 2.
- **Q-07 Smoke environment → resolved: yes.** A local Windows 11 VM or Windows Sandbox in an interactive session.
- **Q-08 Name and icons → resolved: yes.** Display name "RustPinyin", with placeholder black-and-white branding icons.
- **Q-09 Mode visibility → resolved: off.** No 中/英 mode icon in the taskbar input indicator (C-69 stands as written).
- **Q-10 `rpy-ctl` console tool → resolved: yes.** `rpy-ctl` handles export, import, clear and restore of the user dictionary (C-80–C-83).
- **Q-11 Ctrl+Shift+F conflicts → resolved: yes.** Ctrl+Shift+F is taken while the IME is active; `traditional_hotkey = false` gives it back (C-60).
- **Q-12 Traditional standard → resolved: yes.** OpenCC standard Traditional (`s2t`) in M1; Taiwan and Hong Kong variants in M2.

No questions remain open from revision 2.

**Revision 3, resolved at approval (2026-12-05, the user: "Approve revision 3"):**
- **Q-13 Manual checks → resolved: yes.** The B.7a (b) items are verified by Auditor review plus a Phase 4 manual checklist. The user runs the two-monitor DPI check (C-73) if they have a second monitor; otherwise C-73 is recorded as Auditor review only.

**Revision 5, decided by the user on 2026-12-31 (defaults accepted):**
- **Q-14 Duplicate spellings in Traditional mode.** 于是 and 於是 are both listed, with 於是 first (C-97). Default: keep both. The alternative, hiding the Simplified-looking spelling, would also hide valid Taiwan spellings such as 公布.
- **Q-15 Larger lexicon.** The lexicon grows from about 279k to at most about 510k entries, and every app that loads the input method holds its own copy in memory. Default: accept, within the C-98 limits. The alternative is to leave out the rarest essay words. **Superseded in revision 6** by the user's request for a lightweight input method: all the words stay, but the memory limits of C-101 and C-102 apply.

**Revision 6:** no open question. Approval covers the limits in C-101 and C-102.
