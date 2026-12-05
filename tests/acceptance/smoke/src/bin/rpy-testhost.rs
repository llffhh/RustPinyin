//! `rpy-testhost.exe` — the smoke-test host (design.md B.7).
//!
//! A Win32 window with:
//! - a normal edit box (control id 101, UIA AutomationId "101"),
//! - an edit box whose InputScope is IS_PASSWORD, set with `SetInputScope` (id 102). It does NOT use
//!   ES_PASSWORD, so only the input scope tells the IME it is a password field (J-07, INV-16),
//! - a status line (id 103) refreshed every 200 ms with process-wide state for INV-15, captured at
//!   process start and now: `init[dpi=.. err=.. filter=..] now[dpi=.. err=.. filter=..] uibegin=<n> uicount=<n>`.
//!
//! Modes:
//! - (no argument)      title "rpy-testhost"
//! - `--uiless`         title "rpy-testhost (UI-less)": installs an ITfUIElementSink that answers
//!   pbShow = FALSE (C-67) and reports the candidate count in the status line
//! - `--appcontainer`   relaunches itself inside an AppContainer and exits (J-08)
//! - `--in-appcontainer` title "rpy-testhost (AppContainer)" (used by the relaunch)

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("rpy-testhost runs on Windows only");
    std::process::exit(64);
}

#[cfg(windows)]
fn main() {
    host::main();
}

#[cfg(windows)]
mod host {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::Diagnostics::Debug::{GetErrorMode, SetUnhandledExceptionFilter};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::HiDpi::{GetAwarenessFromDpiAwarenessContext, GetThreadDpiAwarenessContext};
    use windows::Win32::UI::TextServices::{
        CLSID_TF_ThreadMgr, IS_PASSWORD, ITfCandidateListUIElement, ITfSource, ITfThreadMgr, ITfUIElementMgr,
        ITfUIElementSink, ITfUIElementSink_Impl,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, ES_AUTOHSCROLL, GetMessageW, HMENU, MSG,
        PostQuitMessage, RegisterClassW, SW_SHOW, SetTimer, SetWindowTextW, ShowWindow, TranslateMessage,
        WINDOW_EX_STYLE, WINDOW_STYLE, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_BORDER, WS_CHILD, WS_OVERLAPPEDWINDOW,
        WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::{BOOL, HSTRING, Interface, PCSTR, PCWSTR, implement, w};

    static UI_BEGIN: AtomicU32 = AtomicU32::new(0);
    static UI_COUNT: AtomicI32 = AtomicI32::new(-1);
    static STATUS: OnceLock<isize> = OnceLock::new();
    static INIT: OnceLock<String> = OnceLock::new();

    thread_local! {
        // The UI-element manager of this (STA) thread; COM pointers are not Send, so they live here.
        static MGR: std::cell::RefCell<Option<ITfUIElementMgr>> = const { std::cell::RefCell::new(None) };
    }

    #[implement(ITfUIElementSink)]
    struct Sink;

    impl ITfUIElementSink_Impl for Sink_Impl {
        fn BeginUIElement(&self, _id: u32, pbshow: *mut BOOL) -> windows::core::Result<()> {
            UI_BEGIN.fetch_add(1, Ordering::SeqCst);
            if !pbshow.is_null() {
                unsafe { *pbshow = BOOL(0) };
            }
            Ok(())
        }
        fn UpdateUIElement(&self, id: u32) -> windows::core::Result<()> {
            MGR.with(|m| {
                if let Some(mgr) = m.borrow().as_ref() {
                    unsafe {
                        if let Ok(list) = mgr
                            .GetUIElement(id)
                            .and_then(|el| el.cast::<ITfCandidateListUIElement>())
                            && let Ok(n) = list.GetCount()
                        {
                            UI_COUNT.store(n as i32, Ordering::SeqCst);
                        }
                    }
                }
            });
            Ok(())
        }
        fn EndUIElement(&self, _id: u32) -> windows::core::Result<()> {
            UI_COUNT.store(0, Ordering::SeqCst);
            Ok(())
        }
    }

    fn process_state() -> String {
        unsafe {
            let prev = SetUnhandledExceptionFilter(None);
            SetUnhandledExceptionFilter(prev);
            let filter = prev.map(|f| f as usize).unwrap_or(0);
            let dpi = GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()).0;
            format!("dpi={dpi} err={} filter={filter:x}", GetErrorMode())
        }
    }

