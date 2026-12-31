//! Smoke E2E tests (design.md B.7, Standard Phase 1.5). Locked with the acceptance suite.
//!
//! Phase 4 only, on the staging VM (interactive session, MSI installed):
//!   cargo test -p rpy-smoke -- --ignored --test-threads=1
//! Tests run in name order; `j09_uninstall` must be last (it removes the product).
//! One test per primary user journey J-01..J-09, plus tests for clauses that are only
//! observable on an installed system. Every test names its journey or clause IDs.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

use rpy_smoke::*;

/// The same SDDL rule as the acceptance tests (fix_note.md §6), shared by path so no dependency changes.
#[allow(dead_code)]
#[path = "../../src/sddl.rs"]
mod sddl;

const TESTHOST: &str = env!("CARGO_BIN_EXE_rpy-testhost");

fn notepad_ready() -> (Win, uiautomation::UIElement) {
    select_ime();
    let np = launch_notepad();
    let doc = notepad_document(np);
    focus(&doc);
    (np, doc)
}

fn wait_text_ends_with(doc: &uiautomation::UIElement, suffix: &str) -> bool {
    wait_until(5 * SEC, || text_of(doc).ends_with(suffix))
}

fn status_line(w: Win) -> String {
    by_automation_id(w, "103").get_name().unwrap_or_default()
}

fn field(status: &str, key: &str) -> Option<i64> {
    status
        .split_whitespace()
        .find_map(|t| t.strip_prefix(&format!("{key}=")).and_then(|v| v.parse().ok()))
}

fn bracket<'a>(status: &'a str, key: &str) -> &'a str {
    let start = status.find(&format!("{key}[")).map(|i| i + key.len() + 1).unwrap_or(0);
    let end = status[start..].find(']').map(|i| start + i).unwrap_or(status.len());
    &status[start..end]
}

/// Most frequent colour on a grid over the rectangle: the background of a flat window.
fn dominant_colour(r: (i32, i32, i32, i32)) -> (u8, u8, u8) {
    let mut counts = std::collections::HashMap::new();
    let (l, t, rr, b) = r;
    for y in (t + 2..b - 2).step_by(2) {
        for x in (l + 2..rr - 2).step_by(3) {
            *counts.entry(pixel(x, y)).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(c, _)| c)
        .unwrap_or((0, 0, 0))
}

struct RestoreFile {
    from: PathBuf,
    to: PathBuf,
}

impl Drop for RestoreFile {
    fn drop(&mut self) {
        let _ = std::fs::rename(&self.from, &self.to);
    }
}

fn product_codes() -> Vec<String> {
    let o = powershell(
        "Get-ChildItem HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall | \
         Where-Object { (Get-ItemProperty $_.PSPath).DisplayName -eq 'RustPinyin' } | ForEach-Object { $_.PSChildName }",
    );
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| l.starts_with('{'))
        .collect()
}

fn tip_dll_dirs() -> Vec<PathBuf> {
    std::fs::read_dir(install_dir().join("bin"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.join("rpy_tip.dll").is_file())
                .collect()
        })
        .unwrap_or_default()
}

fn clsid_key() -> String {
    format!(
        r"HKLM\SOFTWARE\Classes\CLSID\{}\InprocServer32",
        braced(&CLSID_TEXT_SERVICE)
    )
}

// ============================================================================= Journeys

/// J-01 Full pinyin, no extra UI. Clauses: C-07, C-10, C-13, C-52, C-58, C-59, C-61, C-69, C-71.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j01_full_pinyin_no_extra_ui() {
    let (_np, doc) = notepad_ready();
    type_keys("nihao");
    assert!(
        wait_candidate_window(3 * SEC).is_some(),
        "C-71: the candidate window shows while composing"
    );
    space();
    assert!(
        wait_text_ends_with(&doc, "你好"),
        "J-01: Notepad contains 你好, got {:?}",
        text_of(&doc)
    );
    assert!(
        candidate_window_hidden_within(2 * SEC),
        "J-01/C-71: the candidate window is hidden after the commit"
    );
    let brokers = pids_of("rpy-broker.exe");
    assert!(
        !brokers.is_empty(),
        "C-65: a Medium host launches or reaches the broker"
    );
    for pid in brokers {
        let visible = top_level_windows()
            .into_iter()
            .filter(|w| w.pid() == pid && w.visible())
            .count();
        assert_eq!(
            visible, 0,
            "J-01/C-52: no visible top-level window belongs to rpy-broker.exe"
        );
    }
}

