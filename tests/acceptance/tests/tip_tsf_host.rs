//! Acceptance tests: the release `rpy_tip.dll` driven through a real TSF thread manager in this process. Fix path
//! "keys not eaten while composing" (fix_notes/0006-c59-keys-dropped-while-composing.md §6, option A). Covers C-59,
//! C-60, C-61, C-62, INV-16, E-26 and the SEC-01 single-context protection. Windows-only. Written by the Reviewer
//! (Fix path step 2); locked. Fix 0007 (context sinks and focus, fix_notes/0007 §6) adds C-58 and C-72 at the end.
//!
//! Every test is `#[ignore]`: it needs an interactive Windows desktop with TSF, so CI runs it with `--ignored` in the
//! seam step of `.github/workflows/sdlc-ci.yml` (fix note §9, D-3 (i)).
//!
//! The harness (fix note §6):
//! - `rpy_tip.dll` is copied from `RPY_BIN_DIR` (default `target/release`) into a new temp folder, laid out as an
//!   install (`<root>\bin\<version>\rpy_tip.dll`, `<root>\data\`). No `rpy-broker.exe` is put there, so the TIP can
//!   never launch a broker. `<root>\data\` gets a small synthetic system lexicon (Simplified text) and converter
//!   built with `rpy-dict` (re-baseline 2026-12-28: the real lexicon stores Traditional text, so it cannot show a
//!   script toggle). Revision 5 (0.1.2 baseline): the converter carries id `s2t` and a `t2s.rpyconv` (id `t2s`) is
//!   written beside it, as C-66 requires; the C-66 tests use two more isolated copies with their own data (a
//!   Traditional-source lexicon, and converters with each other's id). The copy is loaded once and never freed. Nothing is registered: the text service comes from the DLL's own `DllGetClassObject`.
//! - Each test runs on its own STA thread (one TSF thread manager per thread), and the tests are serialised.
//! - The thread manager is activated with `TF_TMAE_NOACTIVATETIP` (no installed text service is started in this
//!   thread, so a RustPinyin installed on the PC never runs here) and `TF_TMAE_SECUREMODE`. In secure mode the C-44
//!   policy gives `broker = None`, so the TIP never touches the broker pipe: no `Learn`, `SetScript` or `Diag` can
//!   reach a broker that may be running for the user (C-65: `None` never touches the pipe). Composition is allowed in
//!   secure mode, so key handling is unchanged.
//! - The TIP reads the user's `%LOCALAPPDATA%\RustPinyin\shared\config.toml` and `state.toml` read-only (INV-12). The
//!   harness never writes there. A user config with `traditional_hotkey = false` makes the C-60 test fail with a note.
//! - The document is a minimal `ITextStoreACP` written here: a text buffer, one selection, synchronous lock grants,
//!   an InputScope it reports through `GUID_PROP_INPUTSCOPE`, a switch that refuses synchronous read locks, and
//!   "foreign" selection changes notified through `ITextStoreACPSink::OnSelectionChange`. It observes compositions
//!   through `ITfContextOwnerCompositionSink`. The harness also advises its own `ITfTextEditSink` on the context, so it
//!   can tell whether TSF reported a foreign change at all, and whether TSF says the TIP wrote (`InWriteSession`).
//! - The TIP is activated with a proxy thread manager written here (re-baseline 2026-12-28, fix note §6 amendment).
//!   Real TSF refused `AdviseKeyEventSink` from a text service it did not activate (CI run 52272889263: `ActivateEx`
//!   E_INVALIDARG with both client ids). The proxy captures the key sink and the preserved keys and forwards every
//!   other call (focus, documents, `ITfSource` sinks, compartments, active flags) to the real thread manager, logging
//!   each call and its HRESULT. The TIP's client id is the one real TSF grants a probe edit session to.
//! - Keys: the harness calls the captured sink's `OnTestKeyDown`/`OnKeyDown` (and the matching key-ups) with the real
//!   focused context on the STA thread; Ctrl+Shift+F is `OnPreservedKey`, called only when the TIP preserved it
//!   (otherwise the key reaches the app). Contexts, edit sessions, OnEndEdit, compositions and focus are real TSF.
//!   What this no longer shows: how the real `ITfKeystrokeMgr` routes keys and orders its calls.
//!
//! Results:
//! - A setup failure, or a step that proves the harness cannot route keys or report a foreign change, fails the test
//!   with `INCONCLUSIVE (harness, not a product result)`, as `tip_unload.rs` does. It never passes.
//! - `c59_c61_control_test_then_keydown_composes_ni` is expected green before the fix. It shows that keys reach
//!   the TIP and its edit sessions run, and that the red results of the other tests come from the TIP.
//! - Every failure message carries the step log: each call's HRESULT and eaten flag, the store text and selection,
//!   the composition events, lock requests, and the edit notifications TSF sent.
#![cfg(windows)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use rpy_acceptance::bin_path;
use rpy_tip::{CLSID_TEXT_SERVICE, GUID_PRESERVED_KEY_SCRIPT};
use windows::Win32::Foundation::{
    E_FAIL, E_INVALIDARG, E_NOTIMPL, E_UNEXPECTED, HMODULE, HWND, LPARAM, POINT, RECT, RPC_E_WRONG_THREAD, S_OK, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoUninitialize,
    FORMATETC, IClassFactory, IDataObject,
};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_UNKNOWN};
use windows::Win32::UI::TextServices::{
    CLSID_TF_ThreadMgr, GUID_PROP_INPUTSCOPE, IEnumTfDocumentMgrs, IEnumTfFunctionProviders, IS_DEFAULT, IS_PASSWORD,
    ITextStoreACP, ITextStoreACP_Impl, ITextStoreACPSink, ITfClientId, ITfCompartmentMgr, ITfCompositionView,
    ITfContext, ITfContextOwnerCompositionSink, ITfContextOwnerCompositionSink_Impl, ITfContextView, ITfDocumentMgr,
    ITfEditRecord, ITfEditSession, ITfEditSession_Impl, ITfFunctionProvider, ITfInputScope, ITfInputScope_Impl,
    ITfKeyEventSink, ITfKeystrokeMgr, ITfKeystrokeMgr_Impl, ITfRange, ITfSource, ITfSource_Impl, ITfTextEditSink,
    ITfTextEditSink_Impl, ITfTextInputProcessorEx, ITfTextLayoutSink, ITfTextLayoutSink_Impl, ITfThreadMgr,
    ITfThreadMgr_Impl, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl, ITfThreadMgrEx, ITfThreadMgrEx_Impl,
    InputScope, TEXT_STORE_LOCK_FLAGS, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_ES_READ, TF_ES_SYNC, TF_POPF_ALL,
    TF_PRESERVEDKEY, TF_TMAE_NOACTIVATETIP, TF_TMAE_SECUREMODE, TS_AE_END, TS_ATTRVAL, TS_DEFAULT_SELECTION,
    TS_E_INVALIDPOS, TS_E_NOLOCK, TS_E_SYNCHRONOUS, TS_IAS_QUERYONLY, TS_LC_CHANGE, TS_LF_READ, TS_LF_READWRITE,
    TS_LF_SYNC, TS_RT_PLAIN, TS_RUNINFO, TS_S_ASYNC, TS_SELECTION_ACP, TS_SELECTIONSTYLE, TS_SS_NOHIDDENTEXT,
    TS_STATUS, TS_TEXTCHANGE, TfLayoutCode,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumThreadWindows, GetClassNameW, GetWindowRect, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW,
    TranslateMessage,
};
use windows::core::{BOOL, BSTR, GUID, HRESULT, HSTRING, IUnknown, Interface, PCSTR, PCWSTR, PWSTR, Ref, implement};

/// The candidate window's class (`window.rs`; as in `tip_unload.rs`).
const WINDOW_CLASS: &str = "RustPinyin.CandidateWindow";

/// Virtual keys and their US-layout scan codes. Letters map to `Key::Letter` from the virtual key alone (C-59).
const VK_N: u16 = 0x4E;
const VK_I: u16 = 0x49;
const VK_H: u16 = 0x48;
const VK_SPACE: u16 = 0x20;
const VK_F: u16 = 0x46;

fn scan_of(vk: u16) -> u32 {
    match vk {
        0x41 => 0x1E, // A
        0x46 => 0x21, // F
        0x48 => 0x23, // H
        0x49 => 0x17, // I
        0x4E => 0x31, // N
        0x5A => 0x2C, // Z
        0x45 => 0x12, // E
        0x55 => 0x16, // U
        0x58 => 0x2D, // X
        0x20 => 0x39, // Space
        _ => 0,
    }
}

fn key_name(vk: u16) -> String {
    match vk {
        0x20 => "Space".to_string(),
        0x41..=0x5A => format!("'{}'", char::from(vk as u8).to_ascii_lowercase()),
        _ => format!("vk {vk:#04x}"),
    }
}

fn vk_of(c: char) -> u16 {
    match c {
        'a'..='z' => c.to_ascii_uppercase() as u16,
        ' ' => VK_SPACE,
        _ => panic!("harness: no virtual key for {c:?}"),
    }
}

fn hr_text(hr: HRESULT) -> String {
    format!("{:#010x}", hr.0 as u32)
}

// ----------------------------------------------------------------------------- serialisation and STA threads

/// The tests share one loaded DLL copy and count windows of one class; one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `body` on a new STA thread with COM initialised, and re-raises its panic in the test thread.
fn on_sta(body: impl FnOnce() + Send + 'static) {
    let _serial = serial();
    let worker = std::thread::Builder::new()
        .name("tsf-sta".to_string())
        .spawn(move || {
            // SAFETY: plain COM initialisation of a new thread; undone below.
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            assert!(
                hr.is_ok(),
                "INCONCLUSIVE (harness, not a product result): CoInitializeEx(STA) failed with {}",
                hr_text(hr)
            );
            struct Uninit;
            impl Drop for Uninit {
                fn drop(&mut self) {
                    // SAFETY: balances the successful CoInitializeEx above, on the same thread.
                    unsafe { CoUninitialize() };
                }
            }
            let _uninit = Uninit;
            body();
        })
        .unwrap_or_else(|e| panic!("INCONCLUSIVE (harness, not a product result): spawn the STA thread: {e}"));
    if let Err(payload) = worker.join() {
        std::panic::resume_unwind(payload);
    }
}

// ----------------------------------------------------------------------------- the isolated DLL copy

/// The DLL copy this process uses, loaded once and never freed (freeing it under live windows or COM objects would
/// leave unmapped code reachable; see `tip_unload.rs`).
struct IsolatedTip {
    root: PathBuf,
    dll: PathBuf,
    get_class_object: usize,
    data_note: String,
}

static ISOLATED: OnceLock<Result<IsolatedTip, String>> = OnceLock::new();
/// Revision 5 (C-66): two more isolated copies, each with its own `data\` folder (one DLL copy per data set).
static ISOLATED_TRADITIONAL: OnceLock<Result<IsolatedTip, String>> = OnceLock::new();
static ISOLATED_WRONG_IDS: OnceLock<Result<IsolatedTip, String>> = OnceLock::new();

/// The system data written into an isolated copy's `data\` folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DataSet {
    /// Simplified source text, `s2t.rpyconv` (id `s2t`) and `t2s.rpyconv` (id `t2s`): the C-58..C-62 tests.
    Synthetic,
    /// Revision 5, C-66: Traditional source text (as the shipped lexicon) with both converters and their ids.
    Traditional,
    /// Revision 5, C-66: `s2t.rpyconv` carries id `t2s` and `t2s.rpyconv` carries id `s2t` (E-04 for each).
    WrongIds,
}

/// The synthetic system data written into the isolated `data\` folder (re-baseline 2026-12-28). The real lexicon
/// stores Traditional text, so its Simplified and Traditional output look alike; this one has Simplified source text
/// and a converter that maps it, so the C-60 script check is real and deterministic.
const SYNTH_LEXICON: &[(&str, &str, u32)] = &[
    ("发展", "fa zhan", 1000),
    ("你", "ni", 1000),
    ("你好", "ni hao", 1000),
    ("好", "hao", 800),
];
const SYNTH_PHRASES: &[(&str, &str)] = &[("发展", "發展")];
const SYNTH_CHARS: &[(char, char)] = &[('发', '發')];

/// Revision 5 (C-66): the `t2s` tables written beside the synthetic `s2t` ones.
const SYNTH_T2S_PHRASES: &[(&str, &str)] = &[("發展", "发展")];
const SYNTH_T2S_CHARS: &[(char, char)] = &[('發', '发'), ('學', '学'), ('習', '习')];
/// Revision 5 (C-66): the Traditional-source lexicon (the shipped lexicon holds Traditional text, A.1).
const TRAD_LEXICON: &[(&str, &str, u32)] = &[
    ("發展", "fa zhan", 1000),
    ("學習", "xue xi", 1000),
    ("你", "ni", 1000),
    ("你好", "ni hao", 1000),
    ("好", "hao", 800),
];
/// Revision 5 (C-66): one Simplified-source and one Traditional-source word for the wrong-id data set.
const WRONG_IDS_LEXICON: &[(&str, &str, u32)] = &[
    ("发展", "fa zhan", 1000),
    ("學習", "xue xi", 1000),
    ("你", "ni", 1000),
    ("你好", "ni hao", 1000),
];

fn write_converter(
    data: &std::path::Path,
    file: &str,
    id: &str,
    phrases: &[(&str, &str)],
    chars: &[(char, char)],
) -> Result<(), String> {
    use rpy_dict::{DataKind, LexiconMeta, compile_converter};
    let phrases: Vec<(String, Vec<String>)> = phrases
        .iter()
        .map(|(k, v)| (k.to_string(), vec![v.to_string()]))
        .collect();
    let chars: Vec<(char, Vec<char>)> = chars.iter().map(|(k, v)| (*k, vec![*v])).collect();
    let conv = compile_converter(
        &LexiconMeta {
            kind: DataKind::Converter,
            id: id.into(),
            license: "test".into(),
            source: "tests/acceptance/tests/tip_tsf_host.rs".into(),
        },
        &phrases,
        &chars,
    )
    .map_err(|e| format!("compile_converter({file}): {e:?}"))?;
    std::fs::write(data.join(file), conv).map_err(|e| format!("write {file}: {e}"))
}

fn write_lexicon(data: &std::path::Path, rows: &[(&str, &str, u32)]) -> Result<usize, String> {
    use rpy_dict::{DataKind, LexiconMeta, compile_lexicon};
    let entries: Vec<rpy_engine::LexEntry> = rows
        .iter()
        .map(|(t, p, w)| rpy_engine::LexEntry::parse(t, p, *w).map_err(|e| format!("LexEntry::parse({t}): {e:?}")))
        .collect::<Result<_, _>>()?;
    let lex = compile_lexicon(
        &LexiconMeta {
            kind: DataKind::SystemLexicon,
            id: "tip-tsf-host".into(),
            license: "test".into(),
            source: "tests/acceptance/tests/tip_tsf_host.rs".into(),
        },
        &entries,
    )
    .map_err(|e| format!("compile_lexicon: {e:?}"))?;
    std::fs::write(data.join("system.rpylex"), lex).map_err(|e| format!("write system.rpylex: {e}"))?;
    Ok(entries.len())
}

/// Writes the data of `set` (revision 5). `Synthetic` is the data the C-58..C-62 tests were written against, plus
/// a `t2s.rpyconv`, with the converter ids C-66 requires.
fn write_data(set: DataSet, data: &std::path::Path) -> Result<String, String> {
    match set {
        DataSet::Synthetic => {
            let note = write_synthetic_data(data)?;
            write_converter(data, "t2s.rpyconv", "t2s", SYNTH_T2S_PHRASES, SYNTH_T2S_CHARS)?;
            Ok(format!(
                "{note}, t2s.rpyconv ({SYNTH_T2S_PHRASES:?}, {SYNTH_T2S_CHARS:?})"
            ))
        }
        DataSet::Traditional => {
            let n = write_lexicon(data, TRAD_LEXICON)?;
            write_converter(data, "s2t.rpyconv", "s2t", SYNTH_PHRASES, SYNTH_CHARS)?;
            write_converter(data, "t2s.rpyconv", "t2s", SYNTH_T2S_PHRASES, SYNTH_T2S_CHARS)?;
            Ok(format!(
                "Traditional system.rpylex ({n} entries), s2t.rpyconv (id s2t), t2s.rpyconv (id t2s)"
            ))
        }
        DataSet::WrongIds => {
            let n = write_lexicon(data, WRONG_IDS_LEXICON)?;
            write_converter(data, "s2t.rpyconv", "t2s", SYNTH_PHRASES, SYNTH_CHARS)?;
            write_converter(data, "t2s.rpyconv", "s2t", SYNTH_T2S_PHRASES, SYNTH_T2S_CHARS)?;
            Ok(format!(
                "system.rpylex ({n} entries, 发展 and 學習), s2t.rpyconv with id t2s, t2s.rpyconv with id s2t"
            ))
        }
    }
}

fn write_synthetic_data(data: &std::path::Path) -> Result<String, String> {
    use rpy_dict::{DataKind, LexiconMeta, compile_converter, compile_lexicon};
    let entries: Vec<rpy_engine::LexEntry> = SYNTH_LEXICON
        .iter()
        .map(|(t, p, w)| rpy_engine::LexEntry::parse(t, p, *w).map_err(|e| format!("LexEntry::parse({t}): {e:?}")))
        .collect::<Result<_, _>>()?;
    let lex = compile_lexicon(
        &LexiconMeta {
            kind: DataKind::SystemLexicon,
            id: "tip-tsf-host".into(),
            license: "test".into(),
            source: "tests/acceptance/tests/tip_tsf_host.rs".into(),
        },
        &entries,
    )
    .map_err(|e| format!("compile_lexicon: {e:?}"))?;
    let phrases: Vec<(String, Vec<String>)> = SYNTH_PHRASES
        .iter()
        .map(|(k, v)| (k.to_string(), vec![v.to_string()]))
        .collect();
    let chars: Vec<(char, Vec<char>)> = SYNTH_CHARS.iter().map(|(k, v)| (*k, vec![*v])).collect();
    let conv = compile_converter(
        &LexiconMeta {
            kind: DataKind::Converter,
            // Revision 5 (C-66): the TIP rejects a converter whose id is not "s2t" (E-04).
            id: "s2t".into(),
            license: "test".into(),
            source: "tests/acceptance/tests/tip_tsf_host.rs".into(),
        },
        &phrases,
        &chars,
    )
    .map_err(|e| format!("compile_converter: {e:?}"))?;
    for (name, bytes) in [("system.rpylex", &lex), ("s2t.rpyconv", &conv)] {
        std::fs::write(data.join(name), bytes).map_err(|e| format!("write {name}: {e}"))?;
    }
    Ok(format!(
        "synthetic system.rpylex ({} entries, Simplified text) and s2t.rpyconv ({:?}, {:?})",
        entries.len(),
        SYNTH_PHRASES,
        SYNTH_CHARS
    ))
}

