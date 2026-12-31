//! The TSF text service (C-58 to C-69). One `TextService` is one activation of the IME in one thread. Its
//! sinks hold only weak references to the shared `Core`, so nothing forms a reference cycle, and every COM
//! method runs inside `catch_unwind` (C-68). A caught panic poisons the instance: it resets, hides its window,
//! and passes every key through until it is deactivated (E-24).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use rpy_core::ipc::{LearnRecordWire, Request};
use rpy_core::win::{ProcessIdentity, own_identity};
use rpy_core::{
    BrokerAccess, CaretSource, Config, HostPolicy, RawKeyEvent, RectPx, ShiftTapDetector, Style,
    Theme, ThemeSetting, host_policy, style,
};
use rpy_engine::{
    CompositionView, Engine, InputMode, Key, KeyEvent, LexiconSet, LexiconSource, Script,
    ScriptConverter, SimplifiedConverter, Syllable,
};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetKeyboardState, ToUnicodeEx, VK_LBUTTON,
    VK_LWIN, VK_MBUTTON, VK_RBUTTON, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION,
    GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, GUID_PROP_ATTRIBUTE, IEnumTfDisplayAttributeInfo,
    ITfCandidateListUIElement, ITfCategoryMgr, ITfCompartmentEventSink,
    ITfCompartmentEventSink_Impl, ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl,
    ITfContext, ITfContextComposition, ITfContextView, ITfDisplayAttributeInfo,
    ITfDisplayAttributeProvider, ITfDisplayAttributeProvider_Impl, ITfDocumentMgr, ITfEditRecord,
    ITfKeyEventSink, ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfRange, ITfSource, ITfTextEditSink,
    ITfTextEditSink_Impl, ITfTextInputProcessor, ITfTextInputProcessor_Impl,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfTextLayoutSink,
    ITfTextLayoutSink_Impl, ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
    ITfThreadMgrEx, ITfUIElement, ITfUIElementMgr, TF_MOD_CONTROL, TF_MOD_SHIFT, TF_PRESERVEDKEY,
    TF_SD_READONLY, TF_TMAE_SECUREMODE, TfLayoutCode,
};
use windows::core::{BOOL, Error, GUID, HSTRING, IUnknown, Interface, Ref, Result, implement};

use crate::GUID_PRESERVED_KEY_SCRIPT;
use crate::accent::accent_colour;
use crate::broker_link::{BrokerLink, IpcBudget, now_ms};
use crate::compartment::{self, Compartments};
use crate::data;
use crate::display;
use crate::edit::{
    self, insert_at_selection, owner_window, range_rect, select_end_of, selection, set_range_text,
};
use crate::host;
use crate::input_scope;
use crate::keymap::{self, Modifiers};
use crate::layout::Model;
use crate::register;
use crate::ui_element::CandidateList;
use crate::window::{CandidateWindow, Click};

/// The Ctrl+Shift+F virtual key (C-60).
const VK_F: u32 = 0x46;
/// The key-down repeat bit of LPARAM (bit 30: the key was already down).
const KEY_DOWN_REPEAT_BIT: isize = 1 << 30;

/// The state one activation shares between the text service object and its sinks.
/// `window` lives in its own `RefCell` so Win32/UIA calls inside `CandidateWindow` never hold
/// `state.borrow_mut()` across potential synchronous re-entrancy (F-02).
pub struct Core {
    pub owner_tid: u32,
    pub poisoned: Cell<bool>,
    /// A foreign edit session ended while `state` was borrowed, so `OnEndEdit` could not mark the policy stale
    /// there (fix 0006, R2). Folded into `policy_stale` by the next key or shift decision (`fold_foreign_edit`),
    /// so the change is never lost.
    pub foreign_edit: Cell<bool>,
    pub state: RefCell<Session>,
    pub window: RefCell<CandidateWindow>,
}

/// Everything one activation holds. Nothing here is touched while a host edit session is running unless the
/// session's own closure borrows it, so no borrow is held across a call that can re-enter.
pub struct Session {
    tid: u32,
    thread_mgr: Option<ITfThreadMgr>,
    key_sink: Option<ITfKeystrokeMgr>,
    key_advised: bool,
    thread_cookie: Option<(ITfSource, u32)>,
    context_cookies: Vec<(ITfSource, u32)>,
    preserved: bool,
    comp_sink: Option<ITfCompositionSink>,
    /// C-64: the OPENCLOSE and INPUTMODE_CONVERSION compartments, advised in `activate`.
    compartments: Option<Compartments>,
    compartment_sink: Option<ITfCompartmentEventSink>,
    /// C-67: the UI-element manager of the thread, and the candidate list announced to it.
    ui_mgr: Option<ITfUIElementMgr>,
    ui_list: Option<UiList>,
    /// C-61: the TSF atom of the input display attribute, applied to the composition.
    attr_atom: Option<u32>,
    composition: Option<ITfComposition>,
    /// The context of the composition on screen, kept so a click on the candidate window can write to it.
    ctx: Option<ITfContext>,
    engine: Option<Engine>,
    config: Config,
    cached_style: Option<Style>,
    policy: HostPolicy,
    policy_stale: bool,
    /// C-64: the OPENCLOSE compartment. A closed IME eats no keys.
    ime_open: bool,
    identity: Option<ProcessIdentity>,
    secure: bool,
    system: Option<Arc<dyn LexiconSource>>,
    converter: Option<Arc<dyn ScriptConverter>>,
    simplifier: Option<Arc<dyn SimplifiedConverter>>,
    user_layer: Option<Arc<dyn LexiconSource>>,
    broker: BrokerLink,
    shift: ShiftTapDetector,
    /// Last key event already fed to `shift` during `OnTestKeyDown`/`OnTestKeyUp`, used to avoid
    /// double-feeding when a host also calls `OnKeyDown`/`OnKeyUp` for the same keystroke.
    last_test_key: Option<(u16, bool, isize)>,
    /// fix 0006 §10 (R7): the keystroke whose OnTestKeyDown ended a composition under R4/R5 and answered FALSE. Its
    /// OnKeyDown is not eaten and starts nothing. Cleared by any other keystroke, by key up, by focus loss and by
    /// deactivation.
    ended_at_test: Option<(u16, isize)>,
    /// fix 0007 (feedback item 3): the context the layout and edit sinks are advised on, by IUnknown identity. Recorded
    /// only when both sinks were advised, and cleared by `unadvise_context_sinks`.
    sink_ctx: Option<IUnknown>,
    last_good: Option<RectPx>,
    broker_exe: Option<PathBuf>,
    pending_diag: Vec<&'static str>,
}

impl Session {
    fn new() -> Session {
        Session {
            tid: 0,
            thread_mgr: None,
            key_sink: None,
            key_advised: false,
            thread_cookie: None,
            context_cookies: Vec::new(),
            preserved: false,
            comp_sink: None,
            compartments: None,
            compartment_sink: None,
            ui_mgr: None,
            ui_list: None,
            attr_atom: None,
            composition: None,
            ctx: None,
            engine: None,
            config: data::load_user_settings(None).config,
            cached_style: None,
            policy: HostPolicy {
                composition: false,
                learning: false,
                user_layer: false,
                broker: BrokerAccess::None,
            },
            policy_stale: true,
            ime_open: true,
            identity: None,
            secure: false,
            system: None,
            converter: None,
            simplifier: None,
            user_layer: None,
            broker: BrokerLink::new(),
            shift: ShiftTapDetector::new(),
            last_test_key: None,
            ended_at_test: None,
            sink_ctx: None,
            last_good: None,
            broker_exe: None,
            pending_diag: Vec::new(),
        }
    }
}

/// The candidate list announced to the UI-element manager (C-67).
struct UiList {
    id: u32,
    model: Rc<RefCell<Model>>,
    /// True when the host drew the list (pbShow was FALSE), so the TIP draws nothing (C-67, C-71).
    host_draws: bool,
}

/// The COM object TSF creates for each activation.
#[implement(
    ITfTextInputProcessorEx,
    ITfTextInputProcessor,
    ITfDisplayAttributeProvider
)]
pub struct TextService {
    core: Rc<Core>,
    /// Counts this instance for `DllCanUnloadNow` while it lives (fix_note.md §4 item 3).
    _alive: register::Alive,
}

impl TextService {
    pub fn new() -> TextService {
        TextService {
            core: Rc::new(Core {
                owner_tid: crate::current_thread_id(),
                poisoned: Cell::new(false),
                foreign_edit: Cell::new(false),
                state: RefCell::new(Session::new()),
                window: RefCell::new(CandidateWindow::new()),
            }),
            _alive: register::Alive::new(),
        }
    }
}

impl Default for TextService {
    fn default() -> Self {
        Self::new()
    }
}

/// Runs `f` under `catch_unwind` (C-68, SEC-12, SEC-13). Rejects cross-thread calls before touching
/// apartment-bound `Rc`/`RefCell` state, and protects `poison(core)` itself with `catch_unwind`.
fn guard<T>(core: &Core, f: impl FnOnce() -> Result<T>) -> Result<T> {
    crate::check_apartment(core.owner_tid)?;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| poison(core)));
            Err(Error::from(E_FAIL))
        }
    }
}

/// E-24: the instance resets, hides its window, ends UI-element announcement, queues E-24 diagnostic,
/// and passes keys through from now on. Uses `try_borrow_mut` since a panic can happen while state is borrowed.
fn poison(core: &Core) {
    core.poisoned.set(true);
    let end_args = if let Ok(mut s) = core.state.try_borrow_mut() {
        s.composition = None;
        s.ctx = None;
        if let Some(e) = s.engine.as_mut() {
            e.reset();
        }
        if s.policy.broker != BrokerAccess::None {
            s.broker.enqueue(Request::Diag {
                code: "E-24".to_string(),
                count: 1,
            });
        }
        s.ui_list
            .take()
            .and_then(|l| s.ui_mgr.clone().map(|m| (m, l.id)))
    } else {
        None
    };
    if let Ok(mut w) = core.window.try_borrow_mut() {
        w.hide();
    }
    if let Some((mgr, id)) = end_args {
        // SAFETY: undoes BeginUIElement without holding `core.state` borrow (F-02, F-20).
        let _ = unsafe { mgr.EndUIElement(id) };
    }
}

// ----------------------------------------------------------------------------- activation (C-58)

fn system_theme() -> Theme {
    // AppsUseLightTheme under Personalize: 0 is the dark app theme. A missing value means the light theme.
    let key = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = HSTRING::from("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut len: u32 = 4;
    // SAFETY: the buffers are valid for the call; the registry is only read.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &value,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut std::ffi::c_void),
            Some(&mut len),
        )
    };
    if rc.is_ok() && data == 0 {
        Theme::Dark
    } else {
        Theme::Light
    }
}

fn style_now(s: &Session) -> Style {
    let theme = match s.config.theme {
        ThemeSetting::Light => Theme::Light,
        ThemeSetting::Dark => Theme::Dark,
        ThemeSetting::System => system_theme(),
    };
    let script = s.engine.as_ref().map_or(Script::Simplified, |e| e.script());
    style(theme, script, accent_colour(), s.config.font_size_pt)
}

fn read_secure(tm: &ITfThreadMgr) -> bool {
    // SAFETY: plain queries on the thread manager that TSF passed in.
    unsafe {
        tm.cast::<ITfThreadMgrEx>()
            .and_then(|x| x.GetActiveFlags())
            .map(|f| f & TF_TMAE_SECUREMODE != 0)
            .unwrap_or(false)
    }
}

