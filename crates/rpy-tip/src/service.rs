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
    CompositionView, Engine, InputMode, Key, KeyEvent, KeyOutcome, LexiconSet, LexiconSource,
    Script, ScriptConverter, Syllable,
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
    ITfContext, ITfContextComposition, ITfDisplayAttributeInfo, ITfDisplayAttributeProvider,
    ITfDisplayAttributeProvider_Impl, ITfDocumentMgr, ITfKeyEventSink, ITfKeyEventSink_Impl,
    ITfKeystrokeMgr, ITfRange, ITfSource, ITfTextInputProcessor, ITfTextInputProcessor_Impl,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfThreadMgr, ITfThreadMgrEventSink,
    ITfThreadMgrEventSink_Impl, ITfThreadMgrEx, ITfUIElement, ITfUIElementMgr, TF_MOD_CONTROL,
    TF_MOD_SHIFT, TF_PRESERVEDKEY, TF_SD_READONLY, TF_TMAE_SECUREMODE,
};
use windows::core::{BOOL, Error, GUID, HSTRING, Interface, Ref, Result, implement};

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
pub struct Core {
    pub poisoned: Cell<bool>,
    pub state: RefCell<Session>,
}

/// Everything one activation holds. Nothing here is touched while a host edit session is running unless the
/// session's own closure borrows it, so no borrow is held across a call that can re-enter.
pub struct Session {
    tid: u32,
    thread_mgr: Option<ITfThreadMgr>,
    key_sink: Option<ITfKeystrokeMgr>,
    key_advised: bool,
    thread_cookie: Option<(ITfSource, u32)>,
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
    policy: HostPolicy,
    policy_stale: bool,
    /// C-64: the OPENCLOSE compartment. A closed IME eats no keys.
    ime_open: bool,
    identity: Option<ProcessIdentity>,
    secure: bool,
    system: Option<Arc<dyn LexiconSource>>,
    converter: Option<Arc<dyn ScriptConverter>>,
    user_layer: Option<Arc<dyn LexiconSource>>,
    window: CandidateWindow,
    broker: BrokerLink,
    shift: ShiftTapDetector,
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
            user_layer: None,
            window: CandidateWindow::new(),
            broker: BrokerLink::new(),
            shift: ShiftTapDetector::new(),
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
                poisoned: Cell::new(false),
                state: RefCell::new(Session::new()),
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

/// Runs `f` under `catch_unwind` (C-68). A caught panic poisons the instance and returns `E_FAIL`.
fn guard<T>(core: &Core, f: impl FnOnce() -> Result<T>) -> Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => {
            poison(core);
            Err(Error::from(E_FAIL))
        }
    }
}

/// E-24: the instance resets, hides its window and passes keys through from now on. It only tries to borrow
/// the state, since a panic can happen while it is borrowed.
fn poison(core: &Core) {
    core.poisoned.set(true);
    if let Ok(mut s) = core.state.try_borrow_mut() {
        s.composition = None;
        s.window.hide();
        if let Some(e) = s.engine.as_mut() {
            e.reset();
        }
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
    let source: ITfSource = ptim.cast()?;
    let thread_sink: ITfThreadMgrEventSink = ThreadSink {
        core: Rc::downgrade(core),
        _alive: register::Alive::new(),
    }
    .into();
    // SAFETY: the interface id and the sink are valid for the call.
    let cookie = unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink)? };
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
    s.broker_exe = dir.as_deref().map(broker_exe_for);
    s.pending_diag = system
        .failures
        .into_iter()
        .chain(settings.failures)
        .collect();
    let weak = Rc::downgrade(core);
    s.window.set_click_handler(Box::new(move |c| {
        if let Some(core) = weak.upgrade() {
            on_click(&core, c);
        }
    }));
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
        let learning = s.policy.learning;
        let Some(e) = s.engine.as_mut() else {
            return;
        };
        let out = match c {
            Click::Candidate(i) => e.select(i),
            Click::Prev => e.page(false),
            Click::Next => e.page(true),
        };
        let view = e.view();
        queue_learning(&mut s, &out, learning);
        (ctx, out, view)
    };
    let _ = deliver(core, &ctx, out.commit, view, budget);
}