/// J-02 Candidate window and paging. Clauses: C-12, C-13, C-70, C-72, C-74, C-76.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j02_candidate_window_and_paging() {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
    let (np, doc) = notepad_ready();
    type_keys("shi");
    let list = wait_candidate_window(3 * SEC).expect("J-02: IME_Candidate_Window appears");
    assert_eq!(
        list.get_automation_id().unwrap(),
        "IME_Candidate_Window",
        "C-76: AutomationId"
    );
    let items = candidate_items(&list);
    assert_eq!(
        items.len(),
        5,
        "C-76: one ListItem per candidate on the page (page_size 5)"
    );
    let tops: Vec<i32> = items.iter().map(|i| rect_of(i).1).collect();
    assert!(
        tops.iter().all(|t| (t - tops[0]).abs() <= 3),
        "J-02/C-74: one row high: {tops:?}"
    );
    assert!(
        is_selected(&items[0]) && items[1..].iter().all(|i| !is_selected(i)),
        "C-76: only the highlighted item IsSelected"
    );
    let (l, t, r, b) = rect_of(&list);
    let (dl, dt, dr, db) = rect_of(&doc);
    let mon = |x: i32, y: i32| unsafe {
        MonitorFromPoint(windows::Win32::Foundation::POINT { x, y }, MONITOR_DEFAULTTONEAREST).0 as isize
    };
    assert_eq!(
        mon((l + r) / 2, (t + b) / 2),
        mon((dl + dr) / 2, (dt + db) / 2),
        "J-02/C-72: on the caret's monitor"
    );
    assert_eq!(foreground(), np, "C-70: the candidate window never takes activation");
    tap(vk_for('/'));
    pause(400);
    let list = wait_candidate_window(2 * SEC).expect("still shown after paging");
    let page2 = candidate_names(&list);
    assert!(
        page2.len() >= 3,
        "fixture: page 2 of shi has at least 3 items: {page2:?}"
    );
    tap(vk_for('3'));
    assert!(
        wait_text_ends_with(&doc, &page2[2]),
        "J-02: committed text equals item 3 on page 2 ({:?})",
        page2[2]
    );
}

/// J-03 Learning. Clauses: C-14, C-15, C-22, INV-07.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j03_learning() {
    let (_np, doc) = notepad_ready();
    type_keys("shi");
    let list = wait_candidate_window(3 * SEC).expect("candidate window");
    let names = candidate_names(&list);
    let x = names[3].clone();
    tap(vk_for('4'));
    assert!(wait_text_ends_with(&doc, &x), "J-03: candidate 4 committed");
    type_keys("shi");
    let list = wait_candidate_window(3 * SEC).expect("candidate window");
    assert_eq!(
        candidate_names(&list)[0],
        x,
        "J-03/INV-07: the learned word is candidate 1"
    );
    space();
    assert!(wait_text_ends_with(&doc, &format!("{x}{x}")), "J-03: Space commits X");
}

/// J-04 Shift tap and punctuation follow the mode. Clauses: C-16, C-17, C-59, C-89.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j04_shift_tap_and_punctuation() {
    let (_np, doc) = notepad_ready();
    type_keys("ni");
    shift_tap();
    assert!(
        wait_text_ends_with(&doc, "ni"),
        "J-04/C-17: ni is committed by the Shift tap"
    );
    type_keys("ok,");
    assert!(
        wait_text_ends_with(&doc, "niok,"),
        "J-04/C-16: English mode gives ASCII text and comma, got {:?}",
        text_of(&doc)
    );
    shift_tap();
    type_keys(",");
    assert!(
        wait_text_ends_with(&doc, "niok,，"),
        "J-04/C-16: Chinese mode gives ，, got {:?}",
        text_of(&doc)
    );
}

/// J-05 Ctrl+Shift+F. Clauses: C-18, C-19, C-40, C-54, C-60.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j05_ctrl_shift_f() {
    let (_np, doc) = notepad_ready();
    ctrl_shift_f();
    type_keys("fazhan");
    space();
    assert!(
        wait_text_ends_with(&doc, "發展"),
        "J-05: Traditional 發展, got {:?}",
        text_of(&doc)
    );
    assert!(
        !text_of(&doc).contains('F') && !text_of(&doc).contains('f'),
        "C-60: Ctrl+Shift+F does not reach the app"
    );
    let (_np2, doc2) = notepad_ready();
    type_keys("fazhan");
    space();
    assert!(
        wait_text_ends_with(&doc2, "發展"),
        "J-05/C-40: the script persisted across processes"
    );
    ctrl_shift_f();
    type_keys("fazhan");
    space();
    assert!(
        wait_text_ends_with(&doc2, "發展发展"),
        "J-05: back to Simplified 发展, got {:?}",
        text_of(&doc2)
    );
}

/// J-10 Simplified output and a multi-reading word (design.md revision 5). Clauses: C-94, C-96, C-66, C-18, C-60.
/// Named to run right after `j05_ctrl_shift_f` (tests run in name order, and `j09_uninstall` must stay last). J-05
/// ends in Simplified; if the persisted script is Traditional anyway, one Ctrl+Shift+F is pressed first, so the
/// journey starts in Simplified either way (a TIP that cannot show Simplified still fails the first step).
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j05_j10_simplified_output_and_multi_reading_word() {
    let (_np, doc) = notepad_ready();
    type_keys("fazhan");
    space();
    assert!(
        wait_text_ends_with(&doc, "发展") || wait_text_ends_with(&doc, "發展"),
        "J-10 (setup): fazhan commits, got {:?}",
        text_of(&doc)
    );
    if text_of(&doc).ends_with("發展") {
        ctrl_shift_f();
    }
    let (_np2, doc2) = notepad_ready();
    type_keys("xuexi");
    space();
    assert!(
        wait_text_ends_with(&doc2, "学习"),
        "J-10: in Simplified mode, xuexi then Space commits 学习, got {:?}",
        text_of(&doc2)
    );
    ctrl_shift_f();
    type_keys("xuexi");
    space();
    assert!(
        wait_text_ends_with(&doc2, "学习學習"),
        "J-10: after Ctrl+Shift+F, xuexi then Space commits 學習, got {:?}",
        text_of(&doc2)
    );
    ctrl_shift_f();
}