/// The directory the TIP DLL is in.
fn dll_dir() -> Option<PathBuf> {
    register::module_path()
        .ok()
        .and_then(|p| Path::new(&p).parent().map(Path::to_path_buf))
}

/// The broker executable: the installed layout first, then beside the DLL (development layout).
fn broker_exe_for(dll_dir: &Path) -> PathBuf {
    let installed = dll_dir.join("..").join("..").join("rpy-broker.exe");
    if installed.is_file() {
        installed
    } else {
        dll_dir.join("rpy-broker.exe")
    }
}

fn activate(core: &Rc<Core>, ptim: &ITfThreadMgr, tid: u32) -> Result<()> {
    let dir = dll_dir();
    let data_dir = dir.as_deref().and_then(data::find_data_dir);
    let settings = data::load_user_settings(data::shared_dir().as_deref());
    let system = data::load_system(data_dir.as_deref());
    let identity = own_identity().ok();
    let secure = read_secure(ptim);
    let policy = host_policy(
        &host::host_traits(
            identity.as_ref().is_some_and(|i| i.app_container),
            identity.as_ref().map(|i| i.integrity_rid),
            secure,
            false,
            Vec::new(),
        ),
        settings.config.learning,
    );
    let mut engine = Engine::new(
        settings.config.engine_config(),
        LexiconSet {
            system: system.lexicon.clone(),
            user: None,
            converter: system.converter.clone(),
            simplifier: system.simplifier.clone(),
        },
    )
    .ok();
    if let Some(e) = engine.as_mut() {
        e.set_script(settings.script);
        e.set_learning(settings.config.learning && policy.learning);
    }

    let keystroke: ITfKeystrokeMgr = ptim.cast()?;
    let key_sink: ITfKeyEventSink = KeySink {
        core: Rc::downgrade(core),
        _alive: register::Alive::new(),
    }
    .into();
    let comp_sink: ITfCompositionSink = CompSink {
        core: Rc::downgrade(core),
        _alive: register::Alive::new(),
    }
    .into();
    // SAFETY: the sink stays referenced by TSF until UnadviseKeyEventSink in deactivate.
    unsafe { keystroke.AdviseKeyEventSink(tid, &key_sink, true)? };
    let source: ITfSource = match ptim.cast() {
        Ok(src) => src,
        Err(e) => {
            // Roll back key sink on partial activation failure (F-21).
            let _ = unsafe { keystroke.UnadviseKeyEventSink(tid) };
            return Err(e);
        }
    };
    let thread_sink: ITfThreadMgrEventSink = ThreadSink {
        core: Rc::downgrade(core),
        _alive: register::Alive::new(),
    }
    .into();
    // SAFETY: the interface id and the sink are valid for the call.
    let cookie = match unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink) } {
        Ok(c) => c,
        Err(e) => {
            // Roll back key sink on partial activation failure (F-21).
            let _ = unsafe { keystroke.UnadviseKeyEventSink(tid) };
            return Err(e);
        }
    };
    // C-64: the compartment sink. Advising writes the start state (open, Chinese), which is ignored here
    // because the engine does not exist yet.
    let compartment_sink: ITfCompartmentEventSink = CompartmentSink {
        core: Rc::downgrade(core),
        _alive: register::Alive::new(),
    }
    .into();
    let compartments = compartment::advise(ptim, tid, &compartment_sink).ok();
    let attr_atom = category_atom(&display::DISPLAY_ATTRIBUTE_INPUT);

    // C-60: Ctrl+Shift+F is preserved only when the hotkey is on and composition is allowed here.
    let mut preserved = false;
    if settings.config.traditional_hotkey && policy.composition {
        let prekey = TF_PRESERVEDKEY {
            uVKey: VK_F,
            uModifiers: TF_MOD_CONTROL | TF_MOD_SHIFT,
        };
        let desc: Vec<u16> = "Simplified / Traditional".encode_utf16().collect();
        // SAFETY: the GUID and the description are valid for the call.
        preserved =
            unsafe { keystroke.PreserveKey(tid, &GUID_PRESERVED_KEY_SCRIPT, &prekey, &desc) }
                .is_ok();
    }

    let mut s = core.state.borrow_mut();
    s.tid = tid;
    s.thread_mgr = Some(ptim.clone());
    s.key_sink = Some(keystroke);
    s.key_advised = true;
    s.thread_cookie = Some((source, cookie));
    s.preserved = preserved;
    s.comp_sink = Some(comp_sink);
    s.compartments = compartments;
    s.compartment_sink = Some(compartment_sink);
    s.ui_mgr = ptim.cast::<ITfUIElementMgr>().ok();
    s.attr_atom = attr_atom;
    s.ime_open = true;
    s.engine = engine;
    s.config = settings.config;
    s.policy = policy;
    // The input scope needs the focused context, which activation does not have. The first key decision
    // (test or down) reads it (INV-16), so a password field is seen before any key is eaten.
    s.policy_stale = true;
    s.identity = identity;
    s.secure = secure;
    s.system = system.lexicon;
    s.converter = system.converter;
    s.simplifier = system.simplifier;
    s.broker_exe = dir.as_deref().map(broker_exe_for);
    s.pending_diag = system
        .failures
        .into_iter()
        .chain(settings.failures)
        .collect();
    let weak = Rc::downgrade(core);
    drop(s);
    core.window
        .borrow_mut()
        .set_click_handler(Rc::new(move |c| {
            if let Some(core) = weak.upgrade() {
                on_click(&core, c);
            }
        }));
    // Last step: nothing after it can fail, so the sinks advised here are never left behind by a failed activation.
    advise_focused_sinks(core, ptim);
    Ok(())
}

/// The candidate window's click handler (C-68, C-75). The body runs under `guard`, like every other entry point:
/// a panic poisons the instance (E-24), so the next key passes through. This covers the mouse, the wheel and the
/// UIA `Select` (`select_candidate`), which reach the handler without a COM guard of their own.
fn on_click(core: &Rc<Core>, c: Click) {
    let _ = guard(core, || {
        click(core, c);
        Ok(())
    });
}

/// A click or wheel tick on the candidate window (C-75): selects a candidate or pages.
fn click(core: &Rc<Core>, c: Click) {
    if core.poisoned.get() {
        return;
    }
    let budget = IpcBudget::start();
    let (ctx, out, view) = {
        let mut s = core.state.borrow_mut();
        let Some(ctx) = s.ctx.clone() else {
            return;
        };
        let Some(e) = s.engine.as_mut() else {
            return;
        };
        let out = match c {
            Click::Candidate(i) => e.select(i),
            Click::Prev => e.page(false),
            Click::Next => e.page(true),
        };
        let view = e.view();
        (ctx, out, view)
    };
    let _ = deliver(core, &ctx, out.commit, out.learn, out.forget, view, budget);
}

fn unadvise_context_sinks(core: &Core) {
    let cookies = {
        let mut s = core.state.borrow_mut();
        s.sink_ctx = None;
        std::mem::take(&mut s.context_cookies)
    };
    for (source, cookie) in cookies {
        // SAFETY: undoes AdviseSink on the previously focused context.
        let _ = unsafe { source.UnadviseSink(cookie) };
    }
}

/// The context that the sinks are recorded on after an advise (fix 0007, feedback item 3). Recorded only when both
/// sinks were advised and the context's identity is known. A failed advise is never recorded as success, so the next
/// key tries again. Pure.
fn advised_context<T>(both_advised: bool, id: Option<T>) -> Option<T> {
    if both_advised { id } else { None }
}

fn advise_context_sinks(core: &Rc<Core>, ctx: &ITfContext) {
    unadvise_context_sinks(core);
    let Ok(source): Result<ITfSource> = ctx.cast() else {
        return;
    };
    let id = match object_identity(ctx) {
        Answer::Found(id) => Some(id),
        _ => None,
    };
    let sink: ITfTextLayoutSink = ContextSink {
        core: Rc::downgrade(core),
        _alive: register::Alive::new(),
    }
    .into();
    let mut cookies = Vec::new();
    let mut layout_advised = false;
    // SAFETY: advises ITfTextLayoutSink on the focused context (C-58, C-72, F-06).
    if let Ok(c) = unsafe { source.AdviseSink(&ITfTextLayoutSink::IID, &sink) } {
        cookies.push((source.clone(), c));
        layout_advised = true;
    }
    let mut edit_advised = false;
    if let Ok(edit_sink) = sink.cast::<ITfTextEditSink>() {
        // SAFETY: advises ITfTextEditSink on the focused context (C-58, F-06).
        if let Ok(c) = unsafe { source.AdviseSink(&ITfTextEditSink::IID, &edit_sink) } {
            cookies.push((source, c));
            edit_advised = true;
        }
    }
    let mut s = core.state.borrow_mut();
    s.context_cookies = cookies;
    s.sink_ctx = advised_context(layout_advised && edit_advised, id);
}

// ----------------------------------------------------------------------------- focus and documents (fix 0007)

/// The most contexts one document stack may hold before the TIP gives up on it (fix 0007, R5).
const MAX_CONTEXTS: usize = 64;

/// The answer to a TSF query that returns an object which may be null (fix 0007, R5). `Absent` is S_OK or S_FALSE
/// with a null pointer: there is none (a document with no focus, a context with no stack). `Failed` is an error,
/// which means the TIP cannot tell. The two are never confused.
#[derive(Debug, PartialEq, Eq)]
enum Answer<T> {
    Found(T),
    Absent,
    Failed,
}

fn answer<T>(r: Result<T>) -> Answer<T> {
    match r {
        Ok(v) => Answer::Found(v),
        // `windows` turns a null pointer under a success code into an error whose code is S_OK, so `is_ok` is the
        // only way to tell "none" from a failure.
        Err(e) if e.code().is_ok() => Answer::Absent,
        Err(_) => Answer::Failed,
    }
}

/// A context with the identity of its object: its IUnknown, which is the same for every interface pointer to it.
/// Equality is by identity, never by the raw pointer of the interface TSF happened to return (fix 0007).
#[derive(Clone)]
struct Named {
    id: IUnknown,
    ctx: ITfContext,
}