fn isolate(set: DataSet) -> Result<IsolatedTip, String> {
    let src = bin_path("rpy_tip.dll");
    let root = tempfile::Builder::new()
        .prefix("rpy-tsf-host-")
        .tempdir()
        .map_err(|e| format!("create a temp folder: {e}"))?
        .keep();
    let bin = root.join("bin").join(env!("CARGO_PKG_VERSION"));
    let data = root.join("data");
    std::fs::create_dir_all(&bin).map_err(|e| format!("create {}: {e}", bin.display()))?;
    std::fs::create_dir_all(&data).map_err(|e| format!("create {}: {e}", data.display()))?;
    let dll = bin.join("rpy_tip.dll");
    std::fs::copy(&src, &dll).map_err(|e| format!("copy {} to {}: {e}", src.display(), dll.display()))?;
    let data_note = write_data(set, &data)?;
    // No broker beside the DLL, in either layout `broker_exe_for` looks at.
    for p in [root.join("rpy-broker.exe"), bin.join("rpy-broker.exe")] {
        if p.exists() {
            return Err(format!(
                "{} exists; the isolated folder must hold no broker",
                p.display()
            ));
        }
    }
    // SAFETY: loads the copied DLL by its full path; it is never freed.
    let h = unsafe { LoadLibraryW(&HSTRING::from(dll.as_os_str())) }
        .map_err(|e| format!("LoadLibraryW({}): {e}", dll.display()))?;
    let loaded = module_file(h);
    if !loaded.eq_ignore_ascii_case(&dll.to_string_lossy()) {
        return Err(format!(
            "the loader mapped {loaded}, not the isolated copy {}",
            dll.display()
        ));
    }
    let name = std::ffi::CString::new("DllGetClassObject").unwrap();
    // SAFETY: `h` is the module loaded above; the name is NUL-terminated.
    let proc = unsafe { GetProcAddress(h, PCSTR(name.as_ptr() as *const u8)) }
        .ok_or_else(|| format!("A.6: {} exports DllGetClassObject", dll.display()))?;
    Ok(IsolatedTip {
        root,
        dll,
        get_class_object: proc as usize,
        data_note,
    })
}

fn module_file(h: HMODULE) -> String {
    let mut buf = vec![0u16; 1024];
    // SAFETY: the buffer is valid for its length.
    let n = unsafe { GetModuleFileNameW(Some(h), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

fn isolated(set: DataSet) -> Result<&'static IsolatedTip, String> {
    let cell = match set {
        DataSet::Synthetic => &ISOLATED,
        DataSet::Traditional => &ISOLATED_TRADITIONAL,
        DataSet::WrongIds => &ISOLATED_WRONG_IDS,
    };
    cell.get_or_init(|| isolate(set)).as_ref().map_err(Clone::clone)
}

/// A new text service from the isolated DLL: `DllGetClassObject(CLSID_TEXT_SERVICE, IID_IClassFactory)`, then
/// `CreateInstance(ITfTextInputProcessorEx)` (C-55).
fn new_text_service(tip: &IsolatedTip) -> Result<ITfTextInputProcessorEx, String> {
    type GetClassObject = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
    // SAFETY: the address is the DllGetClassObject export of the loaded DLL, which is never freed.
    let f: GetClassObject = unsafe { std::mem::transmute::<usize, GetClassObject>(tip.get_class_object) };
    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: valid GUID pointers and out pointer for the call.
    let hr = unsafe { f(&CLSID_TEXT_SERVICE, &IClassFactory::IID, &mut out) };
    if hr.is_err() || out.is_null() {
        return Err(format!(
            "DllGetClassObject(CLSID_TEXT_SERVICE) returned {}",
            hr_text(hr)
        ));
    }
    // SAFETY: `out` is an owned IClassFactory reference returned by the export.
    let factory = unsafe { IClassFactory::from_raw(out) };
    // SAFETY: creates the text service; no aggregation.
    unsafe { factory.CreateInstance::<_, ITfTextInputProcessorEx>(None) }
        .map_err(|e| format!("IClassFactory::CreateInstance(ITfTextInputProcessorEx): {e}"))
}

// ----------------------------------------------------------------------------- the text store (the "application")

#[derive(Default)]
struct StoreState {
    text: Vec<u16>,
    sel: (i32, i32),
    sink: Option<ITextStoreACPSink>,
    /// The lock currently granted (TS_LF_READ or TS_LF_READWRITE), 0 when none.
    lock: u32,
    queued: Option<u32>,
    /// The InputScope values reported through GUID_PROP_INPUTSCOPE.
    scope: Vec<i32>,
    /// While set, every synchronous read-only lock request is refused (E-26 for the TIP's scope read).
    refuse_sync_reads: bool,
    refused: u32,
    pending_attrs: Vec<GUID>,
    scope_queries: u32,
    starts: u32,
    updates: u32,
    ends: u32,
    active: i32,
    /// Added to every rectangle `GetTextExt` reports (fix 0007: the application scrolled or moved its text).
    ext_shift: (i32, i32),
    log: Vec<String>,
}

impl StoreState {
    fn note(&mut self, line: String) {
        if self.log.len() < 2000 {
            self.log.push(line);
        }
    }

    fn text_string(&self) -> String {
        String::from_utf16_lossy(&self.text)
    }

    fn len(&self) -> i32 {
        self.text.len() as i32
    }

    fn can_read(&self) -> bool {
        self.lock & TS_LF_READ.0 == TS_LF_READ.0
    }

    fn can_write(&self) -> bool {
        self.lock & TS_LF_READWRITE.0 == TS_LF_READWRITE.0
    }
}

fn lock_name(flags: u32) -> String {
    let rw = if flags & TS_LF_READWRITE.0 == TS_LF_READWRITE.0 {
        "readwrite"
    } else if flags & TS_LF_READ.0 != 0 {
        "read"
    } else {
        "none"
    };
    let sync = if flags & TS_LF_SYNC != 0 { "sync" } else { "async" };
    format!("{rw}/{sync}")
}

#[implement(ITextStoreACP, ITfContextOwnerCompositionSink)]
struct Store {
    owner: u32,
    st: Rc<RefCell<StoreState>>,
}

// SAFETY: `Store` and `Watch` are created on the test's STA thread and TSF calls them there. Every method that
// touches the `Rc` state first checks the calling thread (`owner`) and returns RPC_E_WRONG_THREAD on any other, so the
// `Rc` is never used off its thread. This is the product's `apartment_bound!` pattern (SEC-13).
unsafe impl Send for Store {}
// SAFETY: as above.
unsafe impl Sync for Store {}
// SAFETY: as above.
unsafe impl Send for Watch {}
// SAFETY: as above.
unsafe impl Sync for Watch {}

fn on_owner_thread(owner: u32) -> bool {
    // SAFETY: a plain query.
    unsafe { GetCurrentThreadId() == owner }
}

#[implement(ITfInputScope)]
struct Scope {
    values: Vec<i32>,
}

impl ITfInputScope_Impl for Scope_Impl {
    fn GetInputScopes(&self, pprginputscopes: *mut *mut InputScope, pccount: *mut u32) -> windows::core::Result<()> {
        if pprginputscopes.is_null() || pccount.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let n = self.values.len();
        // SAFETY: the caller frees the array with CoTaskMemFree, as ITfInputScope requires.
        let p = unsafe { CoTaskMemAlloc(n.max(1) * std::mem::size_of::<InputScope>()) } as *mut InputScope;
        if p.is_null() {
            return Err(E_FAIL.into());
        }
        for (i, v) in self.values.iter().enumerate() {
            // SAFETY: `p` holds `n` entries.
            unsafe { p.add(i).write(InputScope(*v)) };
        }
        // SAFETY: both out pointers were checked above.
        unsafe {
            *pprginputscopes = p;
            *pccount = n as u32;
        }
        Ok(())
    }

    fn GetPhrase(&self, _pp: *mut *mut BSTR, _pc: *mut u32) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetRegularExpression(&self) -> windows::core::Result<BSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetSRGS(&self) -> windows::core::Result<BSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetXML(&self) -> windows::core::Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
}

fn scope_variant(values: &[i32]) -> VARIANT {
    if values.is_empty() {
        return VARIANT::default();
    }
    let unk: IUnknown = Scope {
        values: values.to_vec(),
    }
    .into();
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_UNKNOWN,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    punkVal: std::mem::ManuallyDrop::new(Some(unk)),
                },
            }),
        },
    }
}

impl Store_Impl {
    fn state(&self) -> windows::core::Result<std::cell::RefMut<'_, StoreState>> {
        if !on_owner_thread(self.owner) {
            return Err(RPC_E_WRONG_THREAD.into());
        }
        self.st.try_borrow_mut().map_err(|_| E_UNEXPECTED.into())
    }

    fn grant(&self, flags: u32) -> HRESULT {
        let sink = match self.state() {
            Ok(mut s) => {
                s.lock = flags;
                s.sink.clone()
            }
            Err(e) => return e.code(),
        };
        let hr = match sink {
            // SAFETY: TSF's sink, advised through AdviseSink; the store is not borrowed during the call.
            Some(k) => unsafe { k.OnLockGranted(TEXT_STORE_LOCK_FLAGS(flags)) }.map_or_else(|e| e.code(), |()| S_OK),
            None => E_UNEXPECTED,
        };
        if let Ok(mut s) = self.state() {
            s.lock = 0;
        }
        hr
    }
}

impl ITextStoreACP_Impl for Store_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Ref<IUnknown>, _dwmask: u32) -> windows::core::Result<()> {
        // SAFETY: TSF passes a valid IID pointer.
        if unsafe { riid.as_ref() } != Some(&ITextStoreACPSink::IID) {
            return Err(E_INVALIDARG.into());
        }
        let sink: ITextStoreACPSink = punk.ok()?.cast()?;
        let mut s = self.state()?;
        s.sink = Some(sink);
        s.note("store: TSF advised ITextStoreACPSink".to_string());
        Ok(())
    }

    fn UnadviseSink(&self, _punk: Ref<IUnknown>) -> windows::core::Result<()> {
        let mut s = self.state()?;
        s.sink = None;
        Ok(())
    }

    fn RequestLock(&self, dwlockflags: u32) -> windows::core::Result<HRESULT> {
        let rw = dwlockflags & TS_LF_READWRITE.0;
        let sync = dwlockflags & TS_LF_SYNC != 0;
        {
            let mut s = self.state()?;
            if s.refuse_sync_reads && sync && rw == TS_LF_READ.0 {
                s.refused += 1;
                s.note(format!(
                    "lock {}: REFUSED by the store (TS_E_SYNCHRONOUS)",
                    lock_name(dwlockflags)
                ));
                return Ok(TS_E_SYNCHRONOUS);
            }
            if s.lock != 0 {
                if sync {
                    s.note(format!(
                        "lock {}: refused, store already locked",
                        lock_name(dwlockflags)
                    ));
                    return Ok(TS_E_SYNCHRONOUS);
                }
                s.queued = Some(s.queued.unwrap_or(0) | rw);
                s.note(format!("lock {}: queued (store locked)", lock_name(dwlockflags)));
                return Ok(TS_S_ASYNC);
            }
        }
        let hr = self.grant(rw);
        if let Ok(mut s) = self.state() {
            s.note(format!(
                "lock {}: granted, OnLockGranted -> {}",
                lock_name(dwlockflags),
                hr_text(hr)
            ));
        }
        loop {
            let next = match self.state() {
                Ok(mut s) => s.queued.take(),
                Err(_) => None,
            };
            let Some(q) = next else {
                break;
            };
            let qhr = self.grant(q);
            if let Ok(mut s) = self.state() {
                s.note(format!(
                    "lock {} (queued): granted, OnLockGranted -> {}",
                    lock_name(q),
                    hr_text(qhr)
                ));
            }
        }
        Ok(hr)
    }

    fn GetStatus(&self) -> windows::core::Result<TS_STATUS> {
        Ok(TS_STATUS {
            dwDynamicFlags: 0,
            dwStaticFlags: TS_SS_NOHIDDENTEXT,
        })
    }

    fn QueryInsert(
        &self,
        acpteststart: i32,
        acptestend: i32,
        _cch: u32,
        pacpresultstart: *mut i32,
        pacpresultend: *mut i32,
    ) -> windows::core::Result<()> {
        let s = self.state()?;
        if acpteststart < 0 || acpteststart > acptestend || acptestend > s.len() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: TSF passes valid out pointers (checked for null).
        unsafe {
            if !pacpresultstart.is_null() {
                *pacpresultstart = acpteststart;
            }
            if !pacpresultend.is_null() {
                *pacpresultend = acptestend;
            }
        }
        Ok(())
    }

    fn GetSelection(
        &self,
        ulindex: u32,
        ulcount: u32,
        pselection: *mut TS_SELECTION_ACP,
        pcfetched: *mut u32,
    ) -> windows::core::Result<()> {
        let s = self.state()?;
        if !s.can_read() {
            return Err(TS_E_NOLOCK.into());
        }
        if ulindex != 0 && ulindex != TS_DEFAULT_SELECTION {
            return Err(E_INVALIDARG.into());
        }
        let mut fetched = 0u32;
        if ulcount > 0 && !pselection.is_null() {
            // SAFETY: the caller's buffer holds at least `ulcount` (>= 1) entries.
            unsafe {
                pselection.write(TS_SELECTION_ACP {
                    acpStart: s.sel.0,
                    acpEnd: s.sel.1,
                    style: TS_SELECTIONSTYLE {
                        ase: TS_AE_END,
                        fInterimChar: BOOL(0),
                    },
                })
            };
            fetched = 1;
        }
        if !pcfetched.is_null() {
            // SAFETY: checked for null.
            unsafe { *pcfetched = fetched };
        }
        Ok(())
    }

    fn SetSelection(&self, ulcount: u32, pselection: *const TS_SELECTION_ACP) -> windows::core::Result<()> {
        let mut s = self.state()?;
        if !s.can_write() {
            return Err(TS_E_NOLOCK.into());
        }
        if ulcount == 0 || pselection.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: at least one entry, checked above.
        let sel = unsafe { *pselection };
        if sel.acpStart < 0 || sel.acpStart > sel.acpEnd || sel.acpEnd > s.len() {
            return Err(TS_E_INVALIDPOS.into());
        }
        s.sel = (sel.acpStart, sel.acpEnd);
        Ok(())
    }

    fn GetText(
        &self,
        acpstart: i32,
        acpend: i32,
        pchplain: PWSTR,
        cchplainreq: u32,
        pcchplainret: *mut u32,
        prgruninfo: *mut TS_RUNINFO,
        cruninforeq: u32,
        pcruninforet: *mut u32,
        pacpnext: *mut i32,
    ) -> windows::core::Result<()> {
        let s = self.state()?;
        if !s.can_read() {
            return Err(TS_E_NOLOCK.into());
        }
        let len = s.len();
        let end = if acpend < 0 { len } else { acpend.min(len) };
        if acpstart < 0 || acpstart > end {
            return Err(TS_E_INVALIDPOS.into());
        }
        let avail = (end - acpstart) as u32;
        let n = if pchplain.is_null() { 0 } else { avail.min(cchplainreq) };
        // SAFETY: the caller's buffers hold `cchplainreq` chars and `cruninforeq` runs; out pointers are checked.
        unsafe {
            for i in 0..n {
                *pchplain.0.add(i as usize) = s.text[(acpstart as u32 + i) as usize];
            }
            if !pcchplainret.is_null() {
                *pcchplainret = n;
            }
            let runs = if cruninforeq > 0 && !prgruninfo.is_null() && n > 0 {
                *prgruninfo = TS_RUNINFO {
                    uCount: n,
                    r#type: TS_RT_PLAIN,
                };
                1
            } else {
                0
            };
            if !pcruninforet.is_null() {
                *pcruninforet = runs;
            }
            if !pacpnext.is_null() {
                *pacpnext = acpstart + n as i32;
            }
        }
        Ok(())
    }

    fn SetText(
        &self,
        _dwflags: u32,
        acpstart: i32,
        acpend: i32,
        pchtext: &PCWSTR,
        cch: u32,
    ) -> windows::core::Result<TS_TEXTCHANGE> {
        let mut s = self.state()?;
        if !s.can_write() {
            return Err(TS_E_NOLOCK.into());
        }
        let len = s.len();
        let end = if acpend < 0 { len } else { acpend };
        if acpstart < 0 || acpstart > end || end > len {
            return Err(TS_E_INVALIDPOS.into());
        }
        let new: Vec<u16> = if cch == 0 || pchtext.is_null() {
            Vec::new()
        } else {
            // SAFETY: TSF passes `cch` characters.
            unsafe { std::slice::from_raw_parts(pchtext.0, cch as usize) }.to_vec()
        };
        let new_end = acpstart + new.len() as i32;
        let shown = String::from_utf16_lossy(&new);
        s.text.splice(acpstart as usize..end as usize, new);
        s.sel = (new_end, new_end);
        let after = s.text_string();
        s.note(format!("SetText [{acpstart},{end}) <- {shown:?}; text now {after:?}"));
        Ok(TS_TEXTCHANGE {
            acpStart: acpstart,
            acpOldEnd: end,
            acpNewEnd: new_end,
        })
    }

    fn GetFormattedText(&self, _a: i32, _b: i32) -> windows::core::Result<IDataObject> {
        Err(E_NOTIMPL.into())
    }

    fn GetEmbedded(&self, _p: i32, _g: *const GUID, _r: *const GUID) -> windows::core::Result<IUnknown> {
        Err(E_NOTIMPL.into())
    }

    fn QueryInsertEmbedded(&self, _g: *const GUID, _f: *const FORMATETC) -> windows::core::Result<BOOL> {
        Ok(BOOL(0))
    }

    fn InsertEmbedded(&self, _f: u32, _a: i32, _b: i32, _d: Ref<IDataObject>) -> windows::core::Result<TS_TEXTCHANGE> {
        Err(E_NOTIMPL.into())
    }

    fn InsertTextAtSelection(
        &self,
        dwflags: u32,
        pchtext: &PCWSTR,
        cch: u32,
        pacpstart: *mut i32,
        pacpend: *mut i32,
        pchange: *mut TS_TEXTCHANGE,
    ) -> windows::core::Result<()> {
        let mut s = self.state()?;
        let (a, b) = s.sel;
        if dwflags & TS_IAS_QUERYONLY != 0 {
            // SAFETY: out pointers are checked for null.
            unsafe {
                if !pacpstart.is_null() {
                    *pacpstart = a;
                }
                if !pacpend.is_null() {
                    *pacpend = b;
                }
            }
            return Ok(());
        }
        if !s.can_write() {
            return Err(TS_E_NOLOCK.into());
        }
        let new: Vec<u16> = if cch == 0 || pchtext.is_null() {
            Vec::new()
        } else {
            // SAFETY: TSF passes `cch` characters.
            unsafe { std::slice::from_raw_parts(pchtext.0, cch as usize) }.to_vec()
        };
        let new_end = a + new.len() as i32;
        let shown = String::from_utf16_lossy(&new);
        s.text.splice(a as usize..b as usize, new);
        s.sel = (new_end, new_end);
        let after = s.text_string();
        s.note(format!(
            "InsertTextAtSelection [{a},{b}) <- {shown:?}; text now {after:?}"
        ));
        // SAFETY: out pointers are checked for null.
        unsafe {
            if !pacpstart.is_null() {
                *pacpstart = a;
            }
            if !pacpend.is_null() {
                *pacpend = new_end;
            }
            if !pchange.is_null() {
                *pchange = TS_TEXTCHANGE {
                    acpStart: a,
                    acpOldEnd: b,
                    acpNewEnd: new_end,
                };
            }
        }
        Ok(())
    }

    fn InsertEmbeddedAtSelection(
        &self,
        _f: u32,
        _d: Ref<IDataObject>,
        _a: *mut i32,
        _b: *mut i32,
        _c: *mut TS_TEXTCHANGE,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn RequestSupportedAttrs(
        &self,
        _dwflags: u32,
        cfilterattrs: u32,
        pafilterattrs: *const GUID,
    ) -> windows::core::Result<()> {
        self.request_attrs("RequestSupportedAttrs", cfilterattrs, pafilterattrs)
    }

    fn RequestAttrsAtPosition(
        &self,
        _acppos: i32,
        cfilterattrs: u32,
        pafilterattrs: *const GUID,
        _dwflags: u32,
    ) -> windows::core::Result<()> {
        self.request_attrs("RequestAttrsAtPosition", cfilterattrs, pafilterattrs)
    }

    fn RequestAttrsTransitioningAtPosition(
        &self,
        _acppos: i32,
        _c: u32,
        _p: *const GUID,
        _f: u32,
    ) -> windows::core::Result<()> {
        self.state()?.pending_attrs.clear();
        Ok(())
    }

    fn FindNextAttrTransition(
        &self,
        _acpstart: i32,
        acphalt: i32,
        _c: u32,
        _p: *const GUID,
        _f: u32,
        pacpnext: *mut i32,
        pffound: *mut BOOL,
        plfoundoffset: *mut i32,
    ) -> windows::core::Result<()> {
        // SAFETY: out pointers are checked for null.
        unsafe {
            if !pacpnext.is_null() {
                *pacpnext = acphalt;
            }
            if !pffound.is_null() {
                *pffound = BOOL(0);
            }
            if !plfoundoffset.is_null() {
                *plfoundoffset = 0;
            }
        }
        Ok(())
    }

    fn RetrieveRequestedAttrs(
        &self,
        ulcount: u32,
        paattrvals: *mut TS_ATTRVAL,
        pcfetched: *mut u32,
    ) -> windows::core::Result<()> {
        let (pending, scope) = {
            let mut s = self.state()?;
            (std::mem::take(&mut s.pending_attrs), s.scope.clone())
        };
        let mut n = 0u32;
        if !paattrvals.is_null() {
            for id in pending.into_iter().take(ulcount as usize) {
                let value = if id == GUID_PROP_INPUTSCOPE {
                    scope_variant(&scope)
                } else {
                    VARIANT::default()
                };
                // SAFETY: the caller's buffer holds `ulcount` entries; `write` does not drop the old contents.
                unsafe {
                    paattrvals.add(n as usize).write(TS_ATTRVAL {
                        idAttr: id,
                        dwOverlapId: 0,
                        varValue: value,
                    })
                };
                n += 1;
            }
        }
        if !pcfetched.is_null() {
            // SAFETY: checked for null.
            unsafe { *pcfetched = n };
        }
        if let Ok(mut s) = self.state() {
            s.note(format!("RetrieveRequestedAttrs: {n} value(s), input scope {scope:?}"));
        }
        Ok(())
    }

    fn GetEndACP(&self) -> windows::core::Result<i32> {
        let s = self.state()?;
        if !s.can_read() {
            return Err(TS_E_NOLOCK.into());
        }
        Ok(s.len())
    }

    fn GetActiveView(&self) -> windows::core::Result<u32> {
        Ok(1)
    }

    fn GetACPFromPoint(&self, _v: u32, _p: *const POINT, _f: u32) -> windows::core::Result<i32> {
        Err(E_NOTIMPL.into())
    }

    fn GetTextExt(
        &self,
        _vcview: u32,
        acpstart: i32,
        _acpend: i32,
        prc: *mut RECT,
        pfclipped: *mut BOOL,
    ) -> windows::core::Result<()> {
        let (dx, dy) = self.state()?.ext_shift;
        // SAFETY: out pointers are checked for null.
        unsafe {
            if !prc.is_null() {
                *prc = RECT {
                    left: 200 + 10 * acpstart + dx,
                    top: 200 + dy,
                    right: 210 + 10 * acpstart + dx,
                    bottom: 220 + dy,
                };
            }
            if !pfclipped.is_null() {
                *pfclipped = BOOL(0);
            }
        }
        Ok(())
    }

    fn GetScreenExt(&self, _vcview: u32) -> windows::core::Result<RECT> {
        Ok(RECT {
            left: 100,
            top: 100,
            right: 900,
            bottom: 700,
        })
    }

    fn GetWnd(&self, _vcview: u32) -> windows::core::Result<HWND> {
        Ok(HWND::default())
    }
}