/// J-06 Config pickup. Clauses: C-37, C-38, C-79.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j06_config_pickup() {
    let old = write_config("schema = 1\n[candidates]\npage_size = 7\n");
    let result = std::panic::catch_unwind(|| {
        pause(1500);
        let (_np, _doc) = notepad_ready();
        type_keys("shi");
        let list = wait_candidate_window(3 * SEC).expect("candidate window");
        assert_eq!(candidate_items(&list).len(), 7, "J-06/C-38: page_size = 7 is picked up");
        escape();
        std::fs::write(config_path(), "[candidates\n").unwrap();
        pause(1500);
        type_keys("shi");
        let list = wait_candidate_window(3 * SEC).expect("candidate window");
        assert_eq!(
            candidate_items(&list).len(),
            7,
            "C-38: an invalid config keeps the last valid one"
        );
        escape();
    });
    restore_config(old);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// J-07 Password field. Clauses: C-44, C-59, INV-16.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j07_password_field() {
    select_ime();
    let host = launch_testhost(TESTHOST, None, "rpy-testhost");
    let pw = by_automation_id(host, "102");
    focus(&pw);
    type_keys("nihao");
    pause(800);
    assert!(
        candidate_window().is_none(),
        "J-07/INV-16: no candidate window in a password field"
    );
    assert_eq!(text_of(&pw), "nihao", "J-07/INV-16: the box receives the raw keys");
}

/// J-08 Sandboxed host. Clauses: C-44, C-65, C-66, INV-14, D-02.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j08_sandboxed_host() {
    select_ime();
    let before = broker_entries();
    let host = launch_testhost(TESTHOST, Some("--appcontainer"), "rpy-testhost (AppContainer)");
    let edit = by_automation_id(host, "101");
    focus(&edit);
    type_keys("nihao");
    space();
    assert!(
        wait_until(5 * SEC, || text_of(&edit) == "你好"),
        "J-08: 你好 in the AppContainer host, got {:?}",
        text_of(&edit)
    );
    pause(1500);
    assert_eq!(
        broker_entries(),
        before,
        "J-08/C-44: nothing is learned from a sandboxed host"
    );
}

/// J-09 Uninstall. Clauses: C-57, C-86. Runs last.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn j09_uninstall() {
    let had_user_data = local_app_data().exists();
    let codes = product_codes();
    assert!(!codes.is_empty(), "RustPinyin is installed");
    for code in &codes {
        let s = Command::new("msiexec")
            .args(["/x", code, "/qn", "/norestart"])
            .status()
            .expect("msiexec /x");
        assert!(
            matches!(s.code(), Some(0) | Some(3010)),
            "C-86: silent uninstall succeeds ({s:?})"
        );
    }
    let tips = powershell("(Get-WinUserLanguageList).InputMethodTips -join ';'");
    let clsid = braced(&CLSID_TEXT_SERVICE);
    assert!(
        !String::from_utf8_lossy(&tips.stdout)
            .to_ascii_uppercase()
            .contains(&clsid),
        "J-09: the 0804 profile is no longer listed"
    );
    assert!(
        !reg_key_exists(&format!(r"HKLM\SOFTWARE\Microsoft\CTF\TIP\{clsid}")),
        "C-57: TSF registration removed"
    );
    assert!(
        !reg_key_exists(&format!(r"HKLM\SOFTWARE\Classes\CLSID\{clsid}")),
        "C-57: COM registration removed"
    );
    assert!(
        reg_query(
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            "RustPinyinBroker"
        )
        .is_none(),
        "C-86: Run value removed"
    );
    kill_all("notepad.exe");
    let _ = Command::new("notepad.exe").spawn();
    pause(3000);
    for pid in pids_of("notepad.exe") {
        assert!(
            !modules_of(pid).iter().any(|m| m == "rpy_tip.dll"),
            "J-09: a new Notepad does not load rpy_tip.dll"
        );
    }
    if had_user_data {
        assert!(local_app_data().exists(), "C-86: per-user data is kept");
    }
}

// ============================================================================= Installed-system clauses