impl PartialEq for Named {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// The identity of a COM object (fix 0007). `Failed` when the object cannot give its IUnknown.
fn object_identity<I: Interface>(obj: &I) -> Answer<IUnknown> {
    match obj.cast::<IUnknown>() {
        Ok(id) => Answer::Found(id),
        Err(_) => Answer::Failed,
    }
}

/// A context that TSF reported, with its identity (fix 0007).
fn named(ctx: ITfContext) -> Answer<Named> {
    match object_identity(&ctx) {
        Answer::Found(id) => Answer::Found(Named { id, ctx }),
        _ => Answer::Failed,
    }
}

/// The document that has focus, or `Absent` when no document has focus (fix 0007, R5).
fn focus_document(tm: &ITfThreadMgr) -> Answer<ITfDocumentMgr> {
    // SAFETY: a plain query on the thread manager; no session state is borrowed.
    answer(unsafe { tm.GetFocus() })
}

/// The identity of a document that TSF reported (fix 0007).
fn document_identity(dm: &Answer<ITfDocumentMgr>) -> Answer<IUnknown> {
    match dm {
        Answer::Found(dm) => object_identity(dm),
        Answer::Absent => Answer::Absent,
        Answer::Failed => Answer::Failed,
    }
}

/// The context on top of a document's stack (`ITfDocumentMgr::GetTop`), with its identity (fix 0007).
fn top_of(dm: &ITfDocumentMgr) -> Answer<Named> {
    // SAFETY: a plain query on the document manager; no session state is borrowed.
    match answer(unsafe { dm.GetTop() }) {
        Answer::Found(ctx) => named(ctx),
        Answer::Absent => Answer::Absent,
        Answer::Failed => Answer::Failed,
    }
}

/// Every context on a document's stack, with identities (`EnumContexts`, fix 0007). `Failed` when TSF cannot
/// enumerate it, or when it holds more than `MAX_CONTEXTS`.
fn stack_of(dm: &ITfDocumentMgr) -> Answer<Vec<Named>> {
    // SAFETY: a plain query on the document manager; the enumerator is released when it goes out of scope.
    let Ok(en) = (unsafe { dm.EnumContexts() }) else {
        return Answer::Failed;
    };
    let mut all = Vec::new();
    loop {
        if all.len() > MAX_CONTEXTS {
            return Answer::Failed;
        }
        let mut slot: [Option<ITfContext>; 1] = [None];
        let mut fetched = 0u32;
        // SAFETY: one slot, which the enumerator fills; `fetched` is the count it wrote.
        if unsafe { en.Next(&mut slot, &mut fetched) }.is_err() {
            return Answer::Failed;
        }
        if fetched == 0 {
            return Answer::Found(all);
        }
        match slot[0].take().map(named) {
            Some(Answer::Found(n)) => all.push(n),
            _ => return Answer::Failed,
        }
    }
}

/// What a push or pop does to the TIP (fix 0007, R3 to R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// The context belongs to a document without focus, or no document has focus: nothing changes (R3).
    Elsewhere,
    /// The context belongs to the focused document: the context changed (R4).
    Focused,
    /// The TIP cannot tell which document has focus, or which document the context belongs to (R5).
    Unknown,
}

/// Decides what a push or pop does, from the identity of the focused document and of the context's document (fix
/// 0007, R3 to R5). Pure: it makes no COM call.
fn change_of<T: PartialEq>(focus: &Answer<T>, owner: &Answer<T>) -> Change {
    match (focus, owner) {
        (Answer::Failed, _) | (_, Answer::Failed) | (_, Answer::Absent) => Change::Unknown,
        (Answer::Absent, Answer::Found(_)) => Change::Elsewhere,
        (Answer::Found(f), Answer::Found(o)) => {
            if f == o {
                Change::Focused
            } else {
                Change::Elsewhere
            }
        }
    }
}

/// The context on top after a push or pop on the focused document (fix 0007, R4). Pure.
///
/// `top` is what `GetTop` answered. After a pop, TSF may still report the popped context on top, so it is skipped by
/// identity. The stack then has to leave exactly one other context, which is the top. Two or more are ambiguous and
/// give `Failed` (R5). `stack` is asked only in that case.
fn pick_top<T: PartialEq + Clone>(
    top: Answer<T>,
    popped: Option<&T>,
    stack: impl FnOnce() -> Answer<Vec<T>>,
) -> Answer<T> {
    let still_reported = matches!((&top, popped), (Answer::Found(t), Some(p)) if t == p);
    if !still_reported {
        return top;
    }
    match stack() {
        Answer::Found(all) => {
            let mut rest: Vec<T> = all.into_iter().filter(|c| Some(c) != popped).collect();
            match rest.len() {
                0 => Answer::Absent,
                1 => Answer::Found(rest.remove(0)),
                _ => Answer::Failed,
            }
        }
        Answer::Absent => Answer::Absent,
        Answer::Failed => Answer::Failed,
    }
}

/// Activation (fix 0007, R1): when a document already has focus, the sinks of its top context are advised now. With no
/// focus, or when TSF cannot tell, nothing is advised, and the first focus change advises them as before. A failed
/// advise does not fail activation (`advise_context_sinks` ignores its errors).
fn advise_focused_sinks(core: &Rc<Core>, tm: &ITfThreadMgr) {
    if let Answer::Found(dm) = focus_document(tm) {
        // SAFETY: a plain query on the document manager; no session state is borrowed.
        if let Answer::Found(top) = answer(unsafe { dm.GetTop() }) {
            advise_context_sinks(core, &top);
        }
    }
}

/// Whether the sinks must move to the key's context (fix 0007, feedback item 1). `on` is the context they are recorded
/// on and `focused` the key's context, both by identity. Only the same known context keeps them where they are. Pure.
fn sinks_need_move<T: PartialEq>(on: Option<&T>, focused: Option<&T>) -> bool {
    !matches!((on, focused), (Some(a), Some(b)) if a == b)
}

/// R2 at key entry (fix 0007, feedback items 1 to 3). An OnTestKeyDown or OnKeyDown reaches the TIP for the focused
/// context, so the sinks must be on that context. When TSF sent no usable focus event for it, they are advised here. A
/// move may have missed a foreign change, so the policy is then stale and is read again before any key is eaten (C-93,
/// INV-16). When the sinks are already there, nothing changes: a fresh OnTestKeyDown has no effect (C-59, fix 0006 §10).
/// When the identity cannot be read, the sinks are advised again and the policy is stale, so the TIP fails closed.
fn follow_key_context(core: &Rc<Core>, ctx: &ITfContext) {
    let focused = object_identity(ctx);
    let focused = match &focused {
        Answer::Found(id) => Some(id),
        _ => None,
    };
    // The state is borrowed only to clone the identity, and no borrow is held across the COM calls below.
    let on = core.state.borrow().sink_ctx.clone();
    if !sinks_need_move(on.as_ref(), focused) {
        return;
    }
    advise_context_sinks(core, ctx);
    mark_stale(core);
}

/// R5: the TIP cannot tell which document has focus, or which document the context belongs to. It ends the composition
/// without learning (C-62), removes its sinks, because it cannot place them on the focused context (R2), and marks the
/// policy stale, so the next key reads it again before any key is eaten.
fn fail_closed(core: &Rc<Core>) {
    focus_lost(core);
    unadvise_context_sinks(core);
}

/// R4: a context changed on the focused document. The composition ends as C-62 says. The sinks and the policy then
/// follow the context now on top. With none left, the TIP behaves as on losing focus (`OnSetFocus` with no document).
fn follow_top(core: &Rc<Core>, dm: &ITfDocumentMgr, popped: Option<&Named>) {
    focus_lost(core);
    match pick_top(top_of(dm), popped, || stack_of(dm)) {
        Answer::Found(top) => {
            advise_context_sinks(core, &top.ctx);
            refresh_policy(core, Some(&top.ctx));
        }
        Answer::Absent => {
            unadvise_context_sinks(core);
            refresh_policy(core, None);
        }
        Answer::Failed => fail_closed(core),
    }
}

/// A push (`popped` false) or a pop (`popped` true) on a document's stack, for the context `ctx` (fix 0007, R3 to R5).
/// A push or pop on a document without focus changes nothing. On the focused document the context has changed (R4).
/// When the TIP cannot tell, it fails closed (R5).
fn context_changed(core: &Rc<Core>, ctx: Option<&ITfContext>, popped: bool) {
    // The thread manager is cloned out, so no state borrow is held across the COM calls below.
    let tm = core.state.borrow().thread_mgr.clone();
    let focus = match tm.as_ref() {
        Some(tm) => focus_document(tm),
        None => Answer::Failed,
    };
    let owner = match ctx {
        // SAFETY: a plain query on the context TSF passed in.
        Some(c) => answer(unsafe { c.GetDocumentMgr() }),
        None => Answer::Failed,
    };
    // The popped context, by identity. A push has none. A pop whose context cannot be named is unknown (R5).
    let popped_ctx: Answer<Option<Named>> = match (popped, ctx) {
        (false, _) => Answer::Found(None),
        (true, Some(c)) => match named(c.clone()) {
            Answer::Found(n) => Answer::Found(Some(n)),
            _ => Answer::Failed,
        },
        (true, None) => Answer::Failed,
    };
    match (
        change_of(&document_identity(&focus), &document_identity(&owner)),
        &focus,
        &popped_ctx,
    ) {
        (Change::Elsewhere, _, _) => {}
        (Change::Focused, Answer::Found(dm), Answer::Found(p)) => follow_top(core, dm, p.as_ref()),
        _ => fail_closed(core),
    }
}

fn deactivate(core: &Rc<Core>) -> Result<()> {
    unadvise_context_sinks(core);
    let (keystroke, tid, key_advised, preserved, thread_cookie) = {
        let mut s = core.state.borrow_mut();
        s.composition = None;
        s.ctx = None;
        s.broker.disconnect();
        (
            s.key_sink.take(),
            s.tid,
            std::mem::take(&mut s.key_advised),
            std::mem::take(&mut s.preserved),
            s.thread_cookie.take(),
        )
    };
    // Hide window and end UI list OUTSIDE `core.state.borrow_mut()` (F-02).
    core.window.borrow_mut().hide();
    end_list(core);
    if let Some(k) = keystroke.as_ref() {
        if key_advised {
            // SAFETY: undoes the advise made in activate.
            let _ = unsafe { k.UnadviseKeyEventSink(tid) };
        }
        if preserved {
            let prekey = TF_PRESERVEDKEY {
                uVKey: VK_F,
                uModifiers: TF_MOD_CONTROL | TF_MOD_SHIFT,
            };
            // SAFETY: undoes the preserve made in activate.
            let _ = unsafe { k.UnpreserveKey(&GUID_PRESERVED_KEY_SCRIPT, &prekey) };
        }
    }
    if let Some((source, cookie)) = thread_cookie {
        // SAFETY: undoes the advise made in activate.
        let _ = unsafe { source.UnadviseSink(cookie) };
    }
    let compartments = core.state.borrow_mut().compartments.take();
    if let Some(c) = compartments {
        compartment::unadvise(c);
    }
    {
        let mut s = core.state.borrow_mut();
        s.thread_mgr = None;
        s.comp_sink = None;
        s.compartment_sink = None;
        s.ime_open = true;
        s.engine = None;
        s.user_layer = None;
        // C-102: this instance's hold on the shared system data ends here.
        s.system = None;
        s.converter = None;
        s.simplifier = None;
        s.cached_style = None;
        s.ended_at_test = None;
    }
    *core.window.borrow_mut() = CandidateWindow::new();
    Ok(())
}

// ----------------------------------------------------------------------------- host policy (C-58, INV-16)

/// What one input-scope read does to the host policy (C-93, E-26).
#[derive(Debug, Clone, PartialEq, Eq)]
enum ScopeDecision {
    /// The read ran: the policy is derived from these scope kinds, and it is fresh.
    Apply(Vec<rpy_core::ScopeKind>),
    /// The host refused the read session: the previous policy stays, and stays stale. The next key reads again,
    /// and no key is eaten meanwhile, so a password field never loses its keys.
    KeepStale,
}

fn scope_decision(read: Option<Vec<rpy_core::ScopeKind>>) -> ScopeDecision {
    match read {
        Some(scopes) => ScopeDecision::Apply(scopes),
        None => ScopeDecision::KeepStale,
    }
}