    fn status_text() -> String {
        format!(
            "init[{}] now[{}] uibegin={} uicount={}",
            INIT.get().map(String::as_str).unwrap_or(""),
            process_state(),
            UI_BEGIN.load(Ordering::SeqCst),
            UI_COUNT.load(Ordering::SeqCst)
        )
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_TIMER => {
                    if let Some(h) = STATUS.get() {
                        let _ = SetWindowTextW(HWND(*h as *mut _), &HSTRING::from(status_text()));
                    }
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }

    fn set_input_scope_password(edit: HWND) {
        // SetInputScope lives in msctf.dll and is not in the windows crate metadata; load it dynamically.
        unsafe {
            let lib = LoadLibraryW(w!("msctf.dll")).expect("load msctf.dll");
            let f = GetProcAddress(lib, PCSTR(c"SetInputScope".as_ptr() as *const u8)).expect("SetInputScope");
            let f: unsafe extern "system" fn(HWND, i32) -> i32 = std::mem::transmute(f);
            let hr = f(edit, IS_PASSWORD.0);
            assert!(hr >= 0, "SetInputScope(IS_PASSWORD) failed: {hr:#x}");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn child(parent: HWND, class: PCWSTR, text: &str, style: WINDOW_STYLE, x: i32, y: i32, w: i32, id: isize) -> HWND {
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                w,
                24,
                Some(parent),
                Some(HMENU(id as *mut _)),
                None,
                None,
            )
            .expect("CreateWindowExW(child)")
        }
    }

    fn launch_in_appcontainer() {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Security::Isolation::{
            CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
        };
        use windows::Win32::Security::SECURITY_CAPABILITIES;
        use windows::Win32::System::Threading::{
            CreateProcessW, EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
            LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION,
            STARTUPINFOEXW, UpdateProcThreadAttribute,
        };
        use windows::core::PWSTR;

        let exe = std::env::current_exe().expect("current_exe");
        let dir = exe.parent().expect("exe dir");
        // AppContainer processes need read & execute on the image (ALL APPLICATION PACKAGES).
        let _ = std::process::Command::new("icacls")
            .arg(dir)
            .args(["/grant", "*S-1-15-2-1:(OI)(CI)RX", "/T", "/Q"])
            .status();
        unsafe {
            let name = w!("RustPinyin.SmokeTestHost");
            let sid = match CreateAppContainerProfile(name, name, name, None) {
                Ok(s) => s,
                Err(_) => DeriveAppContainerSidFromAppContainerName(name).expect("AppContainer SID"),
            };
            let caps = SECURITY_CAPABILITIES {
                AppContainerSid: sid,
                ..Default::default()
            };
            let mut size = 0usize;
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
            let mut buf = vec![0u8; size];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr() as *mut _);
            InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)
                .expect("InitializeProcThreadAttributeList");
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                Some(&caps as *const _ as *const core::ffi::c_void),
                std::mem::size_of::<SECURITY_CAPABILITIES>(),
                None,
                None,
            )
            .expect("UpdateProcThreadAttribute");
            let mut si = STARTUPINFOEXW::default();
            si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
            si.lpAttributeList = list;
            let mut cmd: Vec<u16> = format!("\"{}\" --in-appcontainer", exe.display())
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut pi = PROCESS_INFORMATION::default();
            CreateProcessW(
                &HSTRING::from(exe.as_os_str()),
                Some(PWSTR(cmd.as_mut_ptr())),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT,
                None,
                None,
                &si.StartupInfo,
                &mut pi,
            )
            .expect("CreateProcessW in AppContainer");
            println!("{}", pi.dwProcessId);
            let _ = CloseHandle(pi.hProcess);
            let _ = CloseHandle(pi.hThread);
        }
    }

    pub fn main() {
        let _ = INIT.set(process_state());
        let arg = std::env::args().nth(1).unwrap_or_default();
        if arg == "--appcontainer" {
            launch_in_appcontainer();
            return;
        }
        let title = match arg.as_str() {
            "--uiless" => "rpy-testhost (UI-less)",
            "--in-appcontainer" => "rpy-testhost (AppContainer)",
            _ => "rpy-testhost",
        };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let instance: HINSTANCE = GetModuleHandleW(None).expect("GetModuleHandleW").into();
            let class = w!("RpyTestHost");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: class,
                hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(title),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                720,
                220,
                None,
                None,
                Some(instance),
                None,
            )
            .expect("CreateWindowExW(main)");
            let edit_style = WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
            child(hwnd, w!("STATIC"), "NormalEdit", WINDOW_STYLE(0), 10, 10, 110, 1);
            let _normal = child(hwnd, w!("EDIT"), "", edit_style, 130, 10, 560, 101);
            child(hwnd, w!("STATIC"), "PasswordEdit", WINDOW_STYLE(0), 10, 50, 110, 2);
            let password = child(hwnd, w!("EDIT"), "", edit_style, 130, 50, 560, 102);
            set_input_scope_password(password);
            child(hwnd, w!("STATIC"), "Status", WINDOW_STYLE(0), 10, 90, 110, 3);
            let status = child(hwnd, w!("STATIC"), &status_text(), WINDOW_STYLE(0), 130, 90, 560, 103);
            let _ = STATUS.set(status.0 as isize);
            SetTimer(Some(hwnd), 1, 200, None);

            let _sink_keepalive = if arg == "--uiless" {
                let tm: ITfThreadMgr =
                    CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).expect("ITfThreadMgr");
                let mgr: ITfUIElementMgr = tm.cast().expect("ITfUIElementMgr");
                let source: ITfSource = tm.cast().expect("ITfSource");
                MGR.with(|m| *m.borrow_mut() = Some(mgr));
                let sink: ITfUIElementSink = Sink.into();
                let cookie = source
                    .AdviseSink(&ITfUIElementSink::IID, &sink)
                    .expect("AdviseSink(ITfUIElementSink)");
                Some((tm, source, sink, cookie))
            } else {
                None
            };

            let _ = ShowWindow(hwnd, SW_SHOW);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