/// C-41, C-42: the window follows the Windows app mode (dark #2B2B2B, light #FFFFFF).
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn c41_c42_theme_follows_app_mode() {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let original = reg_query(key, "AppsUseLightTheme");
    let set = |v: u32| {
        let _ = Command::new("reg")
            .args([
                "add",
                key,
                "/v",
                "AppsUseLightTheme",
                "/t",
                "REG_DWORD",
                "/d",
                &v.to_string(),
                "/f",
            ])
            .output();
        pause(1500);
    };
    let result = std::panic::catch_unwind(|| {
        set(0);
        let (_np, _doc) = notepad_ready();
        type_keys("shi");
        let list = wait_candidate_window(3 * SEC).expect("candidate window");
        let c = dominant_colour(rect_of(&list));
        assert!(
            near(c, (0x2B, 0x2B, 0x2B), 12),
            "C-41/C-42: dark background #2B2B2B, got {c:?}"
        );
        escape();
        set(1);
        type_keys("shi");
        let list = wait_candidate_window(3 * SEC).expect("candidate window");
        let c = dominant_colour(rect_of(&list));
        assert!(
            near(c, (0xFF, 0xFF, 0xFF), 12),
            "C-41/C-42: light background #FFFFFF, got {c:?}"
        );
        escape();
    });
    let restore = original
        .as_deref()
        .and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok())
        .unwrap_or(1);
    set(restore);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// C-56, C-84, C-85, E-28: installed layout, registration, ACLs and launch conditions.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn c56_c84_c85_e28_install_layout() {
    let dir = install_dir();
    let dlls = tip_dll_dirs();
    assert_eq!(dlls.len(), 1, "C-84: bin\\<version>\\rpy_tip.dll");
    for f in [
        "rpy-broker.exe",
        "rpy-ctl.exe",
        r"data\system.rpylex",
        r"data\s2t.rpyconv",
        // Revision 5 (0.1.2): the Traditional-to-Simplified converter ships beside s2t.rpyconv.
        r"data\t2s.rpyconv",
    ] {
        assert!(dir.join(f).is_file(), "C-84: {f} installed");
    }
    let licenses: Vec<String> = std::fs::read_dir(dir.join("licenses"))
        .expect("C-84: licenses\\")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
        .collect();
    assert!(
        licenses.iter().any(|n| n.contains("lgpl")),
        "C-84: the Rime LGPL-3.0 text: {licenses:?}"
    );
    assert!(
        licenses.iter().any(|n| n.contains("notice")),
        "C-84: NOTICE files: {licenses:?}"
    );
    let server = reg_default(&clsid_key()).expect("C-56: InprocServer32");
    assert_eq!(
        Path::new(&server).to_string_lossy().to_ascii_lowercase(),
        dlls[0].join("rpy_tip.dll").to_string_lossy().to_ascii_lowercase(),
        "C-56/C-84: InprocServer32 is the installed DLL"
    );
    assert_eq!(
        reg_query(&clsid_key(), "ThreadingModel").as_deref(),
        Some("Apartment"),
        "C-56"
    );
    let run = reg_query(
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
        "RustPinyinBroker",
    )
    .expect("C-84: HKLM Run RustPinyinBroker");
    assert!(
        run.to_ascii_lowercase().contains("rpy-broker.exe"),
        "C-84: Run value starts the broker"
    );
    let acl = Command::new("icacls").arg(&dir).output().expect("icacls");
    let acl = String::from_utf8_lossy(&acl.stdout).to_ascii_uppercase();
    assert!(
        acl.contains("ALL APPLICATION PACKAGES:(OI)(CI)(RX)")
            || acl.contains("ALL APPLICATION PACKAGES:(I)(OI)(CI)(RX)"),
        "C-85: S-1-15-2-1 Read & Execute, inherited"
    );
    assert!(
        acl.contains("ALL RESTRICTED APPLICATION PACKAGES:(OI)(CI)(RX)")
            || acl.contains("ALL RESTRICTED APPLICATION PACKAGES:(I)(OI)(CI)(RX)"),
        "C-85: S-1-15-2-2 Read & Execute, inherited"
    );
    for line in acl.lines() {
        let writes = line.contains("(F)") || line.contains("(M)") || line.contains("(W)");
        if writes {
            assert!(
                line.contains("ADMINISTRATORS")
                    || line.contains("SYSTEM")
                    || line.contains("TRUSTEDINSTALLER")
                    || line.contains("CREATOR OWNER"),
                "C-85: only Administrators, SYSTEM and TrustedInstaller can write: {line}"
            );
        }
    }
    let start_menu =
        PathBuf::from(std::env::var("ProgramData").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs\RustPinyin");
    assert!(!start_menu.exists(), "C-84: no Start-menu entries");
    let path = std::env::var("PATH").unwrap_or_default().to_ascii_lowercase();
    assert!(
        !path.contains(&dir.to_string_lossy().to_ascii_lowercase()),
        "C-84: no PATH change"
    );
    // E-28: the MSI refuses builds below 22000 and non-x64 systems (LaunchCondition table).
    let msi = env_path("RPY_SMOKE_MSI");
    let q = powershell(&format!(
        "$i = New-Object -ComObject WindowsInstaller.Installer; $d = $i.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$i,@('{}',0)); \
         $v = $d.GetType().InvokeMember('OpenView','InvokeMethod',$null,$d,@('SELECT Condition FROM LaunchCondition')); \
         $v.GetType().InvokeMember('Execute','InvokeMethod',$null,$v,$null); \
         while ($r = $v.GetType().InvokeMember('Fetch','InvokeMethod',$null,$v,$null)) {{ $r.GetType().InvokeMember('StringData','GetProperty',$null,$r,1) }}",
        msi.display()
    ));
    let conds = String::from_utf8_lossy(&q.stdout).to_string();
    assert!(
        conds.contains("22000"),
        "E-28/C-84: launch condition on build 22000: {conds:?}"
    );
    assert!(
        conds.contains("VersionNT64") || conds.to_ascii_lowercase().contains("x64"),
        "E-28/C-84: x64-only launch condition: {conds:?}"
    );
}

/// C-62: focus moving to another context resets the engine; the inline text stays; the window hides.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn c62_focus_loss_resets_composition() {
    let (np, doc) = notepad_ready();
    type_keys("nihao");
    assert!(wait_candidate_window(3 * SEC).is_some());
    let host = launch_testhost(TESTHOST, None, "rpy-testhost");
    focus(&by_automation_id(host, "101"));
    assert!(
        candidate_window_hidden_within(2 * SEC),
        "C-62/C-71: the candidate window hides on focus change"
    );
    assert!(
        text_of(&doc).contains("nihao"),
        "C-62: whatever inline text is in the document stays"
    );
    let _ = np;
}