/// Re-derives the host policy (C-58, C-44) from the process, the thread manager and the focused context. The
/// input scope (INV-16) is read from the context first, before the session state is borrowed, because the read
/// runs an edit session. When the host refuses that session (E-26), the previous policy is kept and stays stale:
/// no key is eaten until a later read succeeds, and the next key tries again (C-93).
fn refresh_policy(core: &Core, ctx: Option<&ITfContext>) {
    let Some(c) = ctx else {
        // F-04: without a focused context, keep a restrictive default policy and remain stale so the next
        // key event reads the focused context before eating any key.
        let mut s = core.state.borrow_mut();
        s.policy = HostPolicy {
            composition: false,
            learning: false,
            user_layer: false,
            broker: BrokerAccess::None,
        };
        s.policy_stale = true;
        s.broker.disconnect();
        if let Some(e) = s.engine.as_mut() {
            e.set_learning(false);
        }
        return;
    };
    let read_only = unsafe { c.GetStatus() }
        .ok()
        .is_some_and(|st| st.dwDynamicFlags & TF_SD_READONLY != 0)
        || compartment::is_keyboard_disabled_or_empty(c);
    let tid = core.state.borrow().tid;
    let scopes = match scope_decision(input_scope::read_scopes(c, tid)) {
        ScopeDecision::Apply(scopes) => scopes,
        ScopeDecision::KeepStale => {
            core.state.borrow_mut().policy_stale = true;
            return;
        }
    };
    let mut s = core.state.borrow_mut();
    let secure = s.thread_mgr.as_ref().map_or(s.secure, read_secure);
    s.secure = secure;
    let traits = host::host_traits(
        s.identity.as_ref().is_some_and(|i| i.app_container),
        s.identity.as_ref().map(|i| i.integrity_rid),
        secure,
        read_only,
        scopes,
    );
    s.policy = host_policy(&traits, s.config.learning);
    s.policy_stale = false;
    if s.policy.broker == BrokerAccess::None {
        s.broker.disconnect();
    }
    let learn = s.config.learning && s.policy.learning;
    if let Some(e) = s.engine.as_mut() {
        e.set_learning(learn);
    }
}

/// Whether an edit session that ended on a context marks the host policy stale (fix 0006, R1, R2). `own_write` is
/// `ITfContext::InWriteSession` with the TIP's client id, asked in `OnEndEdit`. Only a session the TIP itself wrote
/// leaves the policy fresh. Any other session, and any failure to ask, marks it stale, so a foreign change is never
/// missed.
fn marks_stale(own_write: Result<BOOL>) -> bool {
    !own_write.is_ok_and(|b| b.as_bool())
}

/// Asks TSF whether the completed edit session on `ctx` was one the TIP wrote (fix 0006, R1). The state is borrowed
/// only to read the client id, and no borrow is held across the COM call. When the state cannot be borrowed, or
/// there is no context, the answer is an error, which `marks_stale` treats as a foreign session (R2).
fn ended_own_write(core: &Core, ctx: Option<&ITfContext>) -> Result<BOOL> {
    let tid = core
        .state
        .try_borrow()
        .map(|s| s.tid)
        .map_err(|_| Error::from(E_FAIL))?;
    let ctx = ctx.ok_or_else(|| Error::from(E_INVALIDARG))?;
    // SAFETY: a plain query on the context TSF passed to OnEndEdit, with no `core.state` borrow held.
    unsafe { ctx.InWriteSession(tid) }
}

/// Marks the host policy stale for a foreign change (R2). When `core.state` is borrowed right now, the change is
/// recorded in `Core::foreign_edit` instead, so the next decision still sees it (fix 0006).
fn mark_stale(core: &Core) {
    match core.state.try_borrow_mut() {
        Ok(mut s) => s.policy_stale = true,
        Err(_) => core.foreign_edit.set(true),
    }
}

/// Folds a foreign change that `mark_stale` had to defer into `policy_stale` (fix 0006, R2). Called before every key
/// or shift decision reads the staleness. The flag is cleared only when the state could be borrowed.
fn fold_foreign_edit(core: &Core) {
    if !core.foreign_edit.get() {
        return;
    }
    if let Ok(mut s) = core.state.try_borrow_mut() {
        s.policy_stale = true;
        core.foreign_edit.set(false);
    }
}

/// What a key decision, a preserved key or a Shift tap does once the policy is fresh (fix 0006, R3 to R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// Composition is allowed (policy, IME open, fresh): decide under the policy.
    Decide,
    /// Composition is not allowed and nothing is composing: the key is not eaten.
    Pass,
    /// Composition is not allowed while composing: the key is not eaten, and the composition ends without learning
    /// (as C-62 does for a focus move). Inline text stays in the document.
    PassAndEnd,
}

/// The gate for the given state (C-59, C-64, INV-16). A stale policy is not fresh, so it never allows a key to be
/// eaten (C-93, E-26). `reread` says that this decision re-read a stale policy from the context. Only then does a
/// disallowed result end a composition in progress (fix 0006 §10): a fresh policy never changes a composition here.
/// A closed IME is not in that set, because `set_open` already ended its composition (C-64).
fn gate(
    composing: bool,
    composition_allowed: bool,
    ime_open: bool,
    stale: bool,
    reread: bool,
) -> Gate {
    if composition_allowed && ime_open && !stale {
        Gate::Decide
    } else if composing && reread && (!composition_allowed || stale) {
        Gate::PassAndEnd
    } else {
        Gate::Pass
    }
}

/// The gate for the current state. Borrows `core.state` only for the read, and makes no COM call.
fn gate_now(core: &Core, reread: bool) -> Gate {
    let s = core.state.borrow();
    let composing = s.engine.as_ref().is_some_and(|e| e.view().composing);
    gate(
        composing,
        s.policy.composition,
        s.ime_open,
        s.policy_stale,
        reread,
    )
}

/// R7 (fix 0006 §10): records that the OnTestKeyDown of this keystroke ended a composition. A later OnKeyDown of the
/// same keystroke uses it once (`take_ended_at_test`).
fn note_ended_at_test(core: &Core, vk: u16, lparam: isize) {
    core.state.borrow_mut().ended_at_test = Some((vk, lparam));
}

/// R7: an OnTestKeyDown of another keystroke ends any pending record. The same keystroke keeps it, so its OnKeyDown
/// still sees it.
fn clear_ended_at_test_unless(core: &Core, vk: u16, lparam: isize) {
    let mut s = core.state.borrow_mut();
    if s.ended_at_test.is_some_and(|k| k != (vk, lparam)) {
        s.ended_at_test = None;
    }
}

/// R7: an OnKeyDown consumes the record. It answers whether this keystroke is the one whose OnTestKeyDown ended
/// the composition. Any OnKeyDown clears the record, so an auto-repeat or a later press is never affected.
fn take_ended_at_test(core: &Core, vk: u16, lparam: isize) -> bool {
    let mut s = core.state.borrow_mut();
    let matched = s.ended_at_test == Some((vk, lparam));
    s.ended_at_test = None;
    matched
}

/// R7: a key up, focus loss or deactivation ends any pending record, so it can never block a later key press.
fn clear_ended_at_test(core: &Core) {
    core.state.borrow_mut().ended_at_test = None;
}

/// Reloads `shared\config.toml` and `shared\state.toml` at composition start (C-38, C-40, C-79, F-05)
/// and caches the resolved style for the duration of the composition.
fn reload_settings_at_start(core: &Core) {
    let settings = data::load_user_settings(data::shared_dir().as_deref());
    let mut s = core.state.borrow_mut();
    let cfg_changed = settings.config != s.config;
    if cfg_changed {
        let new_eng_cfg = settings.config.engine_config();
        let old_eng_cfg = s.config.engine_config();
        s.config = settings.config;
        let traits = host::host_traits(
            s.identity.as_ref().is_some_and(|i| i.app_container),
            s.identity.as_ref().map(|i| i.integrity_rid),
            s.secure,
            false,
            Vec::new(),
        );
        // Only recompute learning flag against existing policy; full scope check runs in refresh_policy.
        if !s.policy_stale {
            let allow_learn = s.config.learning && s.policy.learning;
            if let Some(e) = s.engine.as_mut() {
                if new_eng_cfg != old_eng_cfg {
                    let _ = e.set_config(new_eng_cfg);
                }
                e.set_learning(allow_learn);
            }
        } else {
            let _ = traits;
            if let Some(e) = s.engine.as_mut()
                && new_eng_cfg != old_eng_cfg
            {
                let _ = e.set_config(new_eng_cfg);
            }
        }
    }
    let allow_learn = s.config.learning && s.policy.learning;
    if let Some(e) = s.engine.as_mut() {
        if e.script() != settings.script {
            e.set_script(settings.script);
        }
        e.set_learning(allow_learn);
    }
    for code in settings.failures {
        if !s.pending_diag.contains(&code) {
            s.pending_diag.push(code);
        }
    }
    // C-79: sample Windows theme and accent once at composition start.
    s.cached_style = Some(style_now(&s));
}

// ----------------------------------------------------------------------------- broker (C-65)

/// Connects under the policy when a composition starts, sends the pending diagnostics, and refreshes the user
/// layer when the broker changed it (C-47). Every IPC call takes its time from the key press's `budget` (C-65).
fn prepare_broker(core: &Core, budget: IpcBudget) {
    let mut guard_state = core.state.borrow_mut();
    let s = &mut *guard_state;
    if s.policy_stale || s.policy.broker == BrokerAccess::None {
        return;
    }
    let exe = s.broker_exe.clone();
    if !s.broker.ensure(s.policy.broker, exe.as_deref(), budget) {
        return;
    }
    s.broker.poll();
    for code in std::mem::take(&mut s.pending_diag) {
        s.broker.enqueue(Request::Diag {
            code: code.to_string(),
            count: 1,
        });
    }
    if s.policy.user_layer {
        let layer = s.broker.user_layer(budget);
        let same = match (&layer, &s.user_layer) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            s.user_layer = layer;
            if let Some(e) = s.engine.as_mut() {
                e.set_sources(LexiconSet {
                    system: s.system.clone(),
                    user: s.user_layer.clone(),
                    converter: s.converter.clone(),
                    simplifier: s.simplifier.clone(),
                });
            }
        }
    }
    s.broker.flush(budget);
}

// ----------------------------------------------------------------------------- key handling (C-59)

/// The character the active layout gives for a key with the current modifiers (`ToUnicodeEx`).
fn printable(vk: u16, lparam: isize) -> Option<char> {
    let mut state = [0u8; 256];
    // SAFETY: the buffer holds the 256 key states.
    unsafe { GetKeyboardState(&mut state) }.ok()?;
    let scan = ((lparam >> 16) & 0xFF) as u32;
    let mut buf = [0u16; 8];
    // SAFETY: the state and buffer are valid for the call; flag 4 keeps dead-key state.
    let hkl = unsafe { GetKeyboardLayout(0) };
    let n = unsafe { ToUnicodeEx(u32::from(vk), scan, &state, &mut buf, 1 << 2, Some(hkl)) };
    if n == 1 {
        char::from_u32(u32::from(buf[0]))
    } else {
        None
    }
}

fn key_down_state(vk: i32) -> bool {
    // SAFETY: a plain query for the key state.
    unsafe { GetKeyState(vk) < 0 }
}

fn current_mods() -> Modifiers {
    Modifiers {
        shift: key_down_state(i32::from(VK_SHIFT.0)),
        ctrl: key_down_state(0x11),
        alt: key_down_state(0x12),
    }
}

fn raw_event(vk: u16, down: bool, lparam: isize) -> RawKeyEvent {
    // SAFETY: plain queries for the key and button states.
    let (win, mouse) = unsafe {
        (
            GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0,
            GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0
                || GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0
                || GetAsyncKeyState(i32::from(VK_MBUTTON.0)) < 0,
        )
    };
    let mods = current_mods();
    RawKeyEvent {
        vk,
        down,
        repeat: down && (lparam & KEY_DOWN_REPEAT_BIT) != 0,
        time_ms: now_ms() as u32,
        ctrl: mods.ctrl,
        alt: mods.alt,
        win,
        mouse_button_down: mouse,
    }
}