fn deactivate(core: &Rc<Core>) -> Result<()> {
    let (keystroke, tid, key_advised, preserved, thread_cookie) = {
        let mut s = core.state.borrow_mut();
        s.composition = None;
        s.ctx = None;
        s.window.hide();
        end_list(&mut s);
        s.broker.disconnect();
        (
            s.key_sink.take(),
            s.tid,
            std::mem::take(&mut s.key_advised),
            std::mem::take(&mut s.preserved),
            s.thread_cookie.take(),
        )
    };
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
    let mut s = core.state.borrow_mut();
    s.thread_mgr = None;
    s.comp_sink = None;
    s.compartment_sink = None;
    s.ime_open = true;
    s.engine = None;
    s.user_layer = None;
    s.window = CandidateWindow::new();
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
    let read_only = ctx
        .and_then(|c| unsafe { c.GetStatus() }.ok())
        .is_some_and(|st| st.dwDynamicFlags & TF_SD_READONLY != 0);
    let tid = core.state.borrow().tid;
    let scopes = match ctx {
        Some(c) => match scope_decision(input_scope::read_scopes(c, tid)) {
            ScopeDecision::Apply(scopes) => scopes,
            ScopeDecision::KeepStale => {
                core.state.borrow_mut().policy_stale = true;
                return;
            }
        },
        None => Vec::new(),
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
    let learn = s.config.learning && s.policy.learning;
    if let Some(e) = s.engine.as_mut() {
        e.set_learning(learn);
    }
}

// ----------------------------------------------------------------------------- broker (C-65)

/// Connects under the policy when a composition starts, sends the pending diagnostics, and refreshes the user
/// layer when the broker changed it (C-47). Every IPC call takes its time from the key press's `budget` (C-65).
fn prepare_broker(core: &Core, budget: IpcBudget) {
    let mut guard_state = core.state.borrow_mut();
    let s = &mut *guard_state;
    if s.policy.broker == BrokerAccess::None {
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
fn test_key(core: &Core, ctx: Option<&ITfContext>, vk: u16, lparam: isize) -> bool {
    if core.poisoned.get() {
        return false;
    }
    let Some(key) = keymap::key_event(vk, current_mods(), printable(vk, lparam)) else {
        return false;
    };
    if core.state.borrow().policy_stale
        && let Some(c) = ctx
    {
        refresh_policy(core, Some(c));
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
    let (out, view) = {
        let mut s = core.state.borrow_mut();
        if !s.policy.composition || !s.ime_open || s.policy_stale {
            return;
        }
        let learning = s.policy.learning;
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
        queue_learning(&mut s, &out, learning);
        (out, view)
    };
    let _ = deliver(core, ctx, out.commit, view, budget);
    sync_mode_compartment(core);
}

/// Handles a key down. Returns true when the key is eaten. The key press's IPC budget starts here (C-65).
fn key_down(core: &Rc<Core>, ctx: &ITfContext, vk: u16, lparam: isize) -> bool {
    if core.poisoned.get() {
        return false;
    }
    let budget = IpcBudget::start();
    let raw = raw_event(vk, true, lparam);
    feed_shift(core, ctx, raw, budget);
    let Some(key) = keymap::key_event(vk, current_mods(), printable(vk, lparam)) else {
        return false;
    };
    let idle = core
        .state
        .borrow()
        .engine
        .as_ref()
        .is_none_or(|e| !e.view().composing);
    if idle {
        let stale = core.state.borrow().policy_stale;
        if stale {
            refresh_policy(core, Some(ctx));
        }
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
        let learning = s.policy.learning;
        queue_learning(&mut s, &out, learning);
        (out, view)
    };
    let (out, view) = decided;
    let handled = out.handled;
    match deliver(core, ctx, out.commit, view, budget) {
        Ok(()) => handled,
        Err(()) => false,
    }
}

/// Handles a key up. Shift taps are detected on the up edge too (C-89). The key itself is never eaten.
fn key_up(core: &Rc<Core>, ctx: &ITfContext, vk: u16, lparam: isize) {
    if core.poisoned.get() {
        return;
    }
    let budget = IpcBudget::start();
    feed_shift(core, ctx, raw_event(vk, false, lparam), budget);
}

/// Queues the learn and forget records of an outcome when the host policy allows learning (C-63).
fn queue_learning(s: &mut Session, out: &KeyOutcome, learning: bool) {
    if !learning {
        return;
    }
    if let Some(l) = out.learn.as_ref() {
        s.broker.enqueue(Request::Learn { record: wire(l) });
    }
    if let Some(f) = out.forget.as_ref() {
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
/// through (C-61). The learn records are flushed within the key press's `budget` (C-65).
fn deliver(
    core: &Rc<Core>,
    ctx: &ITfContext,
    commit: Option<String>,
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
            core.state.borrow_mut().broker.flush(budget);
            Ok(())
        }
        Err(_) => {
            // E-26: the host refused the write. Reset, hide, and let the key through.
            let mut s = core.state.borrow_mut();
            s.composition = None;
            s.window.hide();
            end_list(&mut s);
            if let Some(e) = s.engine.as_mut() {
                e.reset();
            }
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
fn show_window(
    core: &Rc<Core>,
    ctx: &ITfContext,
    ec: u32,
    range: Option<&ITfRange>,
    model: Option<Model>,
) -> Result<()> {
    let Some(model) = model else {
        let mut s = core.state.borrow_mut();
        s.window.hide();
        end_list(&mut s);
        return Ok(());
    };
    // SAFETY: a query on the live context inside the session.
    let view = unsafe { ctx.GetActiveView() }.ok();
    let host_rect = match (view.as_ref(), range) {
        (Some(v), Some(r)) => range_rect(v, ec, r),
        _ => None,
    };
    let owner = owner_window(view.as_ref());
    let mut s = core.state.borrow_mut();
    if publish_list(&mut s, &model) {
        s.window.hide();
        return Ok(());
    }
    let style = style_now(&s);
    let Session {
        window, last_good, ..
    } = &mut *s;
    let source = window.show(owner, model, style, host_rect, last_good);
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
fn publish_list(s: &mut Session, model: &Model) -> bool {
    let Some(mgr) = s.ui_mgr.clone() else {
        return false;
    };
    if let Some(list) = s.ui_list.as_mut() {
        *list.model.borrow_mut() = model.clone();
        // SAFETY: the element id was returned by BeginUIElement and is ended only in `end_list`.
        let _ = unsafe { mgr.UpdateUIElement(list.id) };
        return list.host_draws;
    }
    let shared = Rc::new(RefCell::new(model.clone()));
    let element: ITfCandidateListUIElement = CandidateList {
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
    // SAFETY: the element stays referenced by the manager until EndUIElement; the out pointers are locals.
    if unsafe { mgr.BeginUIElement(&ui, &mut show, &mut id) }.is_err() {
        return false;
    }
    let host_draws = !show.as_bool();
    s.ui_list = Some(UiList {
        id,
        model: shared,
        host_draws,
    });
    host_draws
}

/// C-67: the candidate list closes. Ends the announcement, if there is one.
fn end_list(s: &mut Session) {
    if let Some(list) = s.ui_list.take()
        && let Some(mgr) = s.ui_mgr.clone()
    {
        // SAFETY: undoes the BeginUIElement made in `publish_list`.
        let _ = unsafe { mgr.EndUIElement(list.id) };
    }
}

/// The preserved Ctrl+Shift+F key (C-60): toggles the script in both modes and is not passed on.
fn toggle_script(core: &Rc<Core>, ctx: &ITfContext) -> bool {
    let view = {
        let mut s = core.state.borrow_mut();
        // INV-16: where composition is not allowed the key reaches the application (returns false).
        if !s.policy.composition || !s.ime_open || s.policy_stale {
            return false;
        }
        let Some(e) = s.engine.as_mut() else {
            return false;
        };
        let next = match e.script() {
            Script::Simplified => Script::Traditional,
            Script::Traditional => Script::Simplified,
        };
        e.set_script(next);
        let view = e.view();
        let allowed = s.policy.broker != BrokerAccess::None;
        if allowed {
            let name = match next {
                Script::Simplified => "simplified",
                Script::Traditional => "traditional",
            };
            s.broker.enqueue(Request::SetScript {
                script: name.to_string(),
            });
        }
        view
    };
    if view.composing {
        let _ = deliver(core, ctx, None, view, IpcBudget::start());
    }
    true
}

/// Focus left the context: reset without learning, leave the inline text in place, hide the window (C-62).
fn focus_lost(core: &Core) {
    let mut s = core.state.borrow_mut();
    s.composition = None;
    s.ctx = None;
    s.window.hide();
    end_list(&mut s);
    if let Some(e) = s.engine.as_mut() {
        e.reset();
    }
    s.policy_stale = true;
}

fn composition_terminated(core: &Core) {
    let mut s = core.state.borrow_mut();
    s.composition = None;
    s.ctx = None;
    s.window.hide();
    end_list(&mut s);
    if let Some(e) = s.engine.as_mut() {
        e.reset();
    }
}

// ----------------------------------------------------------------------------- COM methods

apartment_bound!(TextService, KeySink, ThreadSink, CompSink, CompartmentSink);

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
        let eaten = guard(&core, || {
            Ok(test_key(&core, ctx.as_ref(), wparam.0 as u16, lparam.0))
        });
        Ok(BOOL::from(eaten.unwrap_or(false)))
    }

    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        crate::com_guard(|| Ok(BOOL(0)))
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
        let ctx = match pdimfocus.ok() {
            // SAFETY: a query on the document manager TSF passed in.
            Ok(d) => unsafe { d.GetTop() }.ok(),
            Err(_) => None,
        };
        guard(&core, || {
            focus_lost(&core);
            refresh_policy(&core, ctx.as_ref());
            Ok(())
        })
    }

    fn OnPushContext(&self, _pic: Ref<ITfContext>) -> Result<()> {
        crate::com_guard(|| Ok(()))
    }

    fn OnPopContext(&self, _pic: Ref<ITfContext>) -> Result<()> {
        crate::com_guard(|| Ok(()))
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
        let _ = deliver(core, &ctx, out.commit, view, IpcBudget::start());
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
            poisoned: Cell::new(false),
            state: RefCell::new(Session::new()),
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
}