/// C-66: with the system lexicon unavailable, composition still works (user layer + literal fallback).
#[test]
#[ignore = "smoke E2E: staging VM only (needs administrator rights to rename the data file)"]
fn c66_lexicon_failure_fallback() {
    let lex = install_dir().join(r"data\system.rpylex");
    let moved = install_dir().join(r"data\system.rpylex.smoke-bak");
    std::fs::rename(&lex, &moved).expect("C-66: rename system.rpylex (run elevated)");
    let _restore = RestoreFile { from: moved, to: lex };
    let (_np, doc) = notepad_ready();
    type_keys("zhongguo");
    assert!(
        wait_candidate_window(3 * SEC).is_some(),
        "C-66: composition still works without the system lexicon"
    );
    enter();
    assert!(wait_text_ends_with(&doc, "zhongguo"), "C-66/C-13: literal fallback");
}

/// C-66, C-18, E-04 (revision 5): a `t2s.rpyconv` for the wrong direction (here a copy of `s2t.rpyconv`, id `s2t`)
/// is rejected, and only Simplified is affected: it shows the Traditional source text (as 0.1.1 did), while
/// Traditional still works.
#[test]
#[ignore = "smoke E2E: staging VM only (needs administrator rights to replace the data file)"]
fn c66_wrong_direction_converter_affects_only_its_script() {
    let t2s = install_dir().join(r"data\t2s.rpyconv");
    let moved = install_dir().join(r"data\t2s.rpyconv.smoke-bak");
    std::fs::rename(&t2s, &moved).expect("C-66: move t2s.rpyconv aside (run elevated)");
    let _restore = RestoreFile {
        from: moved,
        to: t2s.clone(),
    };
    std::fs::copy(install_dir().join(r"data\s2t.rpyconv"), &t2s).expect("C-66: copy s2t.rpyconv over t2s.rpyconv");
    let (_np, doc) = notepad_ready();
    for _ in 0..2 {
        type_keys("fazhan");
        space();
        ctrl_shift_f();
    }
    assert!(
        wait_text_ends_with(&doc, "發展發展"),
        "C-66/C-18: with a t2s.rpyconv of id s2t, both scripts commit the source text 發展 (Simplified is the only \
         one affected, and Traditional still works), got {:?}",
        text_of(&doc)
    );
    assert!(
        !text_of(&doc).contains("发展"),
        "C-66: the wrong-direction converter is never used"
    );
    // RestoreFile renames the original back; remove the copy first so the rename can replace nothing stale.
    let _ = std::fs::remove_file(&t2s);
}

/// C-67: a UI-less host (pbShow = FALSE) gets the candidate list through the UI-element protocol
/// and the TIP draws nothing itself.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn c67_ui_element_protocol() {
    select_ime();
    let host = launch_testhost(TESTHOST, Some("--uiless"), "rpy-testhost (UI-less)");
    let edit = by_automation_id(host, "101");
    focus(&edit);
    type_keys("nihao");
    pause(1000);
    assert!(
        candidate_window().is_none(),
        "C-67/C-71: no candidate window when the host answers pbShow = FALSE"
    );
    let st = status_line(host);
    assert!(
        field(&st, "uibegin").unwrap_or(0) >= 1,
        "C-67: BeginUIElement called: {st}"
    );
    assert!(
        field(&st, "uicount").unwrap_or(0) > 0,
        "C-67: the element is kept updated with the candidates: {st}"
    );
    escape();
    pause(500);
    assert_eq!(
        field(&status_line(host), "uicount"),
        Some(0),
        "C-67: EndUIElement when the list closes"
    );
}

/// C-70, C-75, C-77: window type, mouse selection without activation, WinEvents.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn c70_c75_c77_window_behaviour() {
    let (np, doc) = notepad_ready();
    let events = ImeEvents::start();
    type_keys("shi");
    let list = wait_candidate_window(3 * SEC).expect("candidate window");
    let hwnd = Win(isize::from(list.get_native_window_handle().expect("native handle")));
    let ex = hwnd.ex_style();
    for (flag, name) in [
        (0x0008_0000u32, "WS_EX_LAYERED"),
        (0x0000_0080, "WS_EX_TOOLWINDOW"),
        (0x0800_0000, "WS_EX_NOACTIVATE"),
        (0x0000_0008, "WS_EX_TOPMOST"),
    ] {
        assert!(ex & flag != 0, "C-70: {name}");
    }
    assert!(
        ex & 0x0004_0000 == 0,
        "C-70: not WS_EX_APPWINDOW (never in the taskbar)"
    );
    let (wl, wt, wr, wb) = hwnd.rect();
    let (ul, ut, ur, ub) = rect_of(&list);
    assert!(
        (wl - ul).abs() <= 1 && (wt - ut).abs() <= 1 && (wr - ur).abs() <= 1 && (wb - ub).abs() <= 1,
        "C-76: BoundingRectangle equals the window rect"
    );
    let items = candidate_items(&list);
    let second = items[1].get_name().unwrap();
    let (l, t, r, b) = rect_of(&items[1]);
    click_at((l + r) / 2, (t + b) / 2);
    assert!(
        wait_text_ends_with(&doc, &second),
        "C-75: clicking a candidate selects it"
    );
    assert_eq!(
        foreground(),
        np,
        "C-70: the click does not activate the candidate window"
    );
    assert!(candidate_window_hidden_within(2 * SEC));
    pause(500);
    let (show, hide, change) = events.counts();
    assert!(show >= 1, "C-77: EVENT_OBJECT_IME_SHOW");
    assert!(hide >= 1, "C-77: EVENT_OBJECT_IME_HIDE");
    assert!(change >= 1, "C-77: EVENT_OBJECT_IME_CHANGE");
}