/// Whether the engine would take this key now (INV-02: no side effects, apart from the host policy refresh of
/// a stale policy). A stale policy is refreshed from the context first (INV-16). If it cannot be refreshed the
/// key is not eaten, so a password field can never lose its keys to the IME.
fn test_key(core: &Rc<Core>, ctx: Option<&ITfContext>, vk: u16, lparam: isize) -> bool {
    if core.poisoned.get() {
        return false;
    }
    // R7: this OnTestKeyDown is for `vk`/`lparam`. Any other keystroke ends a pending record (fix 0006 §10).
    clear_ended_at_test_unless(core, vk, lparam);
    // fix 0007 (R2 at key entry): the sinks follow the key's context before any policy decision.
    if let Some(c) = ctx {
        follow_key_context(core, c);
    }
    let Some(key) = keymap::key_event(vk, current_mods(), printable(vk, lparam)) else {
        return false;
    };
    fold_foreign_edit(core);
    let (idle, stale) = {
        let s = core.state.borrow();
        let idle = s.engine.as_ref().is_none_or(|e| !e.view().composing);
        (idle, s.policy_stale)
    };
    // SEC-01: when idle, always re-read InputScope on single-context hosts (Chromium/Edge/Firefox/RichEdit)
    // that move between normal and password fields without firing OnSetFocus. A stale policy is re-read in every
    // state (fix 0006, R3).
    let reread = !idle && stale && ctx.is_some();
    if (idle || stale)
        && let Some(c) = ctx
    {
        refresh_policy(core, Some(c));
    }
    // fix 0006 §10 (R4, R5 at OnTestKeyDown): a stale policy re-read during a composition that disallows it, or is
    // refused, ends the composition, as OnKeyDown does. The answer is FALSE, and this keystroke's OnKeyDown is not
    // eaten (R7). A fresh or allowed policy changes nothing here, so OnTestKeyDown only answers `would_handle`.
    if reread && gate_now(core, true) == Gate::PassAndEnd {
        composition_terminated(core);
        note_ended_at_test(core, vk, lparam);
        return false;
    }
    let s = core.state.borrow();
    if s.policy_stale {
        return false;
    }
    s.ime_open && s.policy.composition && s.engine.as_ref().is_some_and(|e| e.would_handle(&key))
}

/// Feeds the Shift detector (C-89). A detected tap goes to the engine as `ShiftTap`; Shift itself is never
/// eaten (C-59).
fn feed_shift(core: &Rc<Core>, ctx: &ITfContext, raw: RawKeyEvent, budget: IpcBudget) {
    let tap = core.state.borrow_mut().shift.feed(&raw);
    if !tap {
        return;
    }
    fold_foreign_edit(core);
    // A stale policy is re-read at a tap, idle or composing (fix 0006, R3).
    let reread = core.state.borrow().policy_stale;
    if reread {
        refresh_policy(core, Some(ctx));
    }
    // R4, R5: a tap that finds composition disallowed ends a composition in progress. Shift itself is never eaten.
    match gate_now(core, reread) {
        Gate::Decide => {}
        Gate::Pass => return,
        Gate::PassAndEnd => {
            composition_terminated(core);
            return;
        }
    }
    let (out, view) = {
        let mut s = core.state.borrow_mut();
        let Some(e) = s.engine.as_mut() else {
            return;
        };
        let ev = KeyEvent {
            key: Key::ShiftTap,
            shift: false,
            ctrl: false,
            alt: false,
        };
        if !e.would_handle(&ev) {
            return;
        }
        let out = e.handle_key(&ev);
        let view = e.view();
        (out, view)
    };
    let _ = deliver(core, ctx, out.commit, out.learn, out.forget, view, budget);
    sync_mode_compartment(core);
}

/// Handles a key down. Returns true when the key is eaten. The key press's IPC budget starts here (C-65).
fn key_down(core: &Rc<Core>, ctx: &ITfContext, vk: u16, lparam: isize) -> bool {
    if core.poisoned.get() {
        return false;
    }
    // fix 0007 (R2 at key entry): the sinks follow the key's context before the Shift detector and the decision.
    follow_key_context(core, ctx);
    let budget = IpcBudget::start();
    // R7 (fix 0006 §10): the keystroke whose OnTestKeyDown ended the composition is answered FALSE here, with no
    // re-read and no composition. The record is read before, and independently of, the Shift dedupe below.
    let ended_at_test = take_ended_at_test(core, vk, lparam);
    let already_fed = core.state.borrow_mut().last_test_key.take() == Some((vk, true, lparam));
    if !already_fed {
        let raw = raw_event(vk, true, lparam);
        feed_shift(core, ctx, raw, budget);
    }
    if ended_at_test {
        return false;
    }
    let Some(key) = keymap::key_event(vk, current_mods(), printable(vk, lparam)) else {
        return false;
    };
    fold_foreign_edit(core);
    let idle = core
        .state
        .borrow()
        .engine
        .as_ref()
        .is_none_or(|e| !e.view().composing);
    // A stale policy is re-read before the decision, idle or composing. Idle keys always re-read (SEC-01 / M-09),
    // which is the refresh the idle rule has always made. While composing, the re-read is only for a stale policy
    // (fix 0006, R3): the TIP's own writes do not make it stale (R1), so that is a foreign change or a refused read.
    let reread = core.state.borrow().policy_stale;
    if idle || reread {
        refresh_policy(core, Some(ctx));
    }
    match gate_now(core, reread) {
        Gate::Decide => {}
        Gate::Pass => return false,
        Gate::PassAndEnd => {
            // R4, R5: composition is no longer allowed (or the read was refused). The key is not eaten, the
            // composition ends without learning, and the inline text stays (C-62).
            composition_terminated(core);
            return false;
        }
    }
    if idle {
        // Settings and the broker are prepared only at composition start, so a refresh while composing does not
        // restart them.
        reload_settings_at_start(core);
        prepare_broker(core, budget);
    }
    let decided = {
        let mut s = core.state.borrow_mut();
        if !s.policy.composition || !s.ime_open || s.policy_stale {
            return false;
        }
        let Some(e) = s.engine.as_mut() else {
            return false;
        };
        if !e.would_handle(&key) {
            return false;
        }
        let out = e.handle_key(&key);
        let view = e.view();
        (out, view)
    };
    let (out, view) = decided;
    let handled = out.handled;
    match deliver(core, ctx, out.commit, out.learn, out.forget, view, budget) {
        Ok(()) => handled,
        Err(()) => false,
    }
}

/// Handles a key up. Shift taps are detected on the up edge too (C-89). The key itself is never eaten.
fn key_up(core: &Rc<Core>, ctx: &ITfContext, vk: u16, lparam: isize) {
    if core.poisoned.get() {
        return;
    }
    clear_ended_at_test(core);
    let already_fed = core.state.borrow_mut().last_test_key.take() == Some((vk, false, lparam));
    if !already_fed {
        let budget = IpcBudget::start();
        feed_shift(core, ctx, raw_event(vk, false, lparam), budget);
    }
}

/// Queues the learn and forget records of an outcome when the host policy allows learning (C-63).
fn queue_learning(
    s: &mut Session,
    learn: Option<&rpy_engine::LearnRecord>,
    forget: Option<&rpy_engine::LearnRecord>,
) {
    if !s.policy.learning || !s.config.learning {
        return;
    }
    if let Some(l) = learn {
        s.broker.enqueue(Request::Learn { record: wire(l) });
    }
    if let Some(f) = forget {
        s.broker.enqueue(Request::Forget { record: wire(f) });
    }
}

fn wire(l: &rpy_engine::LearnRecord) -> LearnRecordWire {
    LearnRecordWire {
        text: l.text.clone(),
        syllables: l
            .syllables
            .iter()
            .map(|s: &Syllable| s.as_str().to_string())
            .collect(),
    }
}

/// Applies an outcome to the document. On a refused session (E-26) the engine resets and the key is passed
/// through (C-61). Learn/forget records are queued and flushed only after the edit session succeeds (F-05),
/// and only when `BrokerAccess != None` (F-04).
fn deliver(
    core: &Rc<Core>,
    ctx: &ITfContext,
    commit: Option<String>,
    learn: Option<rpy_engine::LearnRecord>,
    forget: Option<rpy_engine::LearnRecord>,
    view: CompositionView,
    budget: IpcBudget,
) -> std::result::Result<(), ()> {
    let tid = core.state.borrow().tid;
    let frame = Frame {
        commit,
        inline: view.inline_text.clone(),
        composing: view.composing,
        model: (view.composing && !view.candidates.is_empty()).then(|| Model::of(&view)),
    };
    let core2 = core.clone();
    let ctx2 = ctx.clone();
    core.state.borrow_mut().ctx = frame.composing.then(|| ctx.clone());
    let result = edit::run(ctx, tid, false, move |ec| apply(&core2, &ctx2, ec, frame));
    match result {
        Ok(()) => {
            let mut s = core.state.borrow_mut();
            queue_learning(&mut s, learn.as_ref(), forget.as_ref());
            if s.policy.broker != BrokerAccess::None {
                s.broker.flush(budget);
            }
            Ok(())
        }
        Err(_) => {
            // E-26: the host refused the write. Reset, hide, and let the key through (outside state borrow, F-02).
            {
                let mut s = core.state.borrow_mut();
                s.composition = None;
                s.ctx = None;
                if let Some(e) = s.engine.as_mut() {
                    e.reset();
                }
            }
            core.window.borrow_mut().hide();
            end_list(core);
            Err(())
        }
    }
}

/// What one edit session writes.
struct Frame {
    commit: Option<String>,
    inline: String,
    composing: bool,
    model: Option<Model>,
}

fn apply(core: &Rc<Core>, ctx: &ITfContext, ec: u32, frame: Frame) -> Result<()> {
    let mut comp = core.state.borrow().composition.clone();
    if let Some(text) = frame.commit.as_deref() {
        match comp.take() {
            Some(c) => {
                // SAFETY: the composition belongs to this document and the session `ec` is live.
                let range = unsafe { c.GetRange() }?;
                set_range_text(&range, ec, text)?;
                // SAFETY: ends the composition inside the session.
                unsafe { c.EndComposition(ec) }?;
                select_end_of(ctx, ec, &range)?;
            }
            None => insert_at_selection(ctx, ec, text)?,
        }
        core.state.borrow_mut().composition = None;
    }
    if frame.composing {
        let range = match comp {
            Some(c) => {
                // SAFETY: as above.
                unsafe { c.GetRange() }?
            }
            None => {
                let sel = selection(ctx, ec)?;
                let ctx_comp: ITfContextComposition = ctx.cast()?;
                let sink = core
                    .state
                    .borrow()
                    .comp_sink
                    .clone()
                    .ok_or_else(|| Error::from(E_FAIL))?;
                // SAFETY: the selection range is valid for the session; the sink lives in the session.
                let c = unsafe { ctx_comp.StartComposition(ec, &sel, &sink) }?;
                // SAFETY: as above.
                let r = unsafe { c.GetRange() }?;
                core.state.borrow_mut().composition = Some(c);
                r
            }
        };
        set_range_text(&range, ec, &frame.inline)?;
        set_input_attribute(core, ctx, ec, &range);
        select_end_of(ctx, ec, &range)?;
        show_window(core, ctx, ec, Some(&range), frame.model)
    } else {
        if let Some(c) = comp {
            // SAFETY: as above.
            let range = unsafe { c.GetRange() }?;
            set_range_text(&range, ec, "")?;
            // SAFETY: as above.
            unsafe { c.EndComposition(ec) }?;
            select_end_of(ctx, ec, &range)?;
            core.state.borrow_mut().composition = None;
        }
        show_window(core, ctx, ec, None, None)
    }
}