impl Store_Impl {
    fn request_attrs(&self, what: &str, count: u32, attrs: *const GUID) -> windows::core::Result<()> {
        let mut s = self.state()?;
        s.pending_attrs.clear();
        if !attrs.is_null() {
            // SAFETY: TSF passes `count` GUIDs.
            let list = unsafe { std::slice::from_raw_parts(attrs, count as usize) };
            if list.contains(&GUID_PROP_INPUTSCOPE) {
                s.pending_attrs.push(GUID_PROP_INPUTSCOPE);
                s.scope_queries += 1;
                s.note(format!(
                    "{what}: asks for GUID_PROP_INPUTSCOPE ({count} attribute(s) in the filter)"
                ));
            }
        }
        Ok(())
    }
}

impl ITfContextOwnerCompositionSink_Impl for Store_Impl {
    fn OnStartComposition(&self, _pcomposition: Ref<ITfCompositionView>) -> windows::core::Result<BOOL> {
        let mut s = self.state()?;
        s.starts += 1;
        s.active += 1;
        let n = s.starts;
        s.note(format!("composition START #{n} (accepted)"));
        Ok(BOOL(1))
    }

    fn OnUpdateComposition(
        &self,
        _pcomposition: Ref<ITfCompositionView>,
        _prangenew: Ref<ITfRange>,
    ) -> windows::core::Result<()> {
        let mut s = self.state()?;
        s.updates += 1;
        Ok(())
    }

    fn OnEndComposition(&self, _pcomposition: Ref<ITfCompositionView>) -> windows::core::Result<()> {
        let mut s = self.state()?;
        s.ends += 1;
        s.active -= 1;
        let n = s.ends;
        s.note(format!("composition END #{n}"));
        Ok(())
    }
}

// ----------------------------------------------------------------------------- the harness's own edit sink

#[derive(Default)]
struct WatchState {
    end_edits: u32,
    tip_writes: u32,
    log: Vec<String>,
}

#[implement(ITfTextEditSink)]
struct Watch {
    owner: u32,
    st: Rc<RefCell<WatchState>>,
    tip_tid: u32,
}

impl ITfTextEditSink_Impl for Watch_Impl {
    fn OnEndEdit(&self, pic: Ref<ITfContext>, _ec: u32, peditrecord: Ref<ITfEditRecord>) -> windows::core::Result<()> {
        if !on_owner_thread(self.owner) {
            return Err(RPC_E_WRONG_THREAD.into());
        }
        // SAFETY: plain queries on the context and edit record TSF passes in.
        let in_tip = pic
            .ok()
            .ok()
            .map(|c| unsafe { c.InWriteSession(self.tip_tid) }.map(|b| b.as_bool()));
        // SAFETY: as above.
        let sel = peditrecord
            .ok()
            .ok()
            .map(|r| unsafe { r.GetSelectionStatus() }.map(|b| b.as_bool()));
        if let Ok(mut s) = self.st.try_borrow_mut() {
            s.end_edits += 1;
            if matches!(in_tip, Some(Ok(true))) {
                s.tip_writes += 1;
            }
            let n = s.end_edits;
            s.log.push(format!(
                "OnEndEdit #{n}: InWriteSession(TIP tid) = {in_tip:?}, selection changed = {sel:?}"
            ));
        }
        Ok(())
    }
}

// ----------------------------------------------------------------------------- the proxy thread manager

/// What the TIP did through the proxy: its captured key sink, its preserved keys, and every proxied call.
#[derive(Default)]
struct ProxyState {
    sink: Option<(u32, ITfKeyEventSink)>,
    preserved: Vec<(GUID, u32, u32)>,
    log: Vec<String>,
}

/// The thread manager the TIP is activated with (fix note 0006 §6, amendment 2026-12-28). Real TSF refuses
/// `AdviseKeyEventSink` from a text service it did not activate itself (E_INVALIDARG in CI run 52272889263), so the
/// proxy keeps the key sink and the preserved keys for the harness, which calls the sink as TSF would. Every other
/// call goes to the real thread manager, so documents, contexts, edit sessions, OnEndEdit, focus and compositions
/// are real TSF. `ITfUIElementMgr` is not offered, so the TIP draws its own candidate window.
#[implement(ITfThreadMgrEx, ITfThreadMgr, ITfKeystrokeMgr, ITfSource)]
struct Proxy {
    owner: u32,
    real: ITfThreadMgr,
    st: Rc<RefCell<ProxyState>>,
}

// SAFETY: as for `Store`: created on the test's STA thread; every method checks the thread before touching the `Rc`
// state or the real thread manager.
unsafe impl Send for Proxy {}
// SAFETY: as above.
unsafe impl Sync for Proxy {}

impl Proxy_Impl {
    fn check(&self) -> windows::core::Result<()> {
        if on_owner_thread(self.owner) {
            Ok(())
        } else {
            Err(RPC_E_WRONG_THREAD.into())
        }
    }

    /// Runs one call after the thread check and logs its name and result.
    fn logged<T>(&self, what: &str, f: impl FnOnce() -> windows::core::Result<T>) -> windows::core::Result<T> {
        self.check()?;
        let r = f();
        if let Ok(mut s) = self.st.try_borrow_mut() {
            let res = match &r {
                Ok(_) => "S_OK".to_string(),
                Err(e) => hr_text(e.code()),
            };
            s.log.push(format!("TIP -> proxy {what}: {res}"));
        }
        r
    }

    fn real_ex(&self) -> windows::core::Result<ITfThreadMgrEx> {
        self.real.cast()
    }
}

impl ITfThreadMgr_Impl for Proxy_Impl {
    fn Activate(&self) -> windows::core::Result<u32> {
        // SAFETY: forwarded unchanged to the real thread manager on its thread (as for every method below).
        self.logged("Activate", || unsafe { self.real.Activate() })
    }
    fn Deactivate(&self) -> windows::core::Result<()> {
        self.logged("Deactivate", || unsafe { self.real.Deactivate() })
    }
    fn CreateDocumentMgr(&self) -> windows::core::Result<ITfDocumentMgr> {
        self.logged("CreateDocumentMgr", || unsafe { self.real.CreateDocumentMgr() })
    }
    fn EnumDocumentMgrs(&self) -> windows::core::Result<IEnumTfDocumentMgrs> {
        self.logged("EnumDocumentMgrs", || unsafe { self.real.EnumDocumentMgrs() })
    }
    fn GetFocus(&self) -> windows::core::Result<ITfDocumentMgr> {
        self.logged("GetFocus", || unsafe { self.real.GetFocus() })
    }
    fn SetFocus(&self, pdimfocus: Ref<ITfDocumentMgr>) -> windows::core::Result<()> {
        self.logged("SetFocus", || unsafe { self.real.SetFocus(pdimfocus.as_ref()) })
    }
    fn AssociateFocus(&self, hwnd: HWND, pdimnew: Ref<ITfDocumentMgr>) -> windows::core::Result<ITfDocumentMgr> {
        self.logged("AssociateFocus", || unsafe {
            self.real.AssociateFocus(hwnd, pdimnew.as_ref())
        })
    }
    fn IsThreadFocus(&self) -> windows::core::Result<BOOL> {
        self.logged("IsThreadFocus", || unsafe { self.real.IsThreadFocus() })
    }
    fn GetFunctionProvider(&self, clsid: *const GUID) -> windows::core::Result<ITfFunctionProvider> {
        self.logged("GetFunctionProvider", || unsafe {
            self.real.GetFunctionProvider(clsid)
        })
    }
    fn EnumFunctionProviders(&self) -> windows::core::Result<IEnumTfFunctionProviders> {
        self.logged("EnumFunctionProviders", || unsafe { self.real.EnumFunctionProviders() })
    }
    fn GetGlobalCompartment(&self) -> windows::core::Result<ITfCompartmentMgr> {
        self.logged("GetGlobalCompartment", || unsafe { self.real.GetGlobalCompartment() })
    }
}

impl ITfThreadMgrEx_Impl for Proxy_Impl {
    fn ActivateEx(&self, ptid: *mut u32, dwflags: u32) -> windows::core::Result<()> {
        self.logged("ActivateEx", || unsafe { self.real_ex()?.ActivateEx(ptid, dwflags) })
    }
    fn GetActiveFlags(&self) -> windows::core::Result<u32> {
        self.logged("GetActiveFlags", || unsafe { self.real_ex()?.GetActiveFlags() })
    }
}

impl ITfSource_Impl for Proxy_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Ref<IUnknown>) -> windows::core::Result<u32> {
        // SAFETY: TSF-style IID pointer from the TIP.
        let iid = unsafe { riid.as_ref() }.copied().unwrap_or_default();
        self.logged(&format!("ITfSource::AdviseSink({iid:?})"), || {
            let src: ITfSource = self.real.cast()?;
            let unk = punk.ok()?;
            // SAFETY: forwarded to the real thread manager's ITfSource.
            unsafe { src.AdviseSink(&iid, unk) }
        })
    }
    fn UnadviseSink(&self, dwcookie: u32) -> windows::core::Result<()> {
        self.logged("ITfSource::UnadviseSink", || {
            let src: ITfSource = self.real.cast()?;
            // SAFETY: forwarded.
            unsafe { src.UnadviseSink(dwcookie) }
        })
    }
}

impl ITfKeystrokeMgr_Impl for Proxy_Impl {
    fn AdviseKeyEventSink(
        &self,
        tid: u32,
        psink: Ref<ITfKeyEventSink>,
        fforeground: BOOL,
    ) -> windows::core::Result<()> {
        self.logged(
            &format!(
                "AdviseKeyEventSink(tid {tid}, foreground {}) [captured]",
                fforeground.as_bool()
            ),
            || {
                let sink = psink.ok()?.clone();
                let mut s = self
                    .st
                    .try_borrow_mut()
                    .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
                s.sink = Some((tid, sink));
                Ok(())
            },
        )
    }
    fn UnadviseKeyEventSink(&self, tid: u32) -> windows::core::Result<()> {
        self.logged(&format!("UnadviseKeyEventSink(tid {tid}) [captured]"), || {
            let mut s = self
                .st
                .try_borrow_mut()
                .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
            s.sink = None;
            Ok(())
        })
    }
    fn GetForeground(&self) -> windows::core::Result<GUID> {
        self.logged("GetForeground", || Ok(CLSID_TEXT_SERVICE))
    }
    fn TestKeyDown(&self, _w: WPARAM, _l: LPARAM) -> windows::core::Result<BOOL> {
        self.logged("TestKeyDown", || Err(E_NOTIMPL.into()))
    }
    fn TestKeyUp(&self, _w: WPARAM, _l: LPARAM) -> windows::core::Result<BOOL> {
        self.logged("TestKeyUp", || Err(E_NOTIMPL.into()))
    }
    fn KeyDown(&self, _w: WPARAM, _l: LPARAM) -> windows::core::Result<BOOL> {
        self.logged("KeyDown", || Err(E_NOTIMPL.into()))
    }
    fn KeyUp(&self, _w: WPARAM, _l: LPARAM) -> windows::core::Result<BOOL> {
        self.logged("KeyUp", || Err(E_NOTIMPL.into()))
    }
    fn GetPreservedKey(&self, _pic: Ref<ITfContext>, _k: *const TF_PRESERVEDKEY) -> windows::core::Result<GUID> {
        self.logged("GetPreservedKey", || Err(E_NOTIMPL.into()))
    }
    fn IsPreservedKey(&self, rguid: *const GUID, pprekey: *const TF_PRESERVEDKEY) -> windows::core::Result<BOOL> {
        self.logged("IsPreservedKey", || {
            // SAFETY: valid pointers from the caller, or null.
            let (g, k) = unsafe { (rguid.as_ref().copied(), pprekey.as_ref().copied()) };
            let s = self
                .st
                .try_borrow()
                .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
            Ok(BOOL::from(s.preserved.iter().any(|p| {
                Some(p.0) == g && k.is_some_and(|k| (k.uVKey, k.uModifiers) == (p.1, p.2))
            })))
        })
    }
    fn PreserveKey(
        &self,
        tid: u32,
        rguid: *const GUID,
        prekey: *const TF_PRESERVEDKEY,
        _d: &PCWSTR,
        _c: u32,
    ) -> windows::core::Result<()> {
        // SAFETY: valid pointers from the TIP, or null.
        let (g, k) = unsafe { (rguid.as_ref().copied(), prekey.as_ref().copied()) };
        self.logged(&format!("PreserveKey(tid {tid}, {g:?}, {k:?}) [captured]"), || {
            let (Some(g), Some(k)) = (g, k) else {
                return Err(E_INVALIDARG.into());
            };
            let mut s = self
                .st
                .try_borrow_mut()
                .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
            s.preserved.push((g, k.uVKey, k.uModifiers));
            Ok(())
        })
    }
    fn UnpreserveKey(&self, rguid: *const GUID, _k: *const TF_PRESERVEDKEY) -> windows::core::Result<()> {
        // SAFETY: a valid pointer from the TIP, or null.
        let g = unsafe { rguid.as_ref().copied() };
        self.logged("UnpreserveKey [captured]", || {
            let mut s = self
                .st
                .try_borrow_mut()
                .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
            s.preserved.retain(|p| Some(p.0) != g);
            Ok(())
        })
    }
    fn SetPreservedKeyDescription(&self, _g: *const GUID, _d: &PCWSTR, _c: u32) -> windows::core::Result<()> {
        self.logged("SetPreservedKeyDescription", || Ok(()))
    }
    fn GetPreservedKeyDescription(&self, _g: *const GUID) -> windows::core::Result<BSTR> {
        self.logged("GetPreservedKeyDescription", || Err(E_NOTIMPL.into()))
    }
    fn SimulatePreservedKey(&self, _pic: Ref<ITfContext>, _g: *const GUID) -> windows::core::Result<BOOL> {
        self.logged("SimulatePreservedKey", || Err(E_NOTIMPL.into()))
    }
}