/// C-80, C-81, C-82, C-83: the rpy-ctl console commands on the real per-user data.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn c80_c81_c82_c83_ctl_commands() {
    let tmp = std::env::temp_dir().join(format!("rpy-smoke-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let o = ctl(&["status"]);
    assert_eq!(o.status.code(), Some(0), "C-80: status exits 0: {}", out_text(&o));
    let canary = "金丝雀";
    let imp = tmp.join("import.txt");
    std::fs::write(
        &imp,
        format!("# rustpinyin-userdict v1\n{canary}\tjin si que\t1\t1700000000\n坏\txx\t1\t1\n"),
    )
    .unwrap();
    let o = ctl(&["import", imp.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "C-80: import exits 0");
    let text = out_text(&o);
    assert!(
        text.contains('1') && text.contains('3') && text.contains("E-10"),
        "C-80: prints counts and the skipped line number with its code: {text}"
    );
    assert!(!text.contains(canary), "C-80: prints no typed text");
    let exp = tmp.join("export.txt");
    let o = ctl(&["export", exp.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "C-80: export exits 0");
    assert!(
        std::fs::read_to_string(&exp).unwrap().contains(canary),
        "C-80: the export file holds the entries"
    );
    assert!(
        !out_text(&ctl(&["status"])).contains(canary),
        "C-80: status prints no typed text"
    );
    let o = ctl(&["config-path"]);
    assert_eq!(
        PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()),
        config_path(),
        "C-80: config-path"
    );
    let old = write_config("schema = 1\n[candidates]\npage_size = 5\n");
    let o = ctl(&["check-config"]);
    assert_eq!(
        (o.status.code(), String::from_utf8_lossy(&o.stdout).trim().to_string()),
        (Some(0), "OK".to_string()),
        "C-81: valid config prints OK, exits 0"
    );
    std::fs::write(config_path(), "schema = 1\n[candidates]\npage_size = 42\n").unwrap();
    let o = ctl(&["check-config"]);
    let t = out_text(&o);
    assert_eq!(o.status.code(), Some(1), "C-81: invalid config exits 1");
    assert!(
        t.contains("E-14") && t.contains("page_size") && t.contains('3'),
        "C-81: prints the code, the key and the line: {t}"
    );
    restore_config(old);
    let o = ctl(&["clear", "--yes"]);
    assert_eq!(o.status.code(), Some(0), "C-80: clear --yes exits 0");
    assert_eq!(broker_entries(), 0, "C-36: cleared");
    let o = ctl(&["restore-backup", "--yes"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "C-80: restore-backup --yes exits 0 (a daily backup exists): {}",
        out_text(&o)
    );
    let o = ctl(&["enable"]);
    assert_eq!(o.status.code(), Some(0), "C-82: enable exits 0: {}", out_text(&o));
    let o = ctl(&["delete-my-data", "--yes"]);
    assert_eq!(o.status.code(), Some(0), "C-83: delete-my-data --yes exits 0");
    assert!(!out_text(&o).is_empty(), "C-83: prints what it removed");
    assert!(
        wait_until(10 * SEC, || !local_app_data().exists()),
        "C-83: %LOCALAPPDATA%\\RustPinyin removed"
    );
    assert!(
        pids_of("rpy-broker.exe").is_empty() || wait_until(5 * SEC, || pids_of("rpy-broker.exe").is_empty()),
        "C-83: the broker was shut down"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

/// C-87: a major upgrade installs into a new bin\<version>\ and repoints the COM registration.
#[test]
#[ignore = "smoke E2E: staging VM only (needs RPY_SMOKE_MSI_NEXT)"]
fn c87_major_upgrade() {
    let next = env_path("RPY_SMOKE_MSI_NEXT");
    let before = tip_dll_dirs();
    let old_brokers = pids_of("rpy-broker.exe");
    let (np, _doc) = notepad_ready();
    let s = Command::new("msiexec")
        .args(["/i", next.to_str().unwrap(), "/qn", "/norestart"])
        .status()
        .expect("msiexec /i");
    assert!(
        matches!(s.code(), Some(0) | Some(3010)),
        "C-87: upgrade succeeds ({s:?})"
    );
    let server = reg_default(&clsid_key()).expect("InprocServer32");
    let server_dir = Path::new(&server).parent().unwrap().to_path_buf();
    assert!(
        !before.contains(&server_dir),
        "C-87: COM registration points at a new bin\\<version>\\ directory"
    );
    assert!(Path::new(&server).is_file(), "C-87: the new DLL is installed");
    assert!(
        modules_of(np.pid()).iter().any(|m| m == "rpy_tip.dll"),
        "C-87: running processes keep the old DLL loaded"
    );
    assert!(
        wait_until(10 * SEC, || old_brokers
            .iter()
            .all(|p| !pids_of("rpy-broker.exe").contains(p))),
        "C-87: the old broker is shut down"
    );
    assert!(
        wait_until(10 * SEC, || !pids_of("rpy-broker.exe").is_empty()),
        "C-87: the new broker is started"
    );
}

/// INV-15, C-68: activating, using and deactivating the TIP leaves the host's DPI awareness,
/// error mode and unhandled-exception filter unchanged.
#[test]
#[ignore = "smoke E2E: staging VM only"]
fn inv15_host_process_state_unchanged() {
    select_ime();
    let host = launch_testhost(TESTHOST, None, "rpy-testhost");
    let edit = by_automation_id(host, "101");
    focus(&edit);
    type_keys("nihao");
    space();
    assert!(
        wait_until(5 * SEC, || text_of(&edit) == "你好"),
        "the TIP is active in the testhost"
    );
    focus(&by_automation_id(host, "102"));
    focus(&edit);
    pause(600);
    let st = status_line(host);
    assert_eq!(
        bracket(&st, "init"),
        bracket(&st, "now"),
        "INV-15: process-wide state unchanged: {st}"
    );
}

// ----------------------------------------------------------------------------- Fix path: C-85 install folder ACL

/// True when this process can get past the install folder's DACL through an administrator grant:
/// the token is elevated, or Administrators is enabled in it (UAC off). `None` if it cannot be told.
fn admin_capable_token() -> Option<bool> {
    use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows::Win32::Security::{
        CheckTokenMembership, GetTokenInformation, PSID, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{BOOL, HSTRING};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut el = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut el as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .ok()?;
        let mut admins = PSID::default();
        ConvertStringSidToSidW(&HSTRING::from("S-1-5-32-544"), &mut admins).ok()?;
        let mut member = BOOL(0);
        let r = CheckTokenMembership(None, admins, &mut member);
        let _ = LocalFree(Some(HLOCAL(admins.0)));
        r.ok()?;
        Some(el.TokenIsElevated != 0 || member.as_bool())
    }
}

/// The DACL of `path` as SDDL, read with this process's own token.
fn dacl_sddl(path: &Path) -> Result<String, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
    use windows::core::{HSTRING, PWSTR};
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let rc = GetNamedSecurityInfoW(
            &HSTRING::from(path.as_os_str()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut sd,
        );
        if rc.0 != 0 {
            return Err(format!("GetNamedSecurityInfoW({}) failed: {}", path.display(), rc.0));
        }
        let mut s = PWSTR::null();
        let r = ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut s,
            None,
        );
        let out = r.map(|()| s.to_string().unwrap_or_default()).map_err(|e| e.to_string());
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut core::ffi::c_void)));
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        out
    }
}