/// Shows the candidate window near the composition, or hides it (C-71, C-72). E-27 is queued when the caret
/// comes from somewhere other than the host (C-90). E-25 is queued when the window cannot be created.
/// Releases `core.state` borrow before all Win32/TSF/UIA calls (F-02).
fn show_window(
    core: &Rc<Core>,
    ctx: &ITfContext,
    ec: u32,
    range: Option<&ITfRange>,
    model: Option<Model>,
) -> Result<()> {
    let Some(model) = model else {
        core.window.borrow_mut().hide();
        end_list(core);
        return Ok(());
    };
    // SAFETY: a query on the live context inside the session.
    let view = unsafe { ctx.GetActiveView() }.ok();
    let host_rect = match (view.as_ref(), range) {
        (Some(v), Some(r)) => range_rect(v, ec, r),
        _ => None,
    };
    let owner = owner_window(view.as_ref());
    if publish_list(core, &model) {
        core.window.borrow_mut().hide();
        return Ok(());
    }
    let (style, mut last_good) = {
        let s = core.state.borrow();
        let st = s.cached_style.clone().unwrap_or_else(|| style_now(&s));
        (st, s.last_good)
    };
    let source = core
        .window
        .borrow_mut()
        .show(owner, model, style, host_rect, &mut last_good);
    let mut s = core.state.borrow_mut();
    s.last_good = last_good;
    match source {
        Some(CaretSource::Host) => {}
        Some(_) => s.broker.enqueue(Request::Diag {
            code: "E-27".to_string(),
            count: 1,
        }),
        None => s.broker.enqueue(Request::Diag {
            code: "E-25".to_string(),
            count: 1,
        }),
    }
    Ok(())
}

/// C-67: announces the candidate list to the UI-element manager, or updates it when it is already announced.
/// Returns true when the host draws the list itself (pbShow was FALSE), in which case the TIP draws nothing.
/// Releases `core.state` borrow before calling `BeginUIElement`/`UpdateUIElement` (F-02).
fn publish_list(core: &Core, model: &Model) -> bool {
    let existing = {
        let mut s = core.state.borrow_mut();
        let Some(mgr) = s.ui_mgr.clone() else {
            return false;
        };
        if let Some(list) = s.ui_list.as_mut() {
            *list.model.borrow_mut() = model.clone();
            Some((mgr, list.id, list.host_draws))
        } else {
            None
        }
    };
    if let Some((mgr, id, host_draws)) = existing {
        // SAFETY: the element id was returned by BeginUIElement and is ended only in `end_list`.
        let _ = unsafe { mgr.UpdateUIElement(id) };
        return host_draws;
    }
    let Some(mgr) = core.state.borrow().ui_mgr.clone() else {
        return false;
    };
    let shared = Rc::new(RefCell::new(model.clone()));
    let element: ITfCandidateListUIElement = CandidateList {
        owner_tid: core.owner_tid,
        model: shared.clone(),
        shown: Cell::new(false),
        _alive: register::Alive::new(),
    }
    .into();
    let Ok(ui): Result<ITfUIElement> = element.cast() else {
        return false;
    };
    let mut show = BOOL(1);
    let mut id = 0u32;
    // SAFETY: the element stays referenced by the manager until EndUIElement; no `core.state` borrow held.
    if unsafe { mgr.BeginUIElement(&ui, &mut show, &mut id) }.is_err() {
        return false;
    }
    let host_draws = !show.as_bool();
    core.state.borrow_mut().ui_list = Some(UiList {
        id,
        model: shared,
        host_draws,
    });
    host_draws
}

/// C-67: the candidate list closes. Ends the announcement, if there is one, outside `core.state` borrow (F-02).
fn end_list(core: &Core) {
    let args = {
        let mut s = core.state.borrow_mut();
        s.ui_list
            .take()
            .and_then(|list| s.ui_mgr.clone().map(|mgr| (mgr, list.id)))
    };
    if let Some((mgr, id)) = args {
        // SAFETY: undoes the BeginUIElement made in `publish_list`.
        let _ = unsafe { mgr.EndUIElement(id) };
    }
}

/// The preserved Ctrl+Shift+F key (C-60): toggles the script in both modes and is not passed on.
fn toggle_script(core: &Rc<Core>, ctx: &ITfContext) -> bool {
    let budget = IpcBudget::start();
    fold_foreign_edit(core);
    // fix 0006, R3: a stale policy is re-read before the decision, idle or composing.
    let reread = core.state.borrow().policy_stale;
    if reread {
        refresh_policy(core, Some(ctx));
    }
    // INV-16: where composition is not allowed the key reaches the application (returns false). R4, R5: a
    // composition in progress ends first, without learning, and its inline text stays.
    match gate_now(core, reread) {
        Gate::Decide => {}
        Gate::Pass => return false,
        Gate::PassAndEnd => {
            composition_terminated(core);
            return false;
        }
    }
    let view = {
        let mut s = core.state.borrow_mut();
        let (next, view) = {
            let Some(e) = s.engine.as_mut() else {
                return false;
            };
            let next = match e.script() {
                Script::Simplified => Script::Traditional,
                Script::Traditional => Script::Simplified,
            };
            e.set_script(next);
            (next, e.view())
        };
        s.cached_style = Some(style_now(&s));
        let broker_access = s.policy.broker;
        if broker_access != BrokerAccess::None {
            let name = match next {
                Script::Simplified => "simplified",
                Script::Traditional => "traditional",
            };
            s.broker.enqueue(Request::SetScript {
                script: name.to_string(),
            });
            // F-05 / C-60: when idle, flush SetScript immediately so it is persisted even if nothing is typed.
            if !view.composing {
                let exe = s.broker_exe.clone();
                if s.broker.ensure(broker_access, exe.as_deref(), budget) {
                    s.broker.flush(budget);
                }
            }
        }
        view
    };
    if view.composing {
        let _ = deliver(core, ctx, None, None, None, view, budget);
    }
    true
}

/// Focus left the context: reset without learning, leave the inline text in place, hide the window (C-62).
fn focus_lost(core: &Core) {
    {
        let mut s = core.state.borrow_mut();
        s.composition = None;
        s.ctx = None;
        s.cached_style = None;
        if let Some(e) = s.engine.as_mut() {
            e.reset();
        }
        s.policy_stale = true;
        s.shift = ShiftTapDetector::new();
        s.last_test_key = None;
        s.ended_at_test = None;
    }
    core.window.borrow_mut().hide();
    end_list(core);
}

fn composition_terminated(core: &Core) {
    {
        let mut s = core.state.borrow_mut();
        s.composition = None;
        s.ctx = None;
        s.cached_style = None;
        if let Some(e) = s.engine.as_mut() {
            e.reset();
        }
    }
    core.window.borrow_mut().hide();
    end_list(core);
}

// ----------------------------------------------------------------------------- COM methods

apartment_bound!(
    TextService,
    KeySink,
    ThreadSink,
    CompSink,
    CompartmentSink,
    ContextSink
);

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        self.ActivateEx(ptim, tid, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        let core = self.core.clone();
        guard(&core, || deactivate(&core))
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, ptim: Ref<ITfThreadMgr>, tid: u32, _dwflags: u32) -> Result<()> {
        let core = self.core.clone();
        let tm = ptim.ok()?.clone();
        guard(&core, || activate(&core, &tm, tid))
    }
}

/// The key event sink TSF advises with (C-59, C-60, C-62).
#[implement(ITfKeyEventSink)]
pub struct KeySink {
    core: Weak<Core>,
    _alive: register::Alive,
}

impl KeySink {
    fn live(&self) -> Option<Rc<Core>> {
        self.core.upgrade()
    }
}

impl ITfKeyEventSink_Impl for KeySink_Impl {
    fn OnSetFocus(&self, fforeground: BOOL) -> Result<()> {
        let Some(core) = self.live() else {
            return Ok(());
        };
        guard(&core, || {
            if !fforeground.as_bool() {
                focus_lost(&core);
            }
            Ok(())
        })
    }

    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let Some(core) = self.live() else {
            return Ok(BOOL(0));
        };
        let ctx = pic.ok().ok().cloned();
        let vk = wparam.0 as u16;
        let eaten = guard(&core, || {
            let eaten = test_key(&core, ctx.as_ref(), vk, lparam.0);
            if !eaten {
                // Strict TSF hosts (e.g. Qt/LINE, Chromium) do not call OnKeyDown when OnTestKeyDown
                // returns FALSE. Feed the Shift tap detector here and deduplicate against OnKeyDown.
                if let Some(c) = ctx.as_ref() {
                    let budget = IpcBudget::start();
                    feed_shift(&core, c, raw_event(vk, true, lparam.0), budget);
                    core.state.borrow_mut().last_test_key = Some((vk, true, lparam.0));
                }
            } else {
                core.state.borrow_mut().last_test_key = None;
            }
            Ok(eaten)
        });
        Ok(BOOL::from(eaten.unwrap_or(false)))
    }

    fn OnTestKeyUp(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let Some(core) = self.live() else {
            return Ok(BOOL(0));
        };
        let ctx = pic.ok().ok().cloned();
        let vk = wparam.0 as u16;
        let _ = guard(&core, || {
            // R7: a key up ends any pending record (strict hosts send key up here, not to OnKeyUp).
            clear_ended_at_test(&core);
            // OnTestKeyUp always returns FALSE (Shift is never eaten), so strict TSF hosts never call
            // OnKeyUp. Feed the Shift tap detector here and deduplicate against OnKeyUp.
            if let Some(c) = ctx.as_ref() {
                let budget = IpcBudget::start();
                feed_shift(&core, c, raw_event(vk, false, lparam.0), budget);
                core.state.borrow_mut().last_test_key = Some((vk, false, lparam.0));
            }
            Ok(())
        });
        Ok(BOOL(0))
    }

    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let Some(core) = self.live() else {
            return Ok(BOOL(0));
        };
        let ctx = pic.ok()?.clone();
        let eaten = guard(&core, || {
            Ok(key_down(&core, &ctx, wparam.0 as u16, lparam.0))
        });
        Ok(BOOL::from(eaten.unwrap_or(false)))
    }

    fn OnKeyUp(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let Some(core) = self.live() else {
            return Ok(BOOL(0));
        };
        let ctx = pic.ok()?.clone();
        let _ = guard(&core, || {
            key_up(&core, &ctx, wparam.0 as u16, lparam.0);
            Ok(())
        });
        Ok(BOOL(0))
    }

    fn OnPreservedKey(
        &self,
        pic: Ref<ITfContext>,
        rguid: *const windows::core::GUID,
    ) -> Result<BOOL> {
        let Some(core) = self.live() else {
            return Ok(BOOL(0));
        };
        // SAFETY: TSF passes a valid GUID pointer for the call.
        let guid = unsafe { rguid.as_ref() }.copied();
        let ctx = pic.ok()?.clone();
        let handled = guard(&core, || {
            if core.poisoned.get() || guid != Some(GUID_PRESERVED_KEY_SCRIPT) {
                return Ok(false);
            }
            Ok(toggle_script(&core, &ctx))
        });
        Ok(BOOL::from(handled.unwrap_or(false)))
    }
}

/// The thread manager sink: focus changes re-derive the policy (C-58) and reset the engine (C-62).
#[implement(ITfThreadMgrEventSink)]
pub struct ThreadSink {
    core: Weak<Core>,
    _alive: register::Alive,
}

