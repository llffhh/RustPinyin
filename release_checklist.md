# RustPinyin v0.1.1 — manual release checklist

Run on your own PC. Use the `RustPinyin-msi` artifact from the CI run of the commit to be released (pull request or `main`), file `RustPinyin-0.1.1-x64.msi`. The v0.1.0 results do not carry over: v0.1.1 changes the input method, the broker and the installer.

**Switching between two 0.1.1 builds:** they have the same version number, so Windows Installer does not replace one with the other and lists both. Uninstall the old build, sign out and in, then install the new one. The same applies before installing the published v0.1.1.

**How to report:** tick each box, or write what happened next to it. Anything marked *(optional)* can be skipped, and is then recorded as "not run".

## A. Install

- [x] **A0 (C-87, upgrade).** With v0.1.0 installed (do not uninstall it), install the v0.1.1 MSI. Settings → Apps lists **one** RustPinyin, version 0.1.1. Note any files-in-use or restart prompt.
- [x] **A1 (clean install).** Run this after E1: with no RustPinyin installed, install the v0.1.1 MSI. The installer finishes without hanging.
- [x] **A2.** Sign out and back in. In Task Manager → Details, exactly one `rpy-broker.exe` is running. No RustPinyin window, tray icon or toolbar appears anywhere.
- [x] **A3.** Switch to RustPinyin with Win+Space. The taskbar shows the Chinese (Simplified) indicator.

## B. Typing (in Notepad unless stated)

- [x] **B1 (J-01).** Type `nihao`, then Space → `你好`. The candidate list disappears after the commit.
- [x] **B2 (J-02).** Type `shi`. One horizontal row of candidates appears just under the text. Press `/` (next page), then `3` → the third word on page 2 is committed. Also try `.` (previous page) and clicking a candidate with the mouse.
- [x] **B3 (J-03, learning).** Type `shi` and pick candidate 4 (note the word). Type `shi` again: that word is now candidate 1. Press Space: it is committed. Then close Notepad, open a new one and type `shi`: the word is still candidate 1 (fix note 0005).
- [x] **B4 (J-04, Shift and punctuation).** Type `ni`, tap Shift → `ni` is committed as letters, and you are in English mode. Type `ok,` → ASCII comma `,`. Tap Shift again, type `,` → Chinese comma `，`.
- [x] **B5 (J-05, Simplified/Traditional).** Press Ctrl+Shift+F, type `fazhan`, then Space → `發展`. Close Notepad, open it again, type `fazhan`, then Space → still `發展`. Press Ctrl+Shift+F, type `fazhan`, then Space → `发展`. Known limitation in 0.1.1: this last step gives `發展` (see CHANGELOG); record it as such, it does not block the release.
- [x] **B6 (J-06, config).** Open `%LOCALAPPDATA%\RustPinyin\shared\config.toml` in Notepad and set `page_size = 7` (keep the rest). Save. Type `shi`: the row shows 7 candidates. Then set it back.
- [x] **B7 (J-07, password box).** In a browser sign-in page, click the password box (don't submit anything) and type `nihao` → no candidate list; the box gets the plain letters. Then, on the same page, type in the user name box, click the password box, and go back: the list appears only in the user name box.
- [x] **B8 (J-08, sandboxed app).** In the Weather app's search box, type `nihao`, then Space → `你好`.
- [x] **B9.** Repeat B1 and B2 in Edge (address bar and a web page text box) and in File Explorer (the search box, or renaming a file).
- [x] **B10 (long syllables).** Type `yue` → `月` is among the first candidates. Type `jia` → `家` is among the first candidates.
- [x] **B11 (Taiwan forms).** Press Ctrl+Shift+F for Traditional. `chifan` → `吃飯` (not `喫飯`); `weishenme` → `為什麼` (not `爲`). Switch back.
- [x] **B12 (abbreviation).** With `abbreviation = false` in `config.toml`, `bj` does not give `北京`. With `true`, it does.
- [x] **B13 (period).** With nothing being composed, `.` gives `。`.
- [x] **B14 (Shift in other hosts).** In LINE or another Qt or Chromium app, a Shift tap switches Chinese/English once, not twice.
- [x] **B15 (`rpy-ctl`, normal terminal).** `export` to a file on the desktop, then `import` it: both succeed. `shutdown` stops `rpy-broker.exe`; typing brings it back.

## C. Reload and repair (from the v0.1.0 fix)

- [x] **C1.** With Notepad open and RustPinyin active, switch to another input method (Win+Space), type a little, switch back to RustPinyin. Type `shi` → the candidate list still appears.
- [x] **C2.** Leave Notepad open. Repair or reinstall the MSI (run it again → Repair). Without restarting Notepad, type `shi` → the list still appears. (If it doesn't, sign out and in once, then note it here.)
- [ ] **C3 (optional, screen reader).** Turn on Narrator (Ctrl+Win+Enter). Type `shi` → Narrator reads the highlighted candidate. Turn Narrator off.

## D. Optional checks (design B.7a)

- [ ] **D1 (C-73, optional).** If you have two monitors at different scaling (e.g. 100% and 150%): drag Notepad between them and type `shi` on each → the list is sharp, right-sized, and next to the text.
- [ ] **D2 (C-65, optional).** In Resource Monitor → CPU, right-click `rpy-broker.exe` → Suspend Process. Type in Notepad → typing does not freeze. Then Resume Process.
- [ ] **D3 (C-64, optional).** The system Chinese/English toggle (Ctrl+Space) and a Shift tap both switch the mode, and the typing behaviour follows (as in B4).

## E. Uninstall (do this last)

- [x] **E1 (J-09).** Uninstall RustPinyin from Settings → Apps. Sign out and back in. RustPinyin is no longer in the input method list. Open Notepad and type → plain English.
- [ ] **E2.** Reinstall the MSI if you want to keep using it.

---

**Results** (to be filled in from your report):

- **2026-12-28, A0: pass**, reported by the user: v0.1.0 was installed and not removed first; after installing, Installed apps shows one RustPinyin, version 0.1.1. Tested with the MSI from CI run 52251961829 (`e670b1c`). The later MSI from run 52259927244 (`0bd88d9`) has the same installer sources, so the result carries over.
- **2026-12-29, all required items (A1-A3, B1-B15, C1, C2, E1): pass**, reported by the user ("all green", then confirmed that every required check passed), on their own PC. The installed product code `{ED440F5C-8383-43F5-8317-0A5EF033E8BF}` is that of the MSI from CI run 52284836124 (`751d73e`).
- **2026-12-29, typing after a window switch (fix note 0006; not a separate item above): pass**, reported by the user after signing in again with the `751d73e` build loaded: switch to another window and back, type `nihao` without re-selecting RustPinyin, then Space gives `你好`.
- B5, last step: the known limitation in CHANGELOG (Simplified mode gives `發展`); it does not block the release.
- C3 and D1-D3 (optional): not reported, recorded as "not run".
- The automated smoke suite was not run on a staging VM. The v0.1.0 results are in this file at tag `v0.1.0`.