/// Fix path (fix_note.md §6, test 3): C-84, C-66, C-65/B.5, C-52, C-80, J-01 (C-85 implementation site).
/// An ordinary, non-elevated user can list the install folder, read the TIP and its data, read the
/// folder's DACL (which grants BUILTIN\Users and both AppContainer SIDs Read & Execute, inherited),
/// and run rpy-ctl, which reaches (or starts) the broker. Must run from a non-elevated token: an
/// elevated or Administrators-enabled token passes through the BA ACE and hides the defect.
/// After this test, run J-01 and J-08 in the same non-elevated session.
#[test]
#[ignore = "smoke E2E: staging VM only, from a NON-elevated session"]
fn c84_j01_standard_user_can_use_install() {
    match admin_capable_token() {
        Some(false) => {}
        Some(true) => panic!(
            "C-84: refusing to run from an elevated or Administrators-enabled token; the defect is invisible \
             through the BA ACE. Run the smoke suite from a non-elevated session"
        ),
        None => panic!("C-84: could not read this process's token elevation"),
    }
    let dir = install_dir();

    let listing = std::fs::read_dir(&dir).map(|rd| rd.flatten().count());
    assert!(
        matches!(listing, Ok(n) if n > 0),
        "C-84: a standard user can list {}: {listing:?}",
        dir.display()
    );

    let tips = tip_dll_dirs();
    assert!(
        !tips.is_empty(),
        "C-84: bin\\<version>\\rpy_tip.dll is visible to a standard user"
    );
    let mut files: Vec<PathBuf> = tips.iter().map(|d| d.join("rpy_tip.dll")).collect();
    files.push(dir.join("data").join("system.rpylex"));
    files.push(dir.join("data").join("s2t.rpyconv"));
    for f in &files {
        let r = std::fs::File::open(f).and_then(|mut h| {
            let mut b = [0u8; 16];
            std::io::Read::read(&mut h, &mut b)
        });
        assert!(
            matches!(r, Ok(n) if n > 0),
            "C-84/C-66: a standard user can open and read {}: {r:?}",
            f.display()
        );
    }

    let icacls = Command::new("icacls").arg(&dir).output().expect("run icacls");
    assert!(
        icacls.status.success(),
        "C-84: icacls on the install folder succeeds for a standard user: {}",
        out_text(&icacls)
    );
    // icacls prints localised account names, so the grants are checked on the SDDL form.
    let sddl = dacl_sddl(&dir).unwrap_or_else(|e| panic!("C-84: read the install folder DACL: {e}"));
    let aces = sddl::parse_dacl(&sddl).unwrap_or_else(|e| panic!("C-85: parse {sddl}: {e}"));
    let v = sddl::install_folder_violations(&aces);
    assert!(
        v.is_empty(),
        "C-85/C-84: the effective install folder DACL\n{sddl}\nicacls:\n{}\nviolations:\n  {}",
        out_text(&icacls),
        v.join("\n  ")
    );

    let o = ctl(&["status"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "C-80/C-65/C-52: rpy-ctl status exits 0 for a standard user (rpy-ctl and rpy-broker are executable): {}",
        out_text(&o)
    );
}

// ----------------------------------------------------------------------------- Fix path: candidate window after a DLL reload

/// How long TSF may take to free an unused `rpy_tip.dll`. COM frees an apartment DLL about ten minutes after
/// `DllCanUnloadNow` first returns S_OK, so the wait covers one full delay.
const TIP_UNLOAD_WAIT: std::time::Duration = std::time::Duration::from_secs(11 * 60);

fn tip_loaded_in(pid: u32) -> bool {
    modules_of(pid).iter().any(|m| m == "rpy_tip.dll")
}

/// Asks the window's thread to switch its input language to the keyboard layout id `klid` (`"00000409"`,
/// `"00000804"`). The window's default procedure handles WM_INPUTLANGCHANGEREQUEST. With zh-CN this activates
/// the language's current input profile, which on the staging VM is RustPinyin.
fn request_input_language(w: Win, klid: &str) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{ACTIVATE_KEYBOARD_LAYOUT_FLAGS, LoadKeyboardLayoutW};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_INPUTLANGCHANGEREQUEST};
    let hkl = unsafe { LoadKeyboardLayoutW(&windows::core::HSTRING::from(klid), ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)) }
        .unwrap_or_else(|e| panic!("load keyboard layout {klid}: {e}"));
    unsafe {
        PostMessageW(
            Some(w.hwnd()),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(hkl.0 as isize),
        )
    }
    .unwrap_or_else(|e| panic!("request input language {klid}: {e}"));
    pause(1500);
}