impl ITfThreadMgrEventSink_Impl for ThreadSink_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> Result<()> {
        crate::com_guard(|| Ok(()))
    }

    fn OnUninitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> Result<()> {
        crate::com_guard(|| Ok(()))
    }

    fn OnSetFocus(
        &self,
        pdimfocus: Ref<ITfDocumentMgr>,
        _pdimprevfocus: Ref<ITfDocumentMgr>,
    ) -> Result<()> {
        let Some(core) = self.core.upgrade() else {
            return Ok(());
        };
        if core.poisoned.get() {
            return Ok(());
        }
        guard(&core, || {
            let ctx = match pdimfocus.ok() {
                // SAFETY: a query on the document manager TSF passed in.
                Ok(d) => unsafe { d.GetTop() }.ok(),
                Err(_) => None,
            };
            focus_lost(&core);
            if let Some(c) = ctx.as_ref() {
                advise_context_sinks(&core, c);
            } else {
                unadvise_context_sinks(&core);
            }
            refresh_policy(&core, ctx.as_ref());
            Ok(())
        })
    }

    fn OnPushContext(&self, pic: Ref<ITfContext>) -> Result<()> {
        let Some(core) = self.core.upgrade() else {
            return Ok(());
        };
        if core.poisoned.get() {
            return Ok(());
        }
        let ctx = pic.ok().ok().cloned();
        guard(&core, || {
            context_changed(&core, ctx.as_ref(), false);
            Ok(())
        })
    }

    fn OnPopContext(&self, pic: Ref<ITfContext>) -> Result<()> {
        let Some(core) = self.core.upgrade() else {
            return Ok(());
        };
        if core.poisoned.get() {
            return Ok(());
        }
        let ctx = pic.ok().ok().cloned();
        guard(&core, || {
            context_changed(&core, ctx.as_ref(), true);
            Ok(())
        })
    }
}

/// Context layout and edit sink: repositions the candidate window when the host scrolls, moves, or
/// resizes mid-composition (C-58, C-72, F-06).
#[implement(ITfTextLayoutSink, ITfTextEditSink)]
pub struct ContextSink {
    core: Weak<Core>,
    _alive: register::Alive,
}

impl ITfTextLayoutSink_Impl for ContextSink_Impl {
    fn OnLayoutChange(
        &self,
        pic: Ref<ITfContext>,
        _lcode: TfLayoutCode,
        _pview: Ref<ITfContextView>,
    ) -> Result<()> {
        let Some(core) = self.core.upgrade() else {
            return Ok(());
        };
        if core.poisoned.get() {
            return Ok(());
        }
        let Ok(ctx) = pic.ok().cloned() else {
            return Ok(());
        };
        let _ = guard(&core, || {
            let (tid, comp, model) = {
                let s = core.state.borrow();
                let Some(comp) = s.composition.clone() else {
                    return Ok(());
                };
                let Some(e) = s.engine.as_ref() else {
                    return Ok(());
                };
                let view = e.view();
                if !view.composing || view.candidates.is_empty() {
                    return Ok(());
                }
                (s.tid, comp, Model::of(&view))
            };
            let core2 = core.clone();
            let ctx2 = ctx.clone();
            let _ = edit::run(&ctx, tid, true, move |ec| {
                // SAFETY: `comp` is live in this context during the read-only edit session `ec`.
                let range = unsafe { comp.GetRange() }.ok();
                show_window(&core2, &ctx2, ec, range.as_ref(), Some(model))
            });
            Ok(())
        });
        Ok(())
    }
}

impl ITfTextEditSink_Impl for ContextSink_Impl {
    fn OnEndEdit(
        &self,
        pic: Ref<ITfContext>,
        _ecreadonly: u32,
        _peditrecord: Ref<ITfEditRecord>,
    ) -> Result<()> {
        let Some(core) = self.core.upgrade() else {
            return Ok(());
        };
        if core.poisoned.get() {
            return Ok(());
        }
        let ctx = pic.ok().ok();
        guard(&core, || {
            // SEC-01: a foreign edit or selection change in a single-context host marks the policy stale (R2). The
            // TIP's own write sessions do not (R1): TSF reports them here too, and InWriteSession tells them apart.
            if marks_stale(ended_own_write(&core, ctx)) {
                mark_stale(&core);
            }
            Ok(())
        })
    }
}

/// The composition sink: the host may end a composition at any time (C-62).
#[implement(ITfCompositionSink)]
pub struct CompSink {
    core: Weak<Core>,
    _alive: register::Alive,
}

impl ITfCompositionSink_Impl for CompSink_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _pcomposition: Ref<ITfComposition>,
    ) -> Result<()> {
        if let Some(core) = self.core.upgrade() {
            if core.poisoned.get() {
                return Ok(());
            }
            let _ = guard(&core, || {
                composition_terminated(&core);
                Ok(())
            });
        }
        Ok(())
    }
}

// ----------------------------------------------------------------------------- compartments (C-64)

/// The compartment event sink (C-64). A change made by the system is applied to the engine.
#[implement(ITfCompartmentEventSink)]
pub struct CompartmentSink {
    core: Weak<Core>,
    _alive: register::Alive,
}

impl ITfCompartmentEventSink_Impl for CompartmentSink_Impl {
    fn OnChange(&self, rguid: *const GUID) -> Result<()> {
        let Some(core) = self.core.upgrade() else {
            return Ok(());
        };
        if core.poisoned.get() {
            return Ok(());
        }
        // SAFETY: TSF passes the GUID of the compartment that changed, or null.
        let guid = unsafe { rguid.as_ref() }.copied();
        let _ = guard(&core, || {
            compartment_changed(&core, guid);
            Ok(())
        });
        Ok(())
    }
}

/// Applies a change of the OPENCLOSE or INPUTMODE_CONVERSION compartment (C-64). A read that fails changes nothing.
fn compartment_changed(core: &Rc<Core>, guid: Option<GUID>) {
    let (open_c, mode_c) = {
        let s = core.state.borrow();
        let Some(c) = s.compartments.as_ref() else {
            return;
        };
        (c.open.clone(), c.mode.clone())
    };
    if guid == Some(GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) {
        if let Some(v) = compartment::read(&open_c) {
            set_open(core, compartment::is_open(&v));
        }
    } else if guid == Some(GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION)
        && let Some(v) = compartment::read(&mode_c)
    {
        set_chinese(core, compartment::is_chinese(&v));
    }
}

/// C-64: a closed IME ends its composition (no learning, C-62) and eats no keys until it opens again.
fn set_open(core: &Rc<Core>, open: bool) {
    let mut s = core.state.borrow_mut();
    if s.ime_open == open {
        return;
    }
    s.ime_open = open;
    drop(s);
    if !open {
        composition_terminated(core);
    }
}

/// C-64 and C-17: the system changed the conversion mode. A composition in progress commits its inline text first
/// (without learning), then the engine takes the new mode.
fn set_chinese(core: &Rc<Core>, native: bool) {
    let want = if native {
        InputMode::Chinese
    } else {
        InputMode::English
    };
    let (ctx, out, view) = {
        let mut s = core.state.borrow_mut();
        let ctx = s.ctx.clone();
        let Some(e) = s.engine.as_mut() else {
            return;
        };
        if e.mode() == want {
            return;
        }
        let out = if e.view().composing {
            Some(e.handle_key(&KeyEvent {
                key: Key::ShiftTap,
                shift: false,
                ctrl: false,
                alt: false,
            }))
        } else {
            None
        };
        e.set_mode(want);
        let view = e.view();
        (ctx, out, view)
    };
    if let (Some(ctx), Some(out)) = (ctx, out) {
        let _ = deliver(
            core,
            &ctx,
            out.commit,
            out.learn,
            out.forget,
            view,
            IpcBudget::start(),
        );
    }
}

/// C-64: writes the conversion mode compartment after the engine's mode changed by a Shift tap, so the system and
/// the TIP agree. Runs outside any borrow, because the write notifies the sink synchronously.
fn sync_mode_compartment(core: &Rc<Core>) {
    let (mode_c, tid, want) = {
        let s = core.state.borrow();
        let (Some(c), Some(e)) = (s.compartments.as_ref(), s.engine.as_ref()) else {
            return;
        };
        (c.mode.clone(), s.tid, e.mode() == InputMode::Chinese)
    };
    let current = compartment::read(&mode_c).map(|v| compartment::is_chinese(&v));
    if current != Some(want) {
        let _ = compartment::write_mode(&mode_c, tid, want);
    }
}

// ----------------------------------------------------------------------------- display attributes (C-61)

/// The TSF atom for a GUID (ITfCategoryMgr::RegisterGUID), or None when the category manager is unavailable.
fn category_atom(guid: &GUID) -> Option<u32> {
    // SAFETY: creates the TSF category manager in-process; the class id is a static.
    let mgr: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }.ok()?;
    // SAFETY: the GUID pointer is valid for the call.
    unsafe { mgr.RegisterGUID(guid) }.ok()
}

/// C-61: the inline composition carries the input attribute (dotted underline). A host that refuses the property
/// keeps the plain text; that does not fail the composition.
fn set_input_attribute(core: &Core, ctx: &ITfContext, ec: u32, range: &ITfRange) {
    let Some(atom) = core.state.borrow().attr_atom else {
        return;
    };
    // SAFETY: the context is live inside the session `ec`.
    let Ok(prop) = (unsafe { ctx.GetProperty(&GUID_PROP_ATTRIBUTE) }) else {
        return;
    };
    let var = compartment::variant_i4(atom as i32);
    // SAFETY: the range and the variant are valid for the session.
    let _ = unsafe { prop.SetValue(ec, range, &var) };
}