/// The keystroke side of TSF, played by the harness: calls the TIP's captured key sink with the real focused
/// context, on the STA thread, as `ITfKeystrokeMgr` would after deciding the TIP is the foreground keyboard TIP.
struct Keys {
    st: Rc<RefCell<ProxyState>>,
    ctx: ITfContext,
}

impl Keys {
    fn sink(&self) -> Option<ITfKeyEventSink> {
        self.st.borrow().sink.as_ref().map(|(_, k)| k.clone())
    }

    /// # Safety
    /// Calls into the TIP on the current (STA) thread; the context is the live focused context.
    unsafe fn call(
        &self,
        f: impl FnOnce(&ITfKeyEventSink, &ITfContext) -> windows::core::Result<BOOL>,
    ) -> windows::core::Result<BOOL> {
        match self.sink() {
            Some(k) => f(&k, &self.ctx),
            // No sink advised: TSF would not call the TIP, so the key is not eaten.
            None => Ok(BOOL(0)),
        }
    }

    unsafe fn test_key_down(&self, w: WPARAM, l: LPARAM) -> windows::core::Result<BOOL> {
        // SAFETY: see `call`.
        unsafe { self.call(|k, c| k.OnTestKeyDown(c, w, l)) }
    }
    unsafe fn key_down(&self, w: WPARAM, l: LPARAM) -> windows::core::Result<BOOL> {
        // SAFETY: see `call`.
        unsafe { self.call(|k, c| k.OnKeyDown(c, w, l)) }
    }
    unsafe fn test_key_up(&self, w: WPARAM, l: LPARAM) -> windows::core::Result<BOOL> {
        // SAFETY: see `call`.
        unsafe { self.call(|k, c| k.OnTestKeyUp(c, w, l)) }
    }
    unsafe fn key_up(&self, w: WPARAM, l: LPARAM) -> windows::core::Result<BOOL> {
        // SAFETY: see `call`.
        unsafe { self.call(|k, c| k.OnKeyUp(c, w, l)) }
    }
    /// Ctrl+Shift+F as TSF delivers a preserved key: OnPreservedKey only when the TIP preserved it; otherwise the key
    /// goes to the application (not eaten).
    unsafe fn simulate_preserved_key(&self, guid: &GUID) -> windows::core::Result<BOOL> {
        let preserved = self.st.borrow().preserved.iter().any(|p| p.0 == *guid);
        if !preserved {
            return Ok(BOOL(0));
        }
        // SAFETY: see `call`.
        unsafe { self.call(|k, c| k.OnPreservedKey(c, guid)) }
    }
}

// ----------------------------------------------------------------------------- choosing the TIP's client id

#[implement(ITfEditSession)]
struct Probe {
    ran: Arc<AtomicBool>,
}

impl ITfEditSession_Impl for Probe_Impl {
    fn DoEditSession(&self, _ec: u32) -> windows::core::Result<()> {
        self.ran.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// Picks the client id the TIP runs with: the first candidate for which real TSF grants a synchronous read edit
/// session on a pushed throwaway context. Logs every result.
fn probe_client_id(tm: &ITfThreadMgr, app_tid: u32, candidates: &[(u32, &str)], setup: &mut Vec<String>) -> u32 {
    let attempt = || -> windows::core::Result<Vec<(u32, String, bool)>> {
        let st = Rc::new(RefCell::new(StoreState::default()));
        // SAFETY: a plain query.
        let owner = unsafe { GetCurrentThreadId() };
        let store: ITextStoreACP = Store { owner, st }.into();
        let unk: IUnknown = store.cast()?;
        // SAFETY: a throwaway document on the real thread manager, popped below.
        let dim = unsafe { tm.CreateDocumentMgr() }?;
        let mut ctx: Option<ITfContext> = None;
        let mut ec = 0u32;
        // SAFETY: valid out pointers.
        unsafe { dim.CreateContext(app_tid, 0, &unk, &mut ctx, &mut ec) }?;
        let ctx = ctx.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        // SAFETY: pushes the throwaway context.
        unsafe { dim.Push(&ctx) }?;
        let mut out = Vec::new();
        for (tid, name) in candidates {
            let ran = Arc::new(AtomicBool::new(false));
            let session: ITfEditSession = Probe { ran: ran.clone() }.into();
            // SAFETY: a synchronous read session with the candidate client id.
            let r = unsafe {
                ctx.RequestEditSession(
                    *tid,
                    &session,
                    TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0),
                )
            };
            let text = match &r {
                Ok(hr) => format!("S_OK, session result {}", hr_text(*hr)),
                Err(e) => format!("FAILED {}", hr_text(e.code())),
            };
            let ok = matches!(&r, Ok(hr) if hr.is_ok()) && ran.load(Ordering::SeqCst);
            out.push((*tid, format!("probe RequestEditSession(tid {tid}, {name}): {text}"), ok));
        }
        // SAFETY: undoes the push.
        let _ = unsafe { dim.Pop(TF_POPF_ALL) };
        Ok(out)
    };
    match attempt() {
        Ok(results) => {
            let mut chosen = None;
            for (tid, line, ok) in results {
                setup.push(line);
                if ok && chosen.is_none() {
                    chosen = Some(tid);
                }
            }
            let tid = chosen.unwrap_or(candidates[0].0);
            setup.push(format!(
                "TIP client id: {tid}{}",
                if chosen.is_some() {
                    ""
                } else {
                    " (no candidate passed the probe; using the first)"
                }
            ));
            tid
        }
        Err(e) => {
            setup.push(format!(
                "client id probe failed to run: {e}; using tid {}",
                candidates[0].0
            ));
            candidates[0].0
        }
    }
}

// ----------------------------------------------------------------------------- one TSF host with the TIP active

/// How the "application" sends a key (fix note §1 item 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route {
    /// `TestKeyDown`, then `KeyDown` (and `TestKeyUp`, then `KeyUp`), always both.
    TestThenDown,
    /// `KeyDown` and `KeyUp` only, as hosts of type (a) do.
    DownOnly,
}

struct Press {
    test: Option<Result<bool, HRESULT>>,
    down: Result<bool, HRESULT>,
}

impl Press {
    fn test_eaten(&self) -> bool {
        matches!(self.test, Some(Ok(true)))
    }

    fn down_eaten(&self) -> bool {
        matches!(self.down, Ok(true))
    }
}

fn show_result(r: &Result<bool, HRESULT>) -> String {
    match r {
        Ok(b) => format!("S_OK eaten={}", if *b { "TRUE" } else { "FALSE" }),
        Err(hr) => format!("FAILED {}", hr_text(*hr)),
    }
}

struct Options {
    text: &'static str,
    scope: Vec<i32>,
    /// Extra empty documents (document manager, context, store), pushed before the TIP is activated and never
    /// focused at setup. `Host::switch_to(i)` focuses document `i` (0 is the main one).
    extra_docs: usize,
    /// Activate the TIP only after the main document is pushed and focused, as when the user selects the IME in a
    /// window that already has focus (no focus event reaches the TIP).
    activate_after_focus: bool,
    /// Revision 5 (C-66): which isolated DLL copy, and so which `data\` folder, the host uses.
    data: DataSet,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            text: "",
            scope: vec![IS_DEFAULT.0],
            extra_docs: 0,
            activate_after_focus: false,
            data: DataSet::Synthetic,
        }
    }
}

/// One document of the "application": a document manager with one context over its own store.
struct Doc {
    dim: ITfDocumentMgr,
    ctx: ITfContext,
    st: Rc<RefCell<StoreState>>,
    _store: ITextStoreACP,
    watch_cookie: Option<(ITfSource, u32)>,
}

/// Creates one document on the real thread manager, with the harness's edit sink advised on its context. It is not
/// pushed.
fn make_doc(
    tm: &ITfThreadMgr,
    app_tid: u32,
    owner: u32,
    watch_sink: &ITfTextEditSink,
    text: &str,
    scope: Vec<i32>,
    setup: &mut Vec<String>,
) -> Result<Doc, String> {
    let st = Rc::new(RefCell::new(StoreState {
        text: text.encode_utf16().collect(),
        sel: (text.len() as i32, text.len() as i32),
        scope,
        ..Default::default()
    }));
    let store: ITextStoreACP = Store { owner, st: st.clone() }.into();
    let unk: IUnknown = store.cast().map_err(|e| format!("store -> IUnknown: {e}"))?;
    // SAFETY: creates a document manager on the active thread manager.
    let dim = unsafe { tm.CreateDocumentMgr() }.map_err(|e| format!("ITfThreadMgr::CreateDocumentMgr: {e}"))?;
    let mut ctx: Option<ITfContext> = None;
    let mut ec = 0u32;
    // SAFETY: valid out pointers; the store lives as long as the document.
    unsafe { dim.CreateContext(app_tid, 0, &unk, &mut ctx, &mut ec) }
        .map_err(|e| format!("ITfDocumentMgr::CreateContext(store): {e}"))?;
    let ctx = ctx.ok_or_else(|| "CreateContext returned no context".to_string())?;
    let watch_cookie = match ctx.cast::<ITfSource>() {
        // SAFETY: advises the harness's edit sink on the context; undone in Drop.
        Ok(src) => match unsafe { src.AdviseSink(&ITfTextEditSink::IID, watch_sink) } {
            Ok(c) => Some((src, c)),
            Err(e) => {
                setup.push(format!("harness ITfTextEditSink not advised: {e}"));
                None
            }
        },
        Err(e) => {
            setup.push(format!("context -> ITfSource: {e}"));
            None
        }
    };
    Ok(Doc {
        dim,
        ctx,
        st,
        _store: store,
        watch_cookie,
    })
}

struct Host {
    clause: &'static str,
    tm: ITfThreadMgr,
    tip: ITfTextInputProcessorEx,
    keys: Keys,
    proxy: Rc<RefCell<ProxyState>>,
    _proxy: ITfThreadMgr,
    /// Every document; `st` and `keys.ctx` are those of the focused one (`cur`).
    docs: Vec<Doc>,
    cur: usize,
    st: Rc<RefCell<StoreState>>,
    watch: Rc<RefCell<WatchState>>,
    /// Whether the harness's edit sink is advised on every document.
    watched: bool,
    setup: Vec<String>,
    steps: Vec<String>,
    log_mark: usize,
    watch_mark: usize,
    proxy_mark: usize,
    /// Fix 0007: the application's client id and thread, for contexts the harness pushes later.
    app_tid: u32,
    owner: u32,
    /// Fix 0007: the harness's own thread-manager event sink and layout sinks (`Host::watch_events`), and the
    /// contexts pushed with `Host::push_context`.
    events: Rc<RefCell<EventState>>,
    event_sink: Option<IUnknown>,
    event_cookies: Vec<(ITfSource, u32)>,
    pushed: Vec<Pushed>,
}

fn inconclusive_msg(clause: &str, why: &str) -> String {
    format!(
        "{clause}: INCONCLUSIVE (harness, not a product result): {why}. The in-process TSF host could not show the \
         behaviour, so this run says nothing about the TIP; return to fix note 0006 D-2 (§6 feasibility)."
    )
}

impl Host {
    fn new(clause: &'static str, opts: Options) -> Host {
        match Host::try_new(clause, opts) {
            Ok(h) => h,
            Err((why, setup)) => panic!(
                "{}\nsetup:\n  {}",
                inconclusive_msg(clause, &format!("setup failed: {why}")),
                setup.join("\n  ")
            ),
        }
    }

    fn try_new(clause: &'static str, opts: Options) -> Result<Host, (String, Vec<String>)> {
        let mut setup: Vec<String> = Vec::new();
        macro_rules! step {
            ($what:expr, $e:expr) => {
                match $e {
                    Ok(v) => {
                        setup.push(format!("{}: ok", $what));
                        v
                    }
                    Err(e) => {
                        let why = format!("{}: {}", $what, e);
                        setup.push(why.clone());
                        return Err((why, setup));
                    }
                }
            };
        }
        let iso = step!("isolate rpy_tip.dll", isolated(opts.data));
        setup.push(format!(
            "DLL copy {} (root {}); data: {}",
            iso.dll.display(),
            iso.root.display(),
            iso.data_note
        ));
        setup.push(format!("thread {}", unsafe { GetCurrentThreadId() }));

        // SAFETY: creates TSF's thread manager for this STA thread.
        let tm: ITfThreadMgr = step!("CoCreateInstance(CLSID_TF_ThreadMgr)", unsafe {
            CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)
        });
        let tmx: ITfThreadMgrEx = step!("ITfThreadMgr -> ITfThreadMgrEx", tm.cast());
        let mut app_tid = 0u32;
        let flags = TF_TMAE_NOACTIVATETIP | TF_TMAE_SECUREMODE;
        // SAFETY: the out pointer is valid; deactivated in Drop.
        step!("ITfThreadMgrEx::ActivateEx(NOACTIVATETIP | SECUREMODE)", unsafe {
            tmx.ActivateEx(&mut app_tid, flags)
        });
        // SAFETY: a plain query.
        let active = unsafe { tmx.GetActiveFlags() };
        setup.push(format!("app client id {app_tid}; GetActiveFlags = {active:?}"));
        let client: ITfClientId = step!("ITfThreadMgr -> ITfClientId", tm.cast());
        // SAFETY: the GUID is a static.
        let clsid_tid = unsafe { client.GetClientId(&CLSID_TEXT_SERVICE) };
        setup.push(format!("ITfClientId::GetClientId(CLSID_TEXT_SERVICE) = {clsid_tid:?}"));

        // The text service's client id: the one TSF gives its CLSID, else the app's; whichever real TSF accepts
        // for edit sessions (probed). The TIP is activated with the proxy thread manager (fix note §6 amendment).
        let mut candidates: Vec<(u32, &str)> = Vec::new();
        if let Ok(t) = clsid_tid {
            candidates.push((t, "GetClientId(CLSID_TEXT_SERVICE)"));
        }
        candidates.push((app_tid, "the app's client id"));
        let tip_tid = probe_client_id(&tm, app_tid, &candidates, &mut setup);
        // SAFETY: a plain query.
        let owner = unsafe { GetCurrentThreadId() };
        let proxy_st = Rc::new(RefCell::new(ProxyState::default()));
        let proxy: ITfThreadMgr = Proxy {
            owner,
            real: tm.clone(),
            st: proxy_st.clone(),
        }
        .into();
        let watch = Rc::new(RefCell::new(WatchState::default()));
        let watch_sink: ITfTextEditSink = Watch {
            owner,
            st: watch.clone(),
            tip_tid,
        }
        .into();
        let mut docs = vec![step!(
            "main document",
            make_doc(
                &tm,
                app_tid,
                owner,
                &watch_sink,
                opts.text,
                opts.scope.clone(),
                &mut setup
            )
        )];
        for i in 0..opts.extra_docs {
            let d = step!(
                format!("extra document {}", i + 1),
                make_doc(&tm, app_tid, owner, &watch_sink, "", vec![IS_DEFAULT.0], &mut setup)
            );
            // SAFETY: pushes the extra document's context; popped in Drop.
            step!(format!("push extra document {}", i + 1), unsafe { d.dim.Push(&d.ctx) });
            docs.push(d);
        }
        let watched = docs.iter().all(|d| d.watch_cookie.is_some());
        setup.push(format!("harness ITfTextEditSink advised on every document: {watched}"));
        if opts.activate_after_focus {
            // SAFETY: pushes the main context and focuses it before the TIP exists; undone in Drop.
            step!("ITfDocumentMgr::Push (before activation)", unsafe {
                docs[0].dim.Push(&docs[0].ctx)
            });
            // SAFETY: as above.
            step!("ITfThreadMgr::SetFocus (before activation)", unsafe {
                tm.SetFocus(&docs[0].dim)
            });
            pump();
        }
        let tip = step!("create the text service", new_text_service(iso));
        // SAFETY: the proxy and the client id are valid for the call.
        let activated = unsafe { tip.ActivateEx(&proxy, tip_tid, 0) };
        setup.append(&mut proxy_st.borrow_mut().log);
        step!(
            format!("TIP ActivateEx(proxy thread manager, tid {tip_tid})"),
            activated
        );
        {
            let p = proxy_st.borrow();
            setup.push(format!(
                "captured key sink: {}; preserved keys: {:?}",
                p.sink
                    .as_ref()
                    .map_or("none".to_string(), |(t, _)| format!("advised with tid {t}")),
                p.preserved
            ));
            if p.sink.is_none() {
                let why = "the TIP activated without advising a key sink through the proxy".to_string();
                setup.push(why.clone());
                return Err((why, setup));
            }
        }