/// Waits until `rpy_tip.dll` leaves the process. If it never does, the run is inconclusive, never passed.
fn wait_tip_unloaded(pid: u32, after: &str) {
    assert!(
        wait_until(TIP_UNLOAD_WAIT, || !tip_loaded_in(pid)),
        "C-71: INCONCLUSIVE, NOT PASSED: rpy_tip.dll stayed loaded in Notepad (pid {pid}) for {}s after {after}; \
         TSF frees unused DLLs on its own schedule. Re-run, or do the round trip by hand (fix_note.md §6 test 5)",
        TIP_UNLOAD_WAIT.as_secs()
    );
}

/// Types `shi` and requires the candidate window, then runs J-02's paging and selection.
fn shi_shows_list_and_selects(doc: &uiautomation::UIElement, when: &str) {
    type_keys("shi");
    let list =
        wait_candidate_window(3 * SEC).unwrap_or_else(|| panic!("C-71/J-02: IME_Candidate_Window appears {when}"));
    assert!(!candidate_items(&list).is_empty(), "C-76: the list has items {when}");
    tap(vk_for('/'));
    pause(400);
    let list = wait_candidate_window(2 * SEC).unwrap_or_else(|| panic!("C-71: still shown after paging {when}"));
    let page2 = candidate_names(&list);
    assert!(
        page2.len() >= 3,
        "fixture: page 2 of shi has at least 3 items {when}: {page2:?}"
    );
    tap(vk_for('3'));
    assert!(
        wait_text_ends_with(doc, &page2[2]),
        "J-02: committed text equals item 3 on page 2 {when} ({:?})",
        page2[2]
    );
}

/// C-71, C-68, J-02 (fix_note.md §6 test 5). In ONE Notepad process, the candidate window still appears after
/// `rpy_tip.dll` is unloaded and loaded again: first through an input-method round trip, then through an
/// uninstall and reinstall of the MSI (`RPY_SMOKE_MSI`) while Notepad stays open. If the DLL never leaves
/// Notepad, the test fails as INCONCLUSIVE (not passed). It leaves RustPinyin installed.
/// Manual fallback: do the same steps by hand with Win+Space and a Process Explorer DLL view.
/// The UIA part of fix_note.md §4 item 3 is a manual Phase 4 check (fix_note.md §6 test 6, §11).
#[test]
#[ignore = "smoke E2E: staging VM only (needs RPY_SMOKE_MSI; can take over 20 minutes)"]
fn c71_j02_candidate_window_after_input_method_round_trip() {
    let msi = env_path("RPY_SMOKE_MSI");
    let (np, doc) = notepad_ready();
    let pid = np.pid();

    // 1. As J-02, in a process where the DLL was loaded once.
    shi_shows_list_and_selects(&doc, "on the first load");
    assert!(tip_loaded_in(pid), "setup: rpy_tip.dll is loaded in Notepad");

    // 2. Input-method round trip: switch away until TSF frees the DLL, then back.
    request_input_language(np, "00000409");
    wait_tip_unloaded(pid, "switching Notepad to another input method");
    request_input_language(np, "00000804");
    focus(&doc);
    assert_eq!(np.pid(), pid, "setup: the same Notepad process");
    shi_shows_list_and_selects(&doc, "after the input-method round trip reloaded rpy_tip.dll");
    assert!(
        tip_loaded_in(pid),
        "setup: switching back reloaded rpy_tip.dll in the same Notepad"
    );

    // 3. Uninstall and reinstall while the same Notepad stays open.
    escape();
    for code in product_codes() {
        let s = Command::new("msiexec")
            .args(["/x", &code, "/qn", "/norestart"])
            .status()
            .expect("msiexec /x");
        assert!(
            matches!(s.code(), Some(0) | Some(3010)),
            "setup: uninstall succeeds ({s:?})"
        );
    }
    wait_tip_unloaded(pid, "uninstalling the MSI");
    let s = Command::new("msiexec")
        .args(["/i", msi.to_str().unwrap(), "/qn", "/norestart"])
        .status()
        .expect("msiexec /i");
    assert!(
        matches!(s.code(), Some(0) | Some(3010)),
        "setup: reinstall succeeds ({s:?})"
    );
    select_ime();
    request_input_language(np, "00000409");
    request_input_language(np, "00000804");
    focus(&doc);
    assert_eq!(np.pid(), pid, "setup: the same Notepad process");
    shi_shows_list_and_selects(&doc, "after an uninstall and reinstall with Notepad open");
}