impl ITfDisplayAttributeProvider_Impl for TextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        crate::com_guard(|| Ok(display::Enumerator::new().into()))
    }

    fn GetDisplayAttributeInfo(&self, guid: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        crate::com_guard(|| {
            // SAFETY: TSF passes a valid GUID pointer, or null.
            let wanted = unsafe { guid.as_ref() }.copied();
            if wanted == Some(display::DISPLAY_ATTRIBUTE_INPUT) {
                Ok(display::Info::new().into())
            } else {
                Err(Error::from(E_INVALIDARG))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> Core {
        Core {
            owner_tid: crate::current_thread_id(),
            poisoned: Cell::new(false),
            foreign_edit: Cell::new(false),
            state: RefCell::new(Session::new()),
            window: RefCell::new(CandidateWindow::new()),
        }
    }

    #[test]
    fn a_panic_on_the_click_path_poisons_the_instance_and_is_contained() {
        // The click handler runs its body through `guard` (C-68): a panic returns E_FAIL instead of unwinding,
        // poisons the instance (E-24), and leaves the state free to borrow.
        let core = core();
        let result = guard(&core, || -> Result<()> { panic!("click handler fails") });
        assert!(result.is_err());
        assert!(core.poisoned.get());
        assert!(core.state.try_borrow_mut().is_ok());
    }

    #[test]
    fn a_normal_click_path_result_is_passed_through_and_does_not_poison() {
        let core = core();
        assert!(guard(&core, || Ok(3)).is_ok_and(|v| v == 3));
        assert!(!core.poisoned.get());
    }

    #[test]
    fn sec13_cross_thread_guard_returns_wrong_thread() {
        let mut core = core();
        core.owner_tid = core.owner_tid.wrapping_add(1);
        let err = guard(&core, || Ok(())).unwrap_err();
        assert_eq!(err.code(), windows::Win32::Foundation::RPC_E_WRONG_THREAD);
        assert!(!core.poisoned.get());
    }

    #[test]
    fn a_refused_scope_read_keeps_the_policy_stale() {
        // C-93 and E-26: the previous policy stays and stays stale, so no key is eaten until a read succeeds.
        assert_eq!(scope_decision(None), ScopeDecision::KeepStale);
    }

    #[test]
    fn a_read_that_ran_applies_its_scopes() {
        use rpy_core::{ScopeKind, ScopeQuery, scopes_from_query};
        // A failed read that ran is Private; an absent property is an ordinary field (no scopes).
        assert_eq!(
            scope_decision(Some(scopes_from_query(ScopeQuery::Failed))),
            ScopeDecision::Apply(vec![ScopeKind::Private])
        );
        assert_eq!(
            scope_decision(Some(scopes_from_query(ScopeQuery::NotSet))),
            ScopeDecision::Apply(Vec::new())
        );
        assert_eq!(
            scope_decision(Some(scopes_from_query(ScopeQuery::Read(&[31])))),
            ScopeDecision::Apply(vec![ScopeKind::Password])
        );
    }

    #[test]
    fn a_session_the_tip_wrote_leaves_the_policy_fresh() {
        // fix 0006, R1: InWriteSession with the TIP's client id is TRUE for the TIP's own edit session.
        assert!(!marks_stale(Ok(BOOL(1))));
    }

    #[test]
    fn a_foreign_session_marks_the_policy_stale() {
        // R2: a session the TIP did not write is a foreign change.
        assert!(marks_stale(Ok(BOOL(0))));
    }

    #[test]
    fn a_failure_to_tell_whose_session_it_was_marks_the_policy_stale() {
        // R2: any failure to tell counts as a foreign change, so a foreign change is never missed.
        assert!(marks_stale(Err(Error::from(E_FAIL))));
    }

    #[test]
    fn a_key_is_decided_only_while_composition_is_allowed_and_fresh() {
        // Every row: (composing, policy allows composition, IME open, policy stale, re-read) -> gate.
        assert_eq!(gate(false, true, true, false, false), Gate::Decide);
        assert_eq!(gate(true, true, true, false, false), Gate::Decide);
        assert_eq!(gate(true, true, true, false, true), Gate::Decide);
        // Idle and not allowed: the key passes and there is no composition to end.
        assert_eq!(gate(false, false, true, false, false), Gate::Pass);
        assert_eq!(gate(false, true, false, false, false), Gate::Pass);
        assert_eq!(gate(false, true, true, true, true), Gate::Pass);
    }

    #[test]
    fn a_disallowed_result_ends_a_composition_only_after_a_stale_reread() {
        // R4, R5 (fix 0006 §10): a stale policy re-read during a composition that disallows it, or is refused, ends
        // the composition. A closed IME does not: set_open already ended it (C-64).
        assert_eq!(gate(true, false, true, false, true), Gate::PassAndEnd);
        assert_eq!(gate(true, true, true, true, true), Gate::PassAndEnd);
        assert_eq!(gate(true, false, false, false, true), Gate::PassAndEnd);
        assert_eq!(gate(true, true, false, false, true), Gate::Pass);
        // A fresh policy that disallows composition is not re-read here, so the composition is left alone.
        assert_eq!(gate(true, false, true, false, false), Gate::Pass);
        assert_eq!(gate(true, true, true, true, false), Gate::Pass);
    }

    #[test]
    fn the_keystroke_that_ended_a_composition_is_answered_once_by_its_key_down() {
        // R7: the OnKeyDown of the same keystroke (same vk and lparam) takes the record, once.
        let core = core();
        note_ended_at_test(&core, 0x49, 7);
        assert!(take_ended_at_test(&core, 0x49, 7));
        assert!(!take_ended_at_test(&core, 0x49, 7));
    }

    #[test]
    fn another_keystroke_clears_the_record_before_it_can_be_used() {
        let core = core();
        note_ended_at_test(&core, 0x49, 7);
        // Another keystroke's OnTestKeyDown ends the record. A later OnKeyDown of the old keystroke is not refused.
        clear_ended_at_test_unless(&core, 0x48, 9);
        assert!(!take_ended_at_test(&core, 0x49, 7));
    }

    #[test]
    fn the_same_keystroke_keeps_the_record_on_a_repeated_test() {
        let core = core();
        note_ended_at_test(&core, 0x49, 7);
        clear_ended_at_test_unless(&core, 0x49, 7);
        assert!(take_ended_at_test(&core, 0x49, 7));
    }

    #[test]
    fn an_auto_repeat_or_a_key_down_of_another_key_is_not_refused_and_clears_the_record() {
        // Auto-repeat has the repeat bit (bit 30) set in lparam, so it is another keystroke for the record.
        let core = core();
        note_ended_at_test(&core, 0x49, 7);
        assert!(!take_ended_at_test(&core, 0x49, 7 | (1 << 30)));
        assert!(!take_ended_at_test(&core, 0x49, 7));
        note_ended_at_test(&core, 0x49, 7);
        assert!(!take_ended_at_test(&core, 0x48, 7));
        assert!(!take_ended_at_test(&core, 0x49, 7));
    }

    #[test]
    fn key_up_focus_loss_and_deactivation_clear_the_record() {
        let core = core();
        note_ended_at_test(&core, 0x49, 7);
        clear_ended_at_test(&core);
        assert!(!take_ended_at_test(&core, 0x49, 7));
    }

    #[test]
    fn a_foreign_change_seen_while_the_state_is_borrowed_is_kept_for_the_next_decision() {
        // R2: the state is borrowed, so the change cannot be written to it now. It is recorded on Core, and the
        // next decision folds it in. Nothing is lost.
        let core = core();
        core.state.borrow_mut().policy_stale = false;
        let held = core.state.borrow_mut();
        mark_stale(&core);
        fold_foreign_edit(&core);
        assert!(
            core.foreign_edit.get(),
            "the flag stays while the state is borrowed"
        );
        drop(held);
        fold_foreign_edit(&core);
        assert!(!core.foreign_edit.get());
        assert!(core.state.borrow().policy_stale);
    }

    #[test]
    fn a_foreign_change_with_a_free_state_marks_the_policy_stale_at_once() {
        let core = core();
        core.state.borrow_mut().policy_stale = false;
        mark_stale(&core);
        assert!(!core.foreign_edit.get());
        assert!(core.state.borrow().policy_stale);
    }

    #[test]
    fn fix0007_a_null_with_a_success_code_is_absent_and_an_error_is_failed() {
        // R5: "no focus" (S_OK or S_FALSE with null) is not an error.
        assert_eq!(answer::<u32>(Err(Error::empty())), Answer::Absent);
        assert_eq!(
            answer::<u32>(Err(Error::from(windows::Win32::Foundation::S_FALSE))),
            Answer::Absent
        );
        assert_eq!(answer::<u32>(Err(Error::from(E_FAIL))), Answer::Failed);
        assert_eq!(answer(Ok(3u32)), Answer::Found(3));
    }

    #[test]
    fn fix0007_r3_a_push_or_pop_on_a_document_without_focus_changes_nothing() {
        let found = |v: u32| -> Answer<u32> { Answer::Found(v) };
        // R3: the context's document is not the focused one, or no document has focus.
        assert_eq!(change_of(&found(1), &found(2)), Change::Elsewhere);
        assert_eq!(change_of(&Answer::Absent, &found(2)), Change::Elsewhere);
    }

    #[test]
    fn fix0007_r4_a_push_or_pop_on_the_focused_document_is_a_context_change() {
        let found = |v: u32| -> Answer<u32> { Answer::Found(v) };
        assert_eq!(change_of(&found(1), &found(1)), Change::Focused);
    }

    #[test]
    fn fix0007_r5_unknown_focus_or_owner_fails_closed() {
        let found = |v: u32| -> Answer<u32> { Answer::Found(v) };
        assert_eq!(change_of(&Answer::Failed, &found(2)), Change::Unknown);
        assert_eq!(change_of(&found(1), &Answer::Failed), Change::Unknown);
        assert_eq!(change_of(&found(1), &Answer::Absent), Change::Unknown);
        assert_eq!(
            change_of::<u32>(&Answer::Absent, &Answer::Absent),
            Change::Unknown
        );
        assert_eq!(
            change_of::<u32>(&Answer::Absent, &Answer::Failed),
            Change::Unknown
        );
    }

    #[test]
    fn fix0007_r4_the_top_is_taken_from_get_top_unless_it_is_the_popped_context() {
        // Not the popped context: GetTop is the top.
        assert_eq!(
            pick_top(Answer::Found(2u32), Some(&1), || Answer::Failed),
            Answer::Found(2)
        );
        // A push has no popped context.
        assert_eq!(
            pick_top(Answer::Found(5u32), None, || Answer::Failed),
            Answer::Found(5)
        );
        assert_eq!(
            pick_top(Answer::Absent, Some(&1u32), || Answer::Failed),
            Answer::Absent
        );
        assert_eq!(
            pick_top(Answer::Failed, Some(&1u32), || Answer::Failed),
            Answer::Failed
        );
    }

    #[test]
    fn fix0007_r4_a_popped_context_still_on_top_is_skipped_by_identity() {
        // The popped context (1) is still reported on top; the one left in the stack is the new top.
        assert_eq!(
            pick_top(Answer::Found(1u32), Some(&1), || Answer::Found(vec![1, 2])),
            Answer::Found(2)
        );
        // Nothing left: the TIP behaves as on losing focus.
        assert_eq!(
            pick_top(Answer::Found(1u32), Some(&1), || Answer::Found(vec![1])),
            Answer::Absent
        );
        // Two left: the order is not known, so the answer is not trusted (R5).
        assert_eq!(
            pick_top(Answer::Found(1u32), Some(&1), || Answer::Found(vec![
                1, 2, 3
            ])),
            Answer::Failed
        );
        assert_eq!(
            pick_top(Answer::Found(1u32), Some(&1), || Answer::Failed),
            Answer::Failed
        );
        assert_eq!(
            pick_top(Answer::Found(1u32), Some(&1), || Answer::Absent),
            Answer::Absent
        );
    }

    #[test]
    fn fix0007_r2_sinks_on_the_key_context_stay_and_any_other_state_moves_them() {
        // Feedback item 2: only the same known context keeps the sinks where they are.
        assert!(!sinks_need_move(Some(&1u32), Some(&1u32)));
        assert!(sinks_need_move(Some(&1u32), Some(&2u32)));
        assert!(sinks_need_move(None, Some(&1u32)));
        assert!(sinks_need_move(Some(&1u32), None));
        assert!(sinks_need_move::<u32>(None, None));
    }

    #[test]
    fn fix0007_r2_a_failed_advise_is_never_recorded_as_success() {
        // Feedback item 3: both sinks must be advised, and the identity must be known.
        assert_eq!(advised_context(true, Some(1u32)), Some(1));
        assert_eq!(advised_context(false, Some(1u32)), None);
        assert_eq!(advised_context(true, None::<u32>), None);
    }

    #[test]
    fn fix0007_r2_unadvising_clears_the_recorded_context() {
        // Feedback item 3: the record goes with the sinks, so a later key compares against nothing.
        let core = core();
        let key: ITfKeyEventSink = KeySink {
            core: Weak::new(),
            _alive: register::Alive::new(),
        }
        .into();
        let id: IUnknown = key.cast().expect("every COM object is an IUnknown");
        core.state.borrow_mut().sink_ctx = Some(id);
        unadvise_context_sinks(&core);
        assert!(core.state.borrow().sink_ctx.is_none());
    }
}