        if opts.activate_after_focus {
            // The TIP becomes the foreground keyboard TIP in a focused window: TSF tells its key sink.
            let sink = proxy_st.borrow().sink.as_ref().map(|(_, k)| k.clone());
            if let Some(k) = sink {
                // SAFETY: the TIP's key sink, on its thread.
                let r = unsafe { k.OnSetFocus(true) };
                setup.push(format!("key sink OnSetFocus(TRUE) after activation: {r:?}"));
            }
        } else {
            // SAFETY: pushes the context and focuses its document manager; undone in Drop.
            step!("ITfDocumentMgr::Push", unsafe { docs[0].dim.Push(&docs[0].ctx) });
            // SAFETY: as above.
            step!("ITfThreadMgr::SetFocus", unsafe { tm.SetFocus(&docs[0].dim) });
        }
        pump();
        if docs.iter().any(|d| d.st.borrow().sink.is_none()) {
            let why = "TSF never advised ITextStoreACPSink on a store".to_string();
            setup.push(why.clone());
            return Err((why, setup));
        }
        let st = docs[0].st.clone();
        let ctx = docs[0].ctx.clone();
        Ok(Host {
            clause,
            tm,
            tip,
            keys: Keys {
                st: proxy_st.clone(),
                ctx,
            },
            proxy: proxy_st,
            _proxy: proxy,
            docs,
            cur: 0,
            st,
            watch,
            watched,
            setup,
            steps: Vec::new(),
            log_mark: 0,
            watch_mark: 0,
            proxy_mark: 0,
            app_tid,
            owner,
            events: Rc::new(RefCell::new(EventState::default())),
            event_sink: None,
            event_cookies: Vec::new(),
            pushed: Vec::new(),
        })
    }

    // ------------------------------------------------------------------------- observations

    fn text(&self) -> String {
        self.st.borrow().text_string()
    }

    /// Composition events seen by the store: starts, updates, ends.
    fn events(&self) -> (u32, u32, u32) {
        let s = self.st.borrow();
        (s.starts, s.updates, s.ends)
    }

    fn starts(&self) -> u32 {
        self.st.borrow().starts
    }

    fn active(&self) -> i32 {
        self.st.borrow().active
    }

    fn scope_queries(&self) -> u32 {
        self.st.borrow().scope_queries
    }

    fn state_line(&self) -> String {
        let s = self.st.borrow();
        let w = self.watch.borrow();
        format!(
            "text={:?} sel=({},{}) compositions start/update/end/active={}/{}/{}/{} scope={:?} scope queries={} \
             OnEndEdit seen={} (TIP's own per InWriteSession={}) candidate window visible={}",
            s.text_string(),
            s.sel.0,
            s.sel.1,
            s.starts,
            s.updates,
            s.ends,
            s.active,
            s.scope,
            s.scope_queries,
            w.end_edits,
            w.tip_writes,
            window_visible()
        )
    }

    /// Records one step: what was done, and what the store and TSF reported since the previous step.
    fn record(&mut self, what: String) {
        let mut line = format!("[{}] {what}\n      {}", self.steps.len() + 1, self.state_line());
        {
            let s = self.st.borrow();
            for l in &s.log[self.log_mark.min(s.log.len())..] {
                let _ = write!(line, "\n      store: {l}");
            }
            self.log_mark = s.log.len();
        }
        {
            let w = self.watch.borrow();
            for l in &w.log[self.watch_mark.min(w.log.len())..] {
                let _ = write!(line, "\n      tsf: {l}");
            }
            self.watch_mark = w.log.len();
        }
        {
            let p = self.proxy.borrow();
            for l in &p.log[self.proxy_mark.min(p.log.len())..] {
                let _ = write!(line, "\n      {l}");
            }
            self.proxy_mark = p.log.len();
        }
        // Fix 0007: what the harness's own thread-manager and layout sinks saw (empty unless `watch_events` ran).
        for l in std::mem::take(&mut self.events.borrow_mut().log) {
            let _ = write!(line, "\n      {l}");
        }
        self.steps.push(line);
    }

    fn report(&self) -> String {
        format!(
            "setup:\n  {}\nsteps:\n  {}\nfinal: {}",
            self.setup.join("\n  "),
            self.steps.join("\n  "),
            self.state_line()
        )
    }

    fn inconclusive(&self, why: &str) -> ! {
        panic!("{}\n{}", inconclusive_msg(self.clause, why), self.report())
    }

    fn verdict(&self, failures: &[String]) {
        assert!(
            failures.is_empty(),
            "{} FAILED:\n- {}\n{}",
            self.clause,
            failures.join("\n- "),
            self.report()
        );
    }

    /// Prints the log of a passing test too, so one CI run shows every test's trace (`--nocapture`).
    fn trace(&self) {
        eprintln!("---- {} trace\n{}", self.clause, self.report());
    }

    // ------------------------------------------------------------------------- actions

    fn press(&mut self, vk: u16, route: Route) -> Press {
        let scan = scan_of(vk) as isize;
        let down_l = LPARAM(1 | (scan << 16));
        let up_l = LPARAM(1 | (scan << 16) | (1 << 30) | (1 << 31));
        let w = WPARAM(usize::from(vk));
        let test = (route == Route::TestThenDown).then(|| {
            // SAFETY: plain keystroke calls on the active thread manager.
            let r = unsafe { self.keys.test_key_down(w, down_l) }
                .map(|b| b.as_bool())
                .map_err(|e| e.code());
            pump();
            r
        });
        // SAFETY: as above.
        let down = unsafe { self.keys.key_down(w, down_l) }
            .map(|b| b.as_bool())
            .map_err(|e| e.code());
        pump();
        // SAFETY: as above. Key-ups are never eaten (C-59); their results are only logged.
        let test_up = (route == Route::TestThenDown).then(|| {
            unsafe { self.keys.test_key_up(w, up_l) }
                .map(|b| b.as_bool())
                .map_err(|e| e.code())
        });
        // SAFETY: as above.
        let up = unsafe { self.keys.key_up(w, up_l) }
            .map(|b| b.as_bool())
            .map_err(|e| e.code());
        pump();
        let mut what = format!("{} {route:?}:", key_name(vk));
        if let Some(t) = &test {
            let _ = write!(what, " TestKeyDown {};", show_result(t));
        }
        let _ = write!(what, " KeyDown {};", show_result(&down));
        if let Some(t) = &test_up {
            let _ = write!(what, " TestKeyUp {};", show_result(t));
        }
        let _ = write!(what, " KeyUp {}", show_result(&up));
        self.record(what);
        Press { test, down }
    }

    /// Types `s` with both calls per key; true when every TestKeyDown and KeyDown was eaten.
    fn type_str(&mut self, s: &str) -> bool {
        let mut all = true;
        for c in s.chars() {
            let p = self.press(vk_of(c), Route::TestThenDown);
            all &= p.test_eaten() && p.down_eaten();
        }
        all
    }

    fn test_only(&mut self, vk: u16) -> Result<bool, HRESULT> {
        let scan = scan_of(vk) as isize;
        // SAFETY: a plain keystroke call on the active thread manager.
        let r = unsafe {
            self.keys
                .test_key_down(WPARAM(usize::from(vk)), LPARAM(1 | (scan << 16)))
        }
        .map(|b| b.as_bool())
        .map_err(|e| e.code());
        pump();
        self.record(format!("{} TestKeyDown only: {}", key_name(vk), show_result(&r)));
        r
    }

    fn ctrl_shift_f(&mut self) -> Result<bool, HRESULT> {
        // SAFETY: the context and GUID are valid for the call.
        let r = unsafe { self.keys.simulate_preserved_key(&GUID_PRESERVED_KEY_SCRIPT) }
            .map(|b| b.as_bool())
            .map_err(|e| e.code());
        pump();
        self.record(format!(
            "Ctrl+Shift+F (OnPreservedKey if preserved): {}",
            show_result(&r)
        ));
        r
    }

    fn set_scope(&mut self, scope: Vec<i32>) {
        self.st.borrow_mut().scope = scope.clone();
        self.record(format!("store: input scope is now {scope:?} (no focus change)"));
    }

    /// One `OnSelectionChange` from the application, outside any lock, after setting the caret to `pos`.
    fn notify_selection(&mut self, pos: i32) -> String {
        let sink = {
            let mut s = self.st.borrow_mut();
            s.sel = (pos, pos);
            s.sink.clone()
        };
        let r = match sink {
            // SAFETY: TSF's sink; called outside any lock, with no store borrow held.
            Some(k) => unsafe { k.OnSelectionChange() }.map_err(|e| e.code()),
            None => Err(E_UNEXPECTED),
        };
        pump();
        format!("sel->({pos},{pos}) OnSelectionChange {:?}", r.map_err(hr_text))
    }

    /// A foreign change, as a host reports its own selection changes: first one `OnSelectionChange` with the caret
    /// where it is (so a composition is not disturbed); if TSF reported nothing, the caret moves to the start and back
    /// to the end, each with `OnSelectionChange`. Returns the number of `OnEndEdit` notifications TSF sent to the
    /// harness's own sink meanwhile, or None when that sink is not advised.
    fn foreign_selection_change(&mut self) -> Option<u32> {
        let before = self.watch.borrow().end_edits;
        let (end, caret) = {
            let s = self.st.borrow();
            (s.len(), s.sel.1)
        };
        let mut results = vec![self.notify_selection(caret)];
        if self.watch.borrow().end_edits == before {
            results.push(self.notify_selection(0));
            results.push(self.notify_selection(end));
        }
        let seen = self.watch.borrow().end_edits - before;
        self.record(format!(
            "foreign selection change by the application: {}; OnEndEdit to the harness sink: {seen}",
            results.join(", ")
        ));
        self.watched.then_some(seen)
    }

    /// The foreign change, and INCONCLUSIVE when TSF reported none of it (the harness cannot reproduce cases b–c).
    fn foreign_change_or_inconclusive(&mut self) {
        if self.foreign_selection_change() == Some(0) {
            self.inconclusive(
                "the application's OnSelectionChange produced no OnEndEdit at all, so the harness cannot make \
                 TSF report a foreign change",
            );
        }
    }

    /// KeySink::OnSetFocus, as TSF sends it to the foreground keyboard TIP when its thread loses or gains the
    /// foreground (a window switch).
    fn key_focus(&mut self, foreground: bool) {
        let sink = self.proxy.borrow().sink.as_ref().map(|(_, k)| k.clone());
        let r = match sink {
            // SAFETY: the TIP's key sink, on its thread.
            Some(k) => unsafe { k.OnSetFocus(foreground) }.map_err(|e| hr_text(e.code())),
            None => Err("no key sink".to_string()),
        };
        pump();
        self.record(format!(
            "key sink OnSetFocus({}): {r:?}",
            if foreground { "TRUE" } else { "FALSE" }
        ));
    }

    /// Moves the focus to document `i` with the real thread manager. With `window_switch`, the key sink is told the
    /// thread lost and regained the foreground around it, as on a switch between windows.
    fn switch_to(&mut self, i: usize, window_switch: bool) {
        if window_switch {
            self.key_focus(false);
        }
        // SAFETY: focuses a pushed document of this thread manager.
        let r = unsafe { self.tm.SetFocus(&self.docs[i].dim) }.map_err(|e| hr_text(e.code()));
        pump();
        self.cur = i;
        self.st = self.docs[i].st.clone();
        self.keys.ctx = self.docs[i].ctx.clone();
        self.log_mark = self.st.borrow().log.len();
        self.record(format!("ITfThreadMgr::SetFocus(document {i}): {r:?}"));
        if window_switch {
            self.key_focus(true);
        }
    }

    /// The text of document `i`.
    fn text_of(&self, i: usize) -> String {
        self.docs[i].st.borrow().text_string()
    }

    /// The application reports a layout change of its view (`ITextStoreACPSink::OnLayoutChange(TS_LC_CHANGE)`),
    /// then its own late selection change without moving the caret (`OnSelectionChange`), outside any lock.
    fn app_layout_and_selection(&mut self) {
        let (sink, caret) = {
            let s = self.st.borrow();
            (s.sink.clone(), s.sel.1)
        };
        let r = match sink {
            // SAFETY: TSF's sink; called outside any lock, with no store borrow held.
            Some(k) => unsafe { k.OnLayoutChange(TS_LC_CHANGE, 1) }.map_err(|e| hr_text(e.code())),
            None => Err("no store sink".to_string()),
        };
        pump();
        let sel = self.notify_selection(caret);
        self.record(format!("application OnLayoutChange(TS_LC_CHANGE): {r:?}; then {sel}"));
    }

    fn refuse_sync_reads(&mut self, on: bool) -> u32 {
        let mut s = self.st.borrow_mut();
        s.refuse_sync_reads = on;
        let n = s.refused;
        drop(s);
        self.record(format!(
            "store: synchronous read locks are {}",
            if on { "REFUSED" } else { "granted" }
        ));
        n
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        for (src, cookie) in self.event_cookies.drain(..) {
            // SAFETY: undoes an advise made in `watch_events` or `push_context`.
            let _ = unsafe { src.UnadviseSink(cookie) };
        }
        for d in &mut self.docs {
            if let Some((src, cookie)) = d.watch_cookie.take() {
                // SAFETY: undoes the advise made in `make_doc`.
                let _ = unsafe { src.UnadviseSink(cookie) };
            }
        }
        // SAFETY: undoes the activation, the pushes and the thread manager activation, in reverse order.
        unsafe {
            let _ = self.tip.Deactivate();
            for d in &self.docs {
                let _ = d.dim.Pop(TF_POPF_ALL);
            }
            let _ = self.tm.Deactivate();
        }
        pump();
    }
}

/// Dispatches the messages queued for this thread (TSF and the candidate window post to it).
fn pump() {
    for _ in 0..2 {
        let mut msg = MSG::default();
        for _ in 0..1000 {
            // SAFETY: `msg` is a valid out buffer; messages of this thread only.
            if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            // SAFETY: dispatches the message just retrieved.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    // SAFETY: `l` is the `Vec<HWND>` passed by `window_visible`, alive for the enumeration.
    unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
    BOOL(1)
}

/// Whether a candidate window of the TIP is visible on this thread (C-62, INV-16: no window).
fn window_visible() -> bool {
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: enumerates this thread's windows into `all`.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(collect),
            LPARAM(&mut all as *mut Vec<HWND> as isize),
        );
    }
    all.into_iter().any(|h| {
        let mut buf = [0u16; 256];
        // SAFETY: valid buffer; `h` was just enumerated.
        let n = unsafe { GetClassNameW(h, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize]) == WINDOW_CLASS && unsafe { IsWindowVisible(h) }.as_bool()
    })
}

/// The first key of a test must be eaten in an ordinary field; this is idle-path behaviour the defect does not
/// touch. When it is not, the harness does not work and nothing else in the test means anything.
fn require_routed(h: &Host, p: &Press, what: &str) {
    let eaten = match p.test {
        Some(_) => p.test_eaten() && p.down_eaten(),
        None => p.down_eaten(),
    };
    if !eaten {
        h.inconclusive(&format!(
            "{what} in an ordinary field was not eaten although it was delivered to the TIP's captured key sink; \
             idle keys are not touched by the defect, so the harness is not working (see the log: a refused edit \
             session or a proxied call that failed)"
        ));
    }
}

// ----------------------------------------------------------------------------- control (expected green today)

/// Control for C-59 and C-61 (fix note §6): TestKeyDown then KeyDown for `n`, then for `i`, composes `ni` in one
/// composition. Expected to pass before the fix: it shows that keys reach the TIP and that compositions are seen, so
/// the red results of the other tests are about the TIP.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_c61_control_test_then_keydown_composes_ni() {
    on_sta(|| {
        let mut h = Host::new("C-59/C-61 control", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let i = h.press(VK_I, Route::TestThenDown);
        let mut failures = Vec::new();
        if !i.test_eaten() {
            failures.push("C-59: TestKeyDown('i') while composing `n` returns TRUE (would_handle)".to_string());
        }
        if !i.down_eaten() {
            failures.push("C-59: KeyDown('i') right after TestKeyDown('i') is eaten".to_string());
        }
        if h.text() != "ni" {
            failures.push(format!(
                "C-61: the document shows the inline text \"ni\", got {:?}",
                h.text()
            ));
        }
        if h.starts() != 1 || h.active() != 1 {
            failures.push(format!(
                "C-61: one TSF composition, started once and still alive; got {} start(s), {} active",
                h.starts(),
                h.active()
            ));
        }
        if !failures.is_empty() {
            failures.push(
                "CONTROL FAILED: the harness or TSF behaves unlike fix note 0006 assumes, so the red results of the \
                 other tip_tsf_host tests cannot be read as reproductions"
                    .to_string(),
            );
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 1

/// C-59, C-61 (fix note §1 item 3 case a, §3 R1): a host that calls KeyDown without TestKeyDown. `n` then `i` are
/// both eaten and compose `ni` in one composition. Red before the fix: the TIP's own write for `n` marks the policy
/// stale, and KeyDown while composing does not re-read it.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_c61_keydown_without_testkeydown_composes_ni() {
    on_sta(|| {
        let mut h = Host::new("C-59/C-61 (case a)", Options::default());
        let n = h.press(VK_N, Route::DownOnly);
        require_routed(&h, &n, "KeyDown 'n' (no TestKeyDown)");
        let i = h.press(VK_I, Route::DownOnly);
        let mut failures = Vec::new();
        if !i.down_eaten() {
            failures.push(
                "C-59: KeyDown('i') without TestKeyDown, composing `n` in an ordinary field, is eaten (the policy \
                 allows composition and the IME is open)"
                    .to_string(),
            );
        }
        if h.text() != "ni" {
            failures.push(format!(
                "C-61: the document shows the inline text \"ni\", got {:?}",
                h.text()
            ));
        }
        if h.starts() != 1 || h.active() != 1 {
            failures.push(format!(
                "C-61: one TSF composition, started once and still alive; got {} start(s), {} active",
                h.starts(),
                h.active()
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 2

/// C-59, C-61 (fix note §1 item 3 case b, §3 R2, R3): TestKeyDown('i') succeeds, then the application changes the
/// selection inside the composition (a foreign edit), then KeyDown('i'). The key is eaten and `ni` stays one
/// composition. Red before the fix: the foreign change marks the policy stale and KeyDown while composing does not
/// re-read it.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_c61_foreign_change_between_testkeydown_and_keydown() {
    on_sta(|| {
        let mut h = Host::new("C-59/C-61 (case b)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let mut failures = Vec::new();
        let t = h.test_only(VK_I);
        if t != Ok(true) {
            failures.push(format!(
                "C-59: TestKeyDown('i') while composing `n` returns TRUE (would_handle), got {}",
                show_result(&t)
            ));
        }
        h.foreign_change_or_inconclusive();
        let scan = scan_of(VK_I) as isize;
        // SAFETY: a plain keystroke call on the active thread manager.
        let down = unsafe { h.keys.key_down(WPARAM(usize::from(VK_I)), LPARAM(1 | (scan << 16))) }
            .map(|b| b.as_bool())
            .map_err(|e| e.code());
        pump();
        // SAFETY: as above; the matching key-up, never eaten.
        let up = unsafe {
            h.keys
                .key_up(WPARAM(usize::from(VK_I)), LPARAM(1 | (scan << 16) | (3 << 30)))
        }
        .map(|b| b.as_bool())
        .map_err(|e| e.code());
        pump();
        h.record(format!(
            "'i' KeyDown {}; KeyUp {}",
            show_result(&down),
            show_result(&up)
        ));
        if down != Ok(true) {
            failures.push(
                "C-59 (R2, R3): KeyDown('i') after a foreign selection change is eaten: the stale policy is re-read \
                 before the decision and still allows composition"
                    .to_string(),
            );
        }
        if h.text() != "ni" {
            failures.push(format!(
                "C-61: the document shows the inline text \"ni\", got {:?}",
                h.text()
            ));
        }
        if h.starts() != 1 || h.active() != 1 {
            failures.push(format!(
                "C-61: one TSF composition, started once and still alive; got {} start(s), {} active",
                h.starts(),
                h.active()
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 3

fn has_simplified(s: &str) -> bool {
    s.contains("发展")
}

fn has_traditional(s: &str) -> bool {
    s.contains("發展")
}

/// C-60 (fix note §1 item 4): Ctrl+Shift+F is eaten and toggles the script both while composing after a commit and
/// when idle after a commit. Red before the fix: every TIP write marks the policy stale and OnPreservedKey never
/// re-reads it.
///
/// With the real data, the toggle is observed inside one composition: `fazhan`, Ctrl+Shift+F, Space commits the other
/// script than the `fazhan` + Space before it. The toggle is not observed across a composition start, because the
/// TIP reloads `state.toml` there (C-40, C-79), and with `broker = None` (the harness's secure mode) nothing persists
/// the toggle, so that result would depend on behaviour outside this fix. The idle toggle is asserted as eaten only.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c60_ctrl_shift_f_after_a_commit_toggles_the_script() {
    on_sta(|| {
        let mut h = Host::new("C-60", Options::default());
        let f = h.press(VK_F, Route::TestThenDown);
        require_routed(&h, &f, "TestKeyDown+KeyDown 'f'");
        let mut failures = Vec::new();
        if !h.type_str("azhan ") {
            failures.push(
                "C-59 (setup of C-60): typing \"azhan\" + Space with TestKeyDown+KeyDown is eaten key by key"
                    .to_string(),
            );
        }
        let first = h.text();
        if !h.type_str("fazhan") {
            failures.push("C-59 (setup of C-60): typing \"fazhan\" after the commit is eaten key by key".to_string());
        }
        let r = h.ctrl_shift_f();
        if r != Ok(true) {
            failures.push(format!(
                "C-60: Ctrl+Shift+F while composing after a commit, in an ordinary field, is eaten (toggles the \
                 script and is not passed to the app); OnPreservedKey gave {}. If no preserved key is listed in the \
                 setup log, check that the user's config.toml does not set traditional_hotkey = false",
                show_result(&r)
            ));
        }
        let space = h.press(VK_SPACE, Route::TestThenDown);
        if !(space.test_eaten() && space.down_eaten()) {
            failures.push("C-59: Space after the toggle commits (TestKeyDown and KeyDown eaten)".to_string());
        }
        let second = h.text();
        let added = second.strip_prefix(first.as_str()).unwrap_or(&second).to_string();
        if has_simplified(&first) && !has_traditional(&added) {
            failures.push(format!(
                "C-60, C-18: after the toggle, the composition commits Traditional 發展; first commit {first:?}, \
                 second {added:?}"
            ));
        } else if has_traditional(&first) && !has_simplified(&added) {
            failures.push(format!(
                "C-60, C-18: after the toggle (from Traditional, set by the user's state.toml), the composition \
                 commits Simplified 发展; first commit {first:?}, second {added:?}"
            ));
        } else if !has_simplified(&first) && !has_traditional(&first) {
            failures.push(format!(
                "C-59, C-61 (setup of C-60): fazhan + Space commits 发展 from the synthetic lexicon; first commit \
                 {first:?}"
            ));
        }
        let idle = h.ctrl_shift_f();
        if idle != Ok(true) {
            failures.push(format!(
                "C-60: Ctrl+Shift+F when idle after a commit, in an ordinary field, is eaten; OnPreservedKey \
                 gave {}",
                show_result(&idle)
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 4

/// INV-16 (fix note §6 test 4, guard): in a Password scope set before typing, no key is eaten (with or without
/// TestKeyDown), no composition starts, no window shows, and Ctrl+Shift+F reaches the application. Green before
/// the fix. The test then shows that keys are handled, so the green result means something.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn inv16_password_scope_before_typing_eats_no_key() {
    on_sta(|| {
        let mut h = Host::new(
            "INV-16 (password before typing)",
            Options {
                text: "ab",
                scope: vec![IS_PASSWORD.0],
                ..Default::default()
            },
        );
        let mut failures = Vec::new();
        let p = h.press(VK_N, Route::TestThenDown);
        if p.test_eaten() || p.down_eaten() {
            failures.push(format!(
                "INV-16: in a Password scope, TestKeyDown/KeyDown('n') are not eaten; got TestKeyDown {}, KeyDown {}",
                show_result(p.test.as_ref().unwrap_or(&Ok(false))),
                show_result(&p.down)
            ));
        }
        let q = h.press(VK_N, Route::DownOnly);
        if q.down_eaten() {
            failures.push("INV-16: in a Password scope, KeyDown('n') without TestKeyDown is not eaten".to_string());
        }
        let r = h.ctrl_shift_f();
        if r == Ok(true) {
            failures.push("INV-16: in a Password scope, Ctrl+Shift+F is not eaten (it reaches the app)".to_string());
        }
        if h.starts() != 0 {
            failures.push(format!("INV-16: no composition starts; got {} start(s)", h.starts()));
        }
        if h.text() != "ab" {
            failures.push(format!(
                "INV-16: the document is unchanged (\"ab\"), got {:?}",
                h.text()
            ));
        }
        if window_visible() {
            failures.push("INV-16: no candidate window is shown".to_string());
        }
        if !failures.is_empty() && h.scope_queries() == 0 {
            h.inconclusive(&format!(
                "TSF never asked the store for GUID_PROP_INPUTSCOPE, so the TIP could not see the Password scope; \
                 failures were: {failures:?}"
            ));
        }
        // Routing proof: back to an ordinary field, the next idle key is eaten (idle keys always re-read, SEC-01).
        h.set_scope(vec![IS_DEFAULT.0]);
        let k = h.press(VK_N, Route::TestThenDown);
        if !(k.test_eaten() && k.down_eaten()) {
            h.inconclusive(
                "after the scope went back to ordinary, TestKeyDown+KeyDown 'n' was not eaten, so the harness is \
                 not shown to work and the guard result above means nothing",
            );
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 5

/// INV-16, SEC-01 (fix note §6 test 5, guard; §3 R2): idle in an ordinary field, the application switches the scope
/// to Password and changes the selection, with no focus change. The next key is not eaten, with or without
/// TestKeyDown, and nothing composes. Green before the fix.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn inv16_sec01_idle_switch_to_password_without_focus_change() {
    on_sta(|| {
        let mut h = Host::new(
            "INV-16/SEC-01 (idle switch)",
            Options {
                text: "ab",
                scope: vec![IS_DEFAULT.0],
                ..Default::default()
            },
        );
        // Routing proof without side effects: TestKeyDown only (INV-02).
        if h.test_only(VK_N) != Ok(true) {
            h.inconclusive("TestKeyDown('n') in an ordinary idle field was not TRUE, so the harness is not working");
        }
        h.set_scope(vec![IS_PASSWORD.0]);
        h.foreign_change_or_inconclusive();
        let mut failures = Vec::new();
        let p = h.press(VK_N, Route::TestThenDown);
        if p.test_eaten() || p.down_eaten() {
            failures.push(format!(
                "INV-16, SEC-01: after a switch to Password without a focus change, TestKeyDown/KeyDown('n') are \
                 not eaten; got TestKeyDown {}, KeyDown {}",
                show_result(p.test.as_ref().unwrap_or(&Ok(false))),
                show_result(&p.down)
            ));
        }
        let q = h.press(VK_N, Route::DownOnly);
        if q.down_eaten() {
            failures.push(
                "INV-16, SEC-01: after a switch to Password, KeyDown('n') without TestKeyDown is not eaten".to_string(),
            );
        }
        if h.starts() != 0 {
            failures.push(format!("INV-16: no composition starts; got {} start(s)", h.starts()));
        }
        if h.text() != "ab" {
            failures.push(format!(
                "INV-16: the document is unchanged (\"ab\"), got {:?}",
                h.text()
            ));
        }
        if window_visible() {
            failures.push("INV-16: no candidate window is shown".to_string());
        }
        if !failures.is_empty() && h.scope_queries() == 0 {
            h.inconclusive(&format!(
                "TSF never asked the store for GUID_PROP_INPUTSCOPE, so the TIP could not see the Password scope; \
                 failures were: {failures:?}"
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 6

/// INV-16, C-59, C-62 (fix note §3 R2, R3, R4; D-4): composing `n`, the application switches the scope to Password
/// and changes the selection, with no focus change; then KeyDown('i'). The key is not eaten, nothing is committed,
/// the inline `n` stays, the window hides, and the engine is reset: back in an ordinary field, `h` starts a new
/// composition. Red before the fix on the reset part.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn inv16_c62_switch_to_password_while_composing_ends_the_composition() {
    on_sta(|| {
        let mut h = Host::new("INV-16/C-62 (switch while composing)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown_after_n = window_visible();
        h.set_scope(vec![IS_PASSWORD.0]);
        h.foreign_change_or_inconclusive();
        let mut failures = Vec::new();
        let i = h.press(VK_I, Route::DownOnly);
        if i.down_eaten() {
            failures.push(
                "INV-16, C-59 (R4): after a switch to Password during a composition, KeyDown('i') is not eaten"
                    .to_string(),
            );
        }
        if h.text() != "n" {
            failures.push(format!(
                "C-62 (R4): nothing is committed and the inline text stays: the document is \"n\", got {:?}",
                h.text()
            ));
        }
        if shown_after_n && window_visible() {
            failures.push(
                "INV-16, C-62 (R4): the candidate window, shown for `n`, is hidden once the Password scope is seen"
                    .to_string(),
            );
        }
        h.set_scope(vec![IS_DEFAULT.0]);
        h.foreign_change_or_inconclusive();
        let k = h.press(VK_H, Route::TestThenDown);
        if !(k.test_eaten() && k.down_eaten()) {
            failures.push(
                "C-59: back in an ordinary field, TestKeyDown+KeyDown('h') are eaten (the engine was reset, so this \
                 is an idle key)"
                    .to_string(),
            );
        }
        if h.starts() != 2 {
            failures.push(format!(
                "C-62 (R4): the engine was reset without learning, so `h` starts a new composition (2 starts in \
                 total); got {} start(s): the old composition went on",
                h.starts()
            ));
        }
        if h.text() != "nh" {
            failures.push(format!(
                "C-62 (R4): the old inline `n` stays and `h` composes after it: \"nh\", got {:?}",
                h.text()
            ));
        }
        if !failures.is_empty() && h.scope_queries() == 0 {
            h.inconclusive(&format!(
                "TSF never asked the store for GUID_PROP_INPUTSCOPE, so the TIP could not see the Password scope; \
                 failures were: {failures:?}"
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §6 test 7

/// E-26, C-61, C-93 (fix note §3 R3, R5; D-4): composing `n`, a foreign change makes the policy stale, and the
/// store refuses synchronous read sessions while KeyDown('i') runs. KeyDown re-reads the policy, the read is
/// refused, the key is not eaten and the engine resets: the next `h` starts a new composition. Red before the fix:
/// KeyDown does not re-read at all, and the engine keeps composing.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn e26_c61_refused_reread_while_composing_resets_the_engine() {
    on_sta(|| {
        let mut h = Host::new("E-26/C-61 (refused re-read)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        h.foreign_change_or_inconclusive();
        let before = h.refuse_sync_reads(true);
        let i = h.press(VK_I, Route::DownOnly);
        let after = h.refuse_sync_reads(false);
        let mut failures = Vec::new();
        if i.down_eaten() {
            failures.push(
                "E-26, C-93 (R5): with the scope read refused, KeyDown('i') is not eaten (fail closed)".to_string(),
            );
        }
        if after == before {
            failures.push(
                "C-59 (R3): KeyDown('i') with a stale policy re-reads it before deciding: the store saw no \
                 synchronous read request during KeyDown('i')"
                    .to_string(),
            );
        }
        if h.text() != "n" {
            failures.push(format!(
                "C-61 (R5): nothing is committed and the inline text stays: the document is \"n\", got {:?}",
                h.text()
            ));
        }
        let k = h.press(VK_H, Route::TestThenDown);
        if !(k.test_eaten() && k.down_eaten()) {
            failures.push(
                "C-59: once reads are granted again, TestKeyDown+KeyDown('h') are eaten (the next key reads again)"
                    .to_string(),
            );
        }
        if h.starts() != 2 {
            failures.push(format!(
                "E-26, C-61 (R5): the engine was reset, so `h` starts a new composition (2 starts in total); got {} \
                 start(s): the old composition went on",
                h.starts()
            ));
        }
        if h.text() != "nh" {
            failures.push(format!(
                "C-61 (R5): the old inline `n` stays and `h` composes after it: \"nh\", got {:?}",
                h.text()
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix note §10 (amendment) tests

/// After a TestKeyDown-only key that ended a composition: back in an ordinary field, `h` starts a new composition
/// after the inline `n` (the engine was reset, nothing committed).
fn expect_new_composition_after(h: &mut Host, failures: &mut Vec<String>, clause: &str) {
    h.set_scope(vec![IS_DEFAULT.0]);
    h.foreign_change_or_inconclusive();
    let k = h.press(VK_H, Route::TestThenDown);
    if !(k.test_eaten() && k.down_eaten()) {
        failures.push(format!(
            "C-59: the next keystroke follows the idle rule: TestKeyDown+KeyDown('h') are eaten ({clause})"
        ));
    }
    if h.starts() != 2 {
        failures.push(format!(
            "{clause}: the composition ended and the engine reset, so `h` starts a new composition (2 starts in \
             total); got {} start(s)",
            h.starts()
        ));
    }
    if h.text() != "nh" {
        failures.push(format!(
            "{clause}: the old inline `n` stays and `h` composes after it: \"nh\", got {:?}",
            h.text()
        ));
    }
}

/// INV-16, C-62 (fix note §10, test 6b; strict host: OnKeyDown only after a TRUE OnTestKeyDown): composing `n`, the
/// field turns into a Password field without a focus change; TestKeyDown('i') returns FALSE and ends the composition
/// without a commit, the inline `n` stays and the window hides. Red before the §10 fix.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn inv16_c62_password_while_composing_ends_it_at_testkeydown() {
    on_sta(|| {
        let mut h = Host::new("INV-16/C-62 (6b, at TestKeyDown)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown_after_n = window_visible();
        h.set_scope(vec![IS_PASSWORD.0]);
        h.foreign_change_or_inconclusive();
        let mut failures = Vec::new();
        let t = h.test_only(VK_I);
        if t != Ok(false) {
            failures.push(format!(
                "INV-16 (§10): TestKeyDown('i') after a switch to Password during a composition returns FALSE, got {}",
                show_result(&t)
            ));
        }
        if h.text() != "n" {
            failures.push(format!(
                "C-62 (§10): nothing is committed and the inline text stays: \"n\", got {:?}",
                h.text()
            ));
        }
        if shown_after_n && window_visible() {
            failures.push(
                "INV-16, C-62 (§10): the candidate window, shown for `n`, is hidden once TestKeyDown sees the Password \
                 scope"
                    .to_string(),
            );
        }
        if !failures.is_empty() && h.scope_queries() == 0 {
            h.inconclusive(&format!(
                "TSF never asked the store for GUID_PROP_INPUTSCOPE, so the TIP could not see the Password scope; \
                 failures were: {failures:?}"
            ));
        }
        expect_new_composition_after(&mut h, &mut failures, "C-62 (§10)");
        h.trace();
        h.verdict(&failures);
    });
}

/// E-26, C-61 (fix note §10, test 7b; strict host): composing `n`, a foreign change makes the policy stale and the
/// store refuses the synchronous read during TestKeyDown('i'). TestKeyDown returns FALSE, the engine resets and the
/// window hides; the next `h` starts a new composition. Red before the §10 fix.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn e26_c61_refused_reread_at_testkeydown_resets_the_engine() {
    on_sta(|| {
        let mut h = Host::new("E-26/C-61 (7b, at TestKeyDown)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown_after_n = window_visible();
        h.foreign_change_or_inconclusive();
        let before = h.refuse_sync_reads(true);
        let t = h.test_only(VK_I);
        let after = h.refuse_sync_reads(false);
        let mut failures = Vec::new();
        if t != Ok(false) {
            failures.push(format!(
                "E-26, C-93: with the scope read refused, TestKeyDown('i') returns FALSE, got {}",
                show_result(&t)
            ));
        }
        if after == before {
            failures.push(
                "C-58 (setup of 7b): TestKeyDown('i') with a stale policy re-reads it; the store saw no synchronous \
                 read request"
                    .to_string(),
            );
        }
        if h.text() != "n" {
            failures.push(format!(
                "C-61 (§10): nothing is committed and the inline text stays: \"n\", got {:?}",
                h.text()
            ));
        }
        if shown_after_n && window_visible() {
            failures.push("E-26, C-61 (§10): the candidate window is hidden once the read is refused".to_string());
        }
        expect_new_composition_after(&mut h, &mut failures, "E-26, C-61 (§10)");
        h.trace();
        h.verdict(&failures);
    });
}

/// C-59, R7 (fix note §10, test 8): composing `n`, a foreign change makes the policy stale; the read is refused
/// during TestKeyDown('i') and granted during the KeyDown('i') that follows for the same keystroke. That KeyDown is
/// not eaten and starts no composition; the next keystroke composes.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_r7_refused_at_test_granted_at_keydown_is_not_eaten() {
    on_sta(|| {
        let mut h = Host::new("C-59/R7 (8)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        h.foreign_change_or_inconclusive();
        h.refuse_sync_reads(true);
        let t = h.test_only(VK_I);
        h.refuse_sync_reads(false);
        let mut failures = Vec::new();
        if t != Ok(false) {
            failures.push(format!(
                "E-26, C-93: with the scope read refused, TestKeyDown('i') returns FALSE, got {}",
                show_result(&t)
            ));
        }
        let d = h.press(VK_I, Route::DownOnly);
        if d.down_eaten() {
            failures.push(
                "C-59, R7: the KeyDown('i') of the same keystroke, after TestKeyDown answered FALSE, is not eaten"
                    .to_string(),
            );
        }
        if h.starts() != 1 {
            failures.push(format!(
                "C-59, R7: that KeyDown('i') starts no composition; got {} start(s) in total (expected 1)",
                h.starts()
            ));
        }
        if h.text() != "n" {
            failures.push(format!(
                "C-59, R7, C-62: the document stays \"n\" after the refused keystroke, got {:?}",
                h.text()
            ));
        }
        let k = h.press(VK_H, Route::TestThenDown);
        if !(k.test_eaten() && k.down_eaten()) {
            failures.push("C-59, R7: the next keystroke composes: TestKeyDown+KeyDown('h') are eaten".to_string());
        }
        if h.starts() != 2 || h.text() != "nh" {
            failures.push(format!(
                "C-59, R7: `h` starts a new composition after the inline `n` (2 starts, \"nh\"); got {} start(s), \
                 {:?}",
                h.starts(),
                h.text()
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

/// C-59 guard (fix note §10, test 9): a TestKeyDown while composing under a fresh policy, with no KeyDown, answers
/// TRUE and has no effect on the composition: no composition event, the inline text and the window stay.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_fresh_testkeydown_has_no_composition_effect() {
    on_sta(|| {
        let mut h = Host::new("C-59 (9, fresh TestKeyDown)", Options::default());
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let events = h.events();
        let shown = window_visible();
        let mut failures = Vec::new();
        let t = h.test_only(VK_I);
        if t != Ok(true) {
            failures.push(format!(
                "C-59: TestKeyDown('i') while composing `n` returns TRUE (would_handle), got {}",
                show_result(&t)
            ));
        }
        if h.events() != events {
            failures.push(format!(
                "C-59 (§10): a fresh-policy TestKeyDown causes no composition event; start/update/end before {:?}, \
                 after {:?}",
                events,
                h.events()
            ));
        }
        if h.text() != "n" {
            failures.push(format!("C-59 (§10): the inline text stays \"n\", got {:?}", h.text()));
        }
        if window_visible() != shown {
            failures.push(format!(
                "C-59 (§10): the candidate window stays as it was (visible = {shown}), got visible = {}",
                window_visible()
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- focus changes and late notifications

/// Types `ni` on `route` in the focused document, then (with `commit`) Space. Every key is eaten, the word is one
/// new composition with the inline text `ni`, the candidate window shows, and Space commits 你 (synthetic lexicon).
fn compose_ni(h: &mut Host, route: Route, commit: bool, failures: &mut Vec<String>, label: &str) {
    let before = h.text();
    let starts = h.starts();
    let eaten = |p: &Press| match route {
        Route::TestThenDown => p.test_eaten() && p.down_eaten(),
        Route::DownOnly => p.down_eaten(),
    };
    for vk in [VK_N, VK_I] {
        let p = h.press(vk, route);
        if !eaten(&p) {
            failures.push(format!("C-59 ({label}, {route:?}): {} is eaten", key_name(vk)));
        }
    }
    if h.starts() != starts + 1 {
        failures.push(format!(
            "C-61 ({label}, {route:?}): `ni` is one new composition; starts went from {starts} to {}",
            h.starts()
        ));
    }
    if h.text() != format!("{before}ni") {
        failures.push(format!(
            "C-61 ({label}, {route:?}): the document shows {:?}, got {:?}",
            format!("{before}ni"),
            h.text()
        ));
    }
    if !window_visible() {
        failures.push(format!(
            "C-71 ({label}, {route:?}): the candidate window shows while composing `ni`"
        ));
    }
    if commit {
        let p = h.press(VK_SPACE, route);
        if !eaten(&p) {
            failures.push(format!("C-59 ({label}, {route:?}): Space is eaten (commit)"));
        }
        if h.text() != format!("{before}你") {
            failures.push(format!(
                "C-61 ({label}, {route:?}): Space commits 你: the document shows {:?}, got {:?}",
                format!("{before}你"),
                h.text()
            ));
        }
    }
}

/// An idle TestKeyDown (no side effect) must answer TRUE in an ordinary field, or the harness does not work.
fn require_idle_test_true(h: &mut Host) {
    if h.test_only(VK_N) != Ok(true) {
        h.inconclusive("TestKeyDown('n') in an ordinary idle field was not TRUE, so the harness is not working");
    }
}

/// C-59, C-61, C-62 (user report 2026-12-28: after a window switch full pinyin cannot be typed): two documents on
/// the thread. Document A: `ni` + Space; focus to B (with the key sink's OnSetFocus FALSE/TRUE of a window switch):
/// `ni` + Space; back to A: `ni` + Space; on both routes. Every key is eaten, one composition per word, the window
/// shows, the text is right. Before the fix (`af1177f`): red on the KeyDown-only route, because after OnSetFocus or
/// OnPushContext advised the TIP's edit sink, its own write for `n` marked the policy stale.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_c61_c62_two_documents_compose_after_each_focus_change() {
    on_sta(|| {
        let mut h = Host::new(
            "C-59/C-61/C-62 (two documents)",
            Options {
                extra_docs: 1,
                ..Default::default()
            },
        );
        require_idle_test_true(&mut h);
        let mut failures = Vec::new();
        for route in [Route::TestThenDown, Route::DownOnly] {
            compose_ni(&mut h, route, true, &mut failures, "document A");
            h.switch_to(1, true);
            compose_ni(&mut h, route, true, &mut failures, "document B after the switch");
            h.switch_to(0, true);
            compose_ni(&mut h, route, true, &mut failures, "document A after switching back");
        }
        h.trace();
        h.verdict(&failures);
    });
}

/// C-62, C-59 (user report): composing `ni` in A, the focus moves to B. The composition is dropped as C-62 says: the
/// inline `ni` stays in A and the window hides (nothing is learned; the harness's secure mode has no broker, so
/// learning is not observable here). Then `ni` composes normally in B and, back in A, again. Before the fix: red on
/// the KeyDown-only words (own write marks the policy stale); the C-62 part was already green.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c62_c59_focus_change_while_composing_then_compose_in_the_new_document() {
    on_sta(|| {
        let mut h = Host::new(
            "C-62/C-59 (focus change while composing)",
            Options {
                extra_docs: 1,
                ..Default::default()
            },
        );
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let mut failures = Vec::new();
        let i = h.press(VK_I, Route::TestThenDown);
        if !(i.test_eaten() && i.down_eaten()) {
            failures.push("C-59 (document A): 'i' is eaten".to_string());
        }
        let shown = window_visible();
        h.switch_to(1, true);
        if h.text_of(0) != "ni" {
            failures.push(format!(
                "C-62: after the focus moves, the inline text stays in document A: \"ni\", got {:?}",
                h.text_of(0)
            ));
        }
        if shown && window_visible() {
            failures.push("C-62: the candidate window hides when the focus moves".to_string());
        }
        compose_ni(&mut h, Route::DownOnly, true, &mut failures, "document B");
        compose_ni(&mut h, Route::TestThenDown, true, &mut failures, "document B");
        h.switch_to(0, true);
        compose_ni(&mut h, Route::DownOnly, true, &mut failures, "document A again");
        h.trace();
        h.verdict(&failures);
    });
}

/// C-58, C-59 (the user's sequence): the TIP is activated while a document already has focus, so no focus event
/// reaches it. `ni` composes on both routes; then a window switch away and back, and `ni` composes again on both
/// routes. Before the fix: green before the switch (`activate` advises no edit sink, so nothing marked the policy
/// stale) and red after it on the KeyDown-only route (the switch's OnSetFocus advised the edit sink).
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c58_c59_tip_activated_in_a_focused_document_composes_before_and_after_a_switch() {
    on_sta(|| {
        let mut h = Host::new(
            "C-58/C-59 (activated in a focused document)",
            Options {
                extra_docs: 1,
                activate_after_focus: true,
                ..Default::default()
            },
        );
        require_idle_test_true(&mut h);
        let mut failures = Vec::new();
        compose_ni(
            &mut h,
            Route::TestThenDown,
            true,
            &mut failures,
            "before any focus change",
        );
        compose_ni(&mut h, Route::DownOnly, true, &mut failures, "before any focus change");
        h.switch_to(1, true);
        h.switch_to(0, true);
        compose_ni(
            &mut h,
            Route::TestThenDown,
            true,
            &mut failures,
            "after a switch away and back",
        );
        compose_ni(
            &mut h,
            Route::DownOnly,
            true,
            &mut failures,
            "after a switch away and back",
        );
        h.trace();
        h.verdict(&failures);
    });
}

/// C-59, C-61, C-71: after the TIP's write for `n`, the application reports `OnLayoutChange(TS_LC_CHANGE)` and its
/// own late `OnSelectionChange`, before the next key and again between TestKeyDown and KeyDown. `i` is still eaten,
/// `ni` stays one composition and the window stays visible; on both routes. Before the fix: red on both routes (the
/// late selection change is a foreign session, and KeyDown while composing did not re-read the stale policy).
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c59_c61_late_layout_and_selection_notifications_keep_composing() {
    on_sta(|| {
        let mut h = Host::new("C-59/C-61 (late host notifications)", Options::default());
        require_idle_test_true(&mut h);
        let mut failures = Vec::new();
        for route in [Route::TestThenDown, Route::DownOnly] {
            let before = h.text();
            let starts = h.starts();
            let n = h.press(VK_N, route);
            if !n.down_eaten() {
                failures.push(format!("C-59 ({route:?}): 'n' is eaten"));
            }
            h.app_layout_and_selection();
            if route == Route::TestThenDown {
                let t = h.test_only(VK_I);
                if t != Ok(true) {
                    failures.push(format!("C-59: TestKeyDown('i') returns TRUE, got {}", show_result(&t)));
                }
                h.app_layout_and_selection();
            }
            let i = h.press(VK_I, Route::DownOnly);
            if !i.down_eaten() {
                failures.push(format!(
                    "C-59 ({route:?}): KeyDown('i') after the host's late layout and selection notifications is eaten"
                ));
            }
            if h.starts() != starts + 1 || h.text() != format!("{before}ni") {
                failures.push(format!(
                    "C-61 ({route:?}): `ni` is one composition ({:?}, 1 new start); got {:?}, {} new start(s)",
                    format!("{before}ni"),
                    h.text(),
                    h.starts() - starts
                ));
            }
            if !window_visible() {
                failures.push(format!("C-71 ({route:?}): the candidate window stays visible"));
            }
            let sp = h.press(VK_SPACE, route);
            if !sp.down_eaten() || h.text() != format!("{before}你") {
                failures.push(format!(
                    "C-61 ({route:?}): Space commits 你: got eaten={} text {:?}",
                    sp.down_eaten(),
                    h.text()
                ));
            }
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- revision 5: C-66 data loading

/// Commits `input` + Space, then `input`, Ctrl+Shift+F (while composing, C-60) and Space. Returns the two committed
/// texts. The first one is in the script the user's `state.toml` gives (the harness never writes it).
fn commit_in_both_scripts(h: &mut Host, input: &str, failures: &mut Vec<String>, clause: &str) -> (String, String) {
    let before = h.text();
    if !h.type_str(&format!("{input} ")) {
        failures.push(format!(
            "C-59 (setup of {clause}): typing {input:?} + Space is eaten key by key"
        ));
    }
    let first = h.text();
    let first_add = first.strip_prefix(before.as_str()).unwrap_or(&first).to_string();
    if !h.type_str(input) {
        failures.push(format!(
            "C-59 (setup of {clause}): typing {input:?} after the commit is eaten key by key"
        ));
    }
    let r = h.ctrl_shift_f();
    if r != Ok(true) {
        failures.push(format!(
            "C-60 (setup of {clause}): Ctrl+Shift+F while composing is eaten; OnPreservedKey gave {}. If no preserved \
             key is listed in the setup log, check that the user's config.toml does not set traditional_hotkey = false",
            show_result(&r)
        ));
    }
    let space = h.press(VK_SPACE, Route::TestThenDown);
    if !(space.test_eaten() && space.down_eaten()) {
        failures.push(format!("C-59 (setup of {clause}): Space after the toggle commits"));
    }
    let second = h.text();
    let second_add = second.strip_prefix(first.as_str()).unwrap_or(&second).to_string();
    let idle = h.ctrl_shift_f();
    if idle != Ok(true) {
        failures.push(format!(
            "C-60 (setup of {clause}): Ctrl+Shift+F when idle restores the script"
        ));
    }
    (first_add, second_add)
}

/// C-66, C-94, C-18 (revision 5): with a Traditional-source lexicon and both converters in `data\`, the TIP loads
/// `t2s.rpyconv`: one script commits 发展 / 学习 and the other 發展 / 學習. Red before the 0.1.2 work: the TIP does
/// not load `t2s.rpyconv`, so both scripts show the Traditional source.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c66_c94_tip_loads_t2s_and_shows_simplified() {
    on_sta(|| {
        let mut h = Host::new(
            "C-66/C-94 (t2s loaded)",
            Options {
                data: DataSet::Traditional,
                ..Default::default()
            },
        );
        let f = h.press(VK_F, Route::TestThenDown);
        require_routed(&h, &f, "TestKeyDown+KeyDown 'f'");
        let mut failures = Vec::new();
        if !h.type_str("azhan ") {
            failures.push("C-59 (setup of C-66): typing \"azhan\" + Space is eaten key by key".to_string());
        }
        let first = h.text();
        let mut got = vec![first.clone()];
        let (a, b) = commit_in_both_scripts(&mut h, "fazhan", &mut failures, "C-66");
        got.extend([a.clone(), b.clone()]);
        let (c, d) = commit_in_both_scripts(&mut h, "xuexi", &mut failures, "C-66");
        got.extend([c.clone(), d.clone()]);
        let pair_ok = |x: &str, y: &str, simp: &str, trad: &str| {
            (x.contains(simp) && y.contains(trad)) || (x.contains(trad) && y.contains(simp))
        };
        if !pair_ok(&a, &b, "发展", "發展") {
            failures.push(format!(
                "C-66/C-94: with t2s.rpyconv (id t2s) in data\\, Simplified shows 发展 and Traditional 發展 for the \
                 Traditional source 發展; the two scripts committed {a:?} and {b:?}"
            ));
        }
        if !pair_ok(&c, &d, "学习", "學習") {
            failures.push(format!(
                "C-66/C-94: Simplified shows 学习 and Traditional 學習 for the source 學習; committed {c:?} and {d:?}"
            ));
        }
        h.record(format!("commits: {got:?}"));
        h.trace();
        h.verdict(&failures);
    });
}

/// C-66, C-18, E-04 (revision 5): a converter whose `meta().id` is not the one the TIP needs is treated as E-04, and
/// only the script that needs it is affected: it shows source text. Here both files carry the other direction's id,
/// so both scripts show the source text: 发展 stays 发展 and 學習 stays 學習. Red before the 0.1.2 work: the TIP uses
/// `s2t.rpyconv` whatever its id, so Traditional shows 發展.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c66_c18_converter_with_the_wrong_id_shows_source_text() {
    on_sta(|| {
        let mut h = Host::new(
            "C-66/C-18 (wrong converter ids)",
            Options {
                data: DataSet::WrongIds,
                ..Default::default()
            },
        );
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let mut failures = Vec::new();
        if !h.type_str("i ") {
            failures.push("C-59 (setup of C-66): typing \"ni\" + Space is eaten key by key".to_string());
        }
        let (a, b) = commit_in_both_scripts(&mut h, "fazhan", &mut failures, "C-66");
        let (c, d) = commit_in_both_scripts(&mut h, "xuexi", &mut failures, "C-66");
        for (x, want) in [(&a, "发展"), (&b, "发展"), (&c, "學習"), (&d, "學習")] {
            if x != want {
                failures.push(format!(
                    "C-66/C-18/E-04: with s2t.rpyconv (id t2s) and t2s.rpyconv (id s2t), each converter is rejected \
                     and both scripts show the source text {want}; committed {x:?} (all: {a:?}, {b:?}, {c:?}, {d:?})"
                ));
            }
        }
        h.trace();
        h.verdict(&failures);
    });
}

// ----------------------------------------------------------------------------- fix 0007: context sinks and focus
//
// fix_notes/0007-c58-context-sinks-and-focus.md §6 (Fix path step 2, Reviewer). Covers C-58, C-61, C-62, C-72 and
// INV-16 for two defects in `service.rs`: (A) the focused context's text-edit and layout sinks are not advised when
// the TIP is activated in a document that already has focus; (B) `OnPushContext` and `OnPopContext` act on the current
// composition and move the sinks even when the context belongs to a document without focus.
//
// The harness adds, for these tests only:
// - its own `ITfThreadMgrEventSink` on the real thread manager and its own `ITfTextLayoutSink` on every context
//   (`Host::watch_events`), so it can tell whether TSF delivered a push, a pop or a layout change at all;
// - `Host::push_context` / `Host::pop_context`: a new context (with its own store) pushed on, or the top context
//   popped from, a document's stack through the real `ITfDocumentMgr::Push` / `Pop(0)`;
// - `Host::move_text_and_report_layout`: the store shifts every `GetTextExt` rectangle and reports
//   `ITextStoreACPSink::OnLayoutChange(TS_LC_CHANGE)`, as a host does when it scrolls;
// - `window_rect`: the candidate window's screen rectangle.
//
// A setup step that fails, or an event TSF did not deliver to the harness's own sinks, fails the test with
// INCONCLUSIVE (harness, not a product result). It never passes. Fix 0006 R1 (the TIP's own writes do not mark the
// policy stale) stays guarded by `c58_c59_tip_activated_in_a_focused_document_composes_before_and_after_a_switch`:
// once R1 of this fix advises the edit sink at activation, its KeyDown-only words before any focus change fail if
// the TIP's own writes mark the policy stale.

/// What the harness's own thread-manager event sink and layout sinks saw.
#[derive(Default)]
struct EventState {
    pushes: u32,
    pops: u32,
    focus_changes: u32,
    layouts: u32,
    log: Vec<String>,
}

#[implement(ITfThreadMgrEventSink, ITfTextLayoutSink)]
struct EventWatch {
    owner: u32,
    st: Rc<RefCell<EventState>>,
}

// SAFETY: as for `Store`: created on the test's STA thread; every method checks the thread before touching the `Rc`.
unsafe impl Send for EventWatch {}
// SAFETY: as above.
unsafe impl Sync for EventWatch {}

impl EventWatch_Impl {
    fn note(&self, f: impl FnOnce(&mut EventState) -> String) -> windows::core::Result<()> {
        if !on_owner_thread(self.owner) {
            return Err(RPC_E_WRONG_THREAD.into());
        }
        if let Ok(mut s) = self.st.try_borrow_mut() {
            let line = f(&mut s);
            if s.log.len() < 500 {
                s.log.push(line);
            }
        }
        Ok(())
    }
}

impl ITfThreadMgrEventSink_Impl for EventWatch_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnSetFocus(&self, _focus: Ref<ITfDocumentMgr>, _prev: Ref<ITfDocumentMgr>) -> windows::core::Result<()> {
        self.note(|s| {
            s.focus_changes += 1;
            format!("harness thread sink: OnSetFocus #{}", s.focus_changes)
        })
    }

    fn OnPushContext(&self, _pic: Ref<ITfContext>) -> windows::core::Result<()> {
        self.note(|s| {
            s.pushes += 1;
            format!("harness thread sink: OnPushContext #{}", s.pushes)
        })
    }

    fn OnPopContext(&self, _pic: Ref<ITfContext>) -> windows::core::Result<()> {
        self.note(|s| {
            s.pops += 1;
            format!("harness thread sink: OnPopContext #{}", s.pops)
        })
    }
}

impl ITfTextLayoutSink_Impl for EventWatch_Impl {
    fn OnLayoutChange(
        &self,
        _pic: Ref<ITfContext>,
        lcode: TfLayoutCode,
        _pview: Ref<ITfContextView>,
    ) -> windows::core::Result<()> {
        self.note(|s| {
            s.layouts += 1;
            format!("harness layout sink: OnLayoutChange #{} (code {})", s.layouts, lcode.0)
        })
    }
}

/// A context the harness pushed on a document's stack (`Host::push_context`), with its own store.
struct Pushed {
    ctx: ITfContext,
    st: Rc<RefCell<StoreState>>,
    _store: ITextStoreACP,
}

/// The visible candidate window's screen rectangle, if one is shown on this thread.
fn window_rect() -> Option<RECT> {
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: enumerates this thread's windows into `all`.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(collect),
            LPARAM(&mut all as *mut Vec<HWND> as isize),
        );
    }
    all.into_iter().find_map(|h| {
        let mut buf = [0u16; 256];
        // SAFETY: valid buffer; `h` was just enumerated.
        let n = unsafe { GetClassNameW(h, &mut buf) };
        // SAFETY: as above.
        let visible = unsafe { IsWindowVisible(h) }.as_bool();
        if String::from_utf16_lossy(&buf[..n.max(0) as usize]) != WINDOW_CLASS || !visible {
            return None;
        }
        let mut r = RECT::default();
        // SAFETY: valid out buffer; `h` is a window of this thread.
        unsafe { GetWindowRect(h, &mut r) }.ok().map(|()| r)
    })
}

fn rect_text(r: &RECT) -> String {
    format!("({},{})-({},{})", r.left, r.top, r.right, r.bottom)
}

/// How far the application moves its text in `move_text_and_report_layout` (screen pixels).
const TEXT_MOVE: (i32, i32) = (160, 120);

impl Host {
    /// Advises the harness's own thread-manager event sink and a layout sink on every document's context. Any
    /// failure is INCONCLUSIVE.
    fn watch_events(&mut self) {
        let sink: IUnknown = EventWatch {
            owner: self.owner,
            st: self.events.clone(),
        }
        .into();
        let thread_sink: ITfThreadMgrEventSink = sink
            .cast()
            .unwrap_or_else(|e| self.inconclusive(&format!("EventWatch -> ITfThreadMgrEventSink: {e}")));
        let src: ITfSource = self
            .tm
            .cast()
            .unwrap_or_else(|e| self.inconclusive(&format!("ITfThreadMgr -> ITfSource: {e}")));
        // SAFETY: advises the harness's sink on the real thread manager; undone in Drop.
        match unsafe { src.AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink) } {
            Ok(c) => self.event_cookies.push((src, c)),
            Err(e) => self.inconclusive(&format!(
                "the harness could not advise its own ITfThreadMgrEventSink: {e}"
            )),
        }
        self.event_sink = Some(sink);
        let ctxs: Vec<ITfContext> = self.docs.iter().map(|d| d.ctx.clone()).collect();
        for ctx in ctxs {
            self.watch_layout(&ctx);
        }
        self.record("harness: own ITfThreadMgrEventSink and ITfTextLayoutSink advised (fix 0007)".to_string());
    }

    fn watch_layout(&mut self, ctx: &ITfContext) {
        let Some(sink) = self.event_sink.clone() else {
            return;
        };
        let layout: ITfTextLayoutSink = sink
            .cast()
            .unwrap_or_else(|e| self.inconclusive(&format!("EventWatch -> ITfTextLayoutSink: {e}")));
        let src: ITfSource = ctx
            .cast()
            .unwrap_or_else(|e| self.inconclusive(&format!("context -> ITfSource: {e}")));
        // SAFETY: advises the harness's layout sink on a context of this thread; undone in Drop.
        match unsafe { src.AdviseSink(&ITfTextLayoutSink::IID, &layout) } {
            Ok(c) => self.event_cookies.push((src, c)),
            Err(e) => self.inconclusive(&format!(
                "the harness could not advise its own ITfTextLayoutSink on a context: {e}"
            )),
        }
    }

    /// Pushes a new context, over a store of its own with the given scope, on document `doc`'s stack. Returns its
    /// index in `pushed`. INCONCLUSIVE when the push fails or TSF reported no OnPushContext to the harness.
    fn push_context(&mut self, doc: usize, scope: Vec<i32>) -> usize {
        let st = Rc::new(RefCell::new(StoreState {
            scope,
            ..Default::default()
        }));
        let store: ITextStoreACP = Store {
            owner: self.owner,
            st: st.clone(),
        }
        .into();
        let unk: IUnknown = store
            .cast()
            .unwrap_or_else(|e| self.inconclusive(&format!("store -> IUnknown: {e}")));
        let mut ctx: Option<ITfContext> = None;
        let mut ec = 0u32;
        // SAFETY: valid out pointers; the store lives as long as the host.
        if let Err(e) = unsafe {
            self.docs[doc]
                .dim
                .CreateContext(self.app_tid, 0, &unk, &mut ctx, &mut ec)
        } {
            self.inconclusive(&format!("ITfDocumentMgr::CreateContext (document {doc}): {e}"));
        }
        let Some(ctx) = ctx else {
            self.inconclusive("CreateContext returned no context");
        };
        self.watch_layout(&ctx);
        let before = self.events.borrow().pushes;
        // SAFETY: pushes the new context on a document of this thread manager; popped in Drop (TF_POPF_ALL).
        let r = unsafe { self.docs[doc].dim.Push(&ctx) }.map_err(|e| hr_text(e.code()));
        pump();
        let seen = self.events.borrow().pushes - before;
        let k = self.pushed.len();
        self.record(format!(
            "ITfDocumentMgr::Push(new context #{k} on document {doc}{}): {r:?}; OnPushContext seen by the harness: \
             {seen}",
            if doc == self.cur {
                ", the focused one"
            } else {
                ", no focus"
            }
        ));
        if r.is_err() {
            self.inconclusive("ITfDocumentMgr::Push of a second context failed");
        }
        if seen == 0 {
            self.inconclusive(
                "TSF reported no OnPushContext to the harness's own ITfThreadMgrEventSink, so the push cannot reach \
                 the TIP either (fix note 0007 §6)",
            );
        }
        if st.borrow().sink.is_none() {
            self.inconclusive("TSF never advised ITextStoreACPSink on the pushed context's store");
        }
        self.pushed.push(Pushed { ctx, st, _store: store });
        k
    }

    /// Pops the top context of document `doc` (`Pop(0)`). INCONCLUSIVE when the pop fails or TSF reported no
    /// OnPopContext to the harness.
    fn pop_context(&mut self, doc: usize) {
        let before = self.events.borrow().pops;
        // SAFETY: pops the top context of a document of this thread manager.
        let r = unsafe { self.docs[doc].dim.Pop(0) }.map_err(|e| hr_text(e.code()));
        pump();
        let seen = self.events.borrow().pops - before;
        self.record(format!(
            "ITfDocumentMgr::Pop(0) (top context of document {doc}{}): {r:?}; OnPopContext seen by the harness: {seen}",
            if doc == self.cur {
                ", the focused one"
            } else {
                ", no focus"
            }
        ));
        if r.is_err() {
            self.inconclusive("ITfDocumentMgr::Pop(0) failed");
        }
        if seen == 0 {
            self.inconclusive(
                "TSF reported no OnPopContext to the harness's own ITfThreadMgrEventSink, so the pop cannot reach the \
                 TIP either (fix note 0007 §6)",
            );
        }
    }

    /// From now on the keys go to pushed context `k`, and `text()` and the composition counts are its store's.
    fn use_pushed(&mut self, k: usize) {
        self.st = self.pushed[k].st.clone();
        self.keys.ctx = self.pushed[k].ctx.clone();
        self.log_mark = self.st.borrow().log.len();
        self.record(format!(
            "harness: keys now go to pushed context #{k} (the top of the focused document)"
        ));
    }

    /// The application moves its text by `TEXT_MOVE` (every `GetTextExt` rectangle shifts) and reports
    /// `OnLayoutChange(TS_LC_CHANGE)` outside any lock. Returns how many OnLayoutChange the harness's own layout
    /// sinks received.
    fn move_text_and_report_layout(&mut self) -> u32 {
        let before = self.events.borrow().layouts;
        let sink = {
            let mut s = self.st.borrow_mut();
            s.ext_shift = (s.ext_shift.0 + TEXT_MOVE.0, s.ext_shift.1 + TEXT_MOVE.1);
            s.sink.clone()
        };
        let r = match sink {
            // SAFETY: TSF's sink; called outside any lock, with no store borrow held.
            Some(k) => unsafe { k.OnLayoutChange(TS_LC_CHANGE, 1) }.map_err(|e| hr_text(e.code())),
            None => Err("no store sink".to_string()),
        };
        pump();
        let seen = self.events.borrow().layouts - before;
        self.record(format!(
            "application moves its text by {TEXT_MOVE:?} and reports OnLayoutChange(TS_LC_CHANGE): {r:?}; \
             OnLayoutChange seen by the harness's layout sink: {seen}"
        ));
        seen
    }

    /// C-72: while composing, the window follows the text when the application reports a layout change. A failure
    /// is recorded; INCONCLUSIVE when TSF delivered the layout change to no sink of the harness.
    fn expect_window_follows_layout(&mut self, failures: &mut Vec<String>, clause: &str) {
        let Some(before) = window_rect() else {
            failures.push(format!(
                "{clause}: the candidate window shows while composing, before the layout change (C-71)"
            ));
            return;
        };
        if self.move_text_and_report_layout() == 0 {
            self.inconclusive(
                "TSF delivered the application's OnLayoutChange to none of the harness's own ITfTextLayoutSinks, so \
                 it cannot reach the TIP either (fix note 0007 §6)",
            );
        }
        match window_rect() {
            None => failures.push(format!(
                "{clause}: the candidate window stays visible after the layout change (it was at {})",
                rect_text(&before)
            )),
            Some(after) if (after.left, after.top) == (before.left, before.top) => failures.push(format!(
                "{clause}: the window moves on every layout change: the text moved by {TEXT_MOVE:?}, the window \
                 stayed at {} (the TIP received no OnLayoutChange on the focused context)",
                rect_text(&before)
            )),
            Some(_) => {}
        }
    }
}

/// `i` then Space after `n`: both eaten, `你` committed in the current document, still one composition in total.
fn finish_ni(h: &mut Host, failures: &mut Vec<String>, clause: &str) {
    let i = h.press(VK_I, Route::TestThenDown);
    if !(i.test_eaten() && i.down_eaten()) {
        failures.push(format!(
            "{clause}: TestKeyDown+KeyDown('i') are eaten (the composition goes on)"
        ));
    }
    let sp = h.press(VK_SPACE, Route::TestThenDown);
    if !sp.down_eaten() {
        failures.push(format!("{clause}: Space is eaten (commit)"));
    }
    if h.text() != "你" {
        failures.push(format!(
            "{clause}: `n`, the event, `i` and Space commit 你 in the focused document; it shows {:?}",
            h.text()
        ));
    }
    if h.starts() != 1 {
        failures.push(format!(
            "{clause}: `ni` stays one composition (1 start); got {} start(s): the composition was dropped and \
             restarted",
            h.starts()
        ));
    }
}

/// Fix 0007 §6 test 1 (A1). C-58, C-72 (R1): the TIP is activated while a document already has focus, so no focus
/// event reaches it. Composing `ni`, the application scrolls (its text moves) and reports a layout change: the
/// candidate window moves. Red before the fix: `activate` advises no layout sink, so the window stays where it was.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c58_c72_fix0007_a1_activated_in_a_focused_document_window_follows_layout() {
    on_sta(|| {
        let mut h = Host::new(
            "C-58/C-72 (fix 0007 A1: activated in a focused document, layout change)",
            Options {
                activate_after_focus: true,
                ..Default::default()
            },
        );
        h.watch_events();
        require_idle_test_true(&mut h);
        let mut failures = Vec::new();
        compose_ni(
            &mut h,
            Route::TestThenDown,
            false,
            &mut failures,
            "activated in a focused document",
        );
        h.expect_window_follows_layout(&mut failures, "C-58 (R1), C-72");
        h.trace();
        h.verdict(&failures);
    });
}

/// Fix 0007 §6 test 2 (A2). C-58, INV-16 (R1): activated in a focused document, composing `n`, the field becomes a
/// Password field and the application reports the change (a foreign selection change). `i` is not eaten, nothing is
/// committed (the inline `n` stays), and the window hides. Red before the fix: without the edit sink no OnEndEdit
/// reaches the TIP, the policy is not stale, and `i` is eaten.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn inv16_c58_fix0007_a2_activated_in_a_focused_document_switch_to_password() {
    on_sta(|| {
        let mut h = Host::new(
            "INV-16/C-58 (fix 0007 A2: activated in a focused document, switch to Password)",
            Options {
                activate_after_focus: true,
                ..Default::default()
            },
        );
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown_after_n = window_visible();
        h.set_scope(vec![IS_PASSWORD.0]);
        h.foreign_change_or_inconclusive();
        let mut failures = Vec::new();
        if !shown_after_n {
            failures.push("C-71: the candidate window shows for `n` before the switch".to_string());
        }
        let i = h.press(VK_I, Route::TestThenDown);
        if i.test_eaten() || i.down_eaten() {
            failures.push(format!(
                "INV-16, C-58 (R1): after a switch to Password while composing, 'i' is not eaten (TestKeyDown {}, \
                 KeyDown {}): the TIP got no OnEndEdit because activation advised no edit sink",
                i.test.as_ref().map_or("not sent".to_string(), show_result),
                show_result(&i.down)
            ));
        }
        if h.text() != "n" {
            failures.push(format!(
                "C-62: nothing is committed and the inline text stays: the document is \"n\", got {:?}",
                h.text()
            ));
        }
        if shown_after_n && window_visible() {
            failures.push("INV-16: the candidate window hides once the Password scope is seen".to_string());
        }
        if !failures.is_empty() && h.scope_queries() == 0 {
            h.inconclusive(&format!(
                "TSF never asked the store for GUID_PROP_INPUTSCOPE, so the TIP could not see the Password scope; \
                 failures were: {failures:?}"
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

/// Fix 0007 §6 test 3 (B1). C-61, C-62 (R3): composing `n` in document A, a context is pushed on document B, which
/// has no focus. The composition goes on (the window stays), and `i` then Space commit 你 in A as one composition.
/// Red before the fix: `OnPushContext` always calls `focus_lost`, which drops the composition.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c61_c62_fix0007_b1_push_on_a_document_without_focus_keeps_the_composition() {
    on_sta(|| {
        let mut h = Host::new(
            "C-61/C-62 (fix 0007 B1: push on a document without focus)",
            Options {
                extra_docs: 1,
                ..Default::default()
            },
        );
        h.watch_events();
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown = window_visible();
        h.push_context(1, vec![IS_DEFAULT.0]);
        let mut failures = Vec::new();
        if shown && !window_visible() {
            failures.push(
                "C-61 (R3): a push on a document without focus leaves the candidate window as it is; it was hidden"
                    .to_string(),
            );
        }
        finish_ni(&mut h, &mut failures, "C-61, C-62 (R3)");
        h.trace();
        h.verdict(&failures);
    });
}

/// Fix 0007 §6 test 4 (B2). C-58, C-72 (R2, R3): a context is pushed on document B, which has no focus, while A is
/// idle. Then `ni` composes in A, and a layout change in A moves the window. Red before the fix: `OnPushContext`
/// moved the TIP's layout sink to B's new context, so A's layout change does not reach it.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c58_c72_fix0007_b2_push_on_a_document_without_focus_keeps_the_sinks() {
    on_sta(|| {
        let mut h = Host::new(
            "C-58/C-72 (fix 0007 B2: sinks stay on the focused document after a push elsewhere)",
            Options {
                extra_docs: 1,
                ..Default::default()
            },
        );
        h.watch_events();
        require_idle_test_true(&mut h);
        h.push_context(1, vec![IS_DEFAULT.0]);
        let mut failures = Vec::new();
        compose_ni(
            &mut h,
            Route::TestThenDown,
            false,
            &mut failures,
            "document A after a push on B",
        );
        h.expect_window_follows_layout(&mut failures, "C-58 (R2, R3), C-72");
        h.trace();
        h.verdict(&failures);
    });
}

/// Fix 0007 §6 test 5, first part (B3, D-2 = yes). C-58, C-72 (R2, R4): a context is pushed on the focused document
/// and popped again, while idle. `ni` then composes, the window follows a layout change, and Space commits 你. Red
/// before the fix: `OnPopContext` removed the sinks and nothing advised them on the context now on top.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c58_c72_fix0007_b3_push_and_pop_on_the_focused_document_then_layout() {
    on_sta(|| {
        let mut h = Host::new(
            "C-58/C-72 (fix 0007 B3: push and pop on the focused document)",
            Options::default(),
        );
        h.watch_events();
        require_idle_test_true(&mut h);
        h.push_context(0, vec![IS_DEFAULT.0]);
        h.pop_context(0);
        let mut failures = Vec::new();
        compose_ni(
            &mut h,
            Route::TestThenDown,
            false,
            &mut failures,
            "after a push and pop on the focused document",
        );
        h.expect_window_follows_layout(&mut failures, "C-58 (R2, R4), C-72");
        let sp = h.press(VK_SPACE, Route::TestThenDown);
        if !sp.down_eaten() || h.text() != "你" {
            failures.push(format!(
                "C-61: Space commits 你 after the layout change: eaten={} text {:?}",
                sp.down_eaten(),
                h.text()
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}

/// Fix 0007 §6 test 5, second part (B3, D-2 = yes). C-61, C-62 (R3): document B holds a second context, pushed while
/// idle. Composing `n` in A, B's top context is popped. The composition goes on (the window stays), and `i` then
/// Space commit 你 in A as one composition. Red before the fix: `OnPopContext` always calls `focus_lost`.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c61_c62_fix0007_b3_pop_on_a_document_without_focus_keeps_the_composition() {
    on_sta(|| {
        let mut h = Host::new(
            "C-61/C-62 (fix 0007 B3: pop on a document without focus)",
            Options {
                extra_docs: 1,
                ..Default::default()
            },
        );
        h.watch_events();
        require_idle_test_true(&mut h);
        h.push_context(1, vec![IS_DEFAULT.0]);
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown = window_visible();
        h.pop_context(1);
        let mut failures = Vec::new();
        if shown && !window_visible() {
            failures.push(
                "C-61 (R3): a pop on a document without focus leaves the candidate window as it is; it was hidden"
                    .to_string(),
            );
        }
        finish_ni(&mut h, &mut failures, "C-61, C-62 (R3)");
        h.trace();
        h.verdict(&failures);
    });
}

/// Fix 0007 §6 test 6 (guard, expected green before and after the fix). C-62 (R4): composing `n`, a context is
/// pushed on the focused document. That is a context change: the composition ends without a commit (the inline `n`
/// stays in the old context's text) and the window hides. Then `ni` + Space compose and commit 你 in the pushed
/// context, which is now on top.
#[test]
#[ignore = "CI (windows-2025, seam step): needs an interactive desktop with TSF; run with --ignored"]
fn c62_fix0007_guard_push_on_the_focused_document_ends_the_composition() {
    on_sta(|| {
        let mut h = Host::new(
            "C-62 (fix 0007 guard: push on the focused document while composing)",
            Options::default(),
        );
        h.watch_events();
        let n = h.press(VK_N, Route::TestThenDown);
        require_routed(&h, &n, "TestKeyDown+KeyDown 'n'");
        let shown = window_visible();
        let k = h.push_context(0, vec![IS_DEFAULT.0]);
        let mut failures = Vec::new();
        if h.text_of(0) != "n" {
            failures.push(format!(
                "C-62 (R4): nothing is committed and the inline text stays in the old context: \"n\", got {:?}",
                h.text_of(0)
            ));
        }
        if shown && window_visible() {
            failures
                .push("C-62 (R4): the candidate window hides when the focused document's context changes".to_string());
        }
        h.use_pushed(k);
        compose_ni(&mut h, Route::TestThenDown, true, &mut failures, "the pushed context");
        if h.text_of(0) != "n" {
            failures.push(format!(
                "C-62: composing in the pushed context leaves the old context's text alone: \"n\", got {:?}",
                h.text_of(0)
            ));
        }
        h.trace();
        h.verdict(&failures);
    });
}
