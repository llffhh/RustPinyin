# RustPinyin v0.1.0 — manual release checklist

Run on your own PC instead of the staging VM, by your decision on 2026-12-13. Use the MSI built from the merged `main` branch, or the current one at `target\installer\RustPinyin-0.1.0-x64.msi`.

**How to report:** tick each box, or write what happened next to it. Anything marked *(optional)* can be skipped, and is then recorded as "not run".

## A. Install

- [x] **A1.** Uninstall any existing RustPinyin (Settings → Apps → Installed apps), then install the MSI and approve the admin prompt.
- [x] **A2.** Sign out and back in. In Task Manager → Details, `rpy-broker.exe` is running. No RustPinyin window, tray icon or toolbar appears anywhere.
- [x] **A3.** Switch to RustPinyin with Win+Space. The taskbar shows the Chinese (Simplified) indicator.

## B. Typing (in Notepad unless stated)

- [x] **B1 (J-01).** Type `nihao`, then Space → `你好`. The candidate list disappears after the commit.
- [x] **B2 (J-02).** Type `shi`. One horizontal row of candidates appears just under the text. Press `=` (next page), then `3` → the third word on page 2 is committed. Also try `-` (previous page) and clicking a candidate with the mouse.
- [x] **B3 (J-03, learning).** Type `shi` and pick candidate 4 (note the word). Type `shi` again: that word is now candidate 1. Press Space: it is committed.
- [x] **B4 (J-04, Shift and punctuation).** Type `ni`, tap Shift → `ni` is committed as letters, and you are in English mode. Type `ok,` → ASCII comma `,`. Tap Shift again, type `,` → Chinese comma `，`.
- [x] **B5 (J-05, Simplified/Traditional).** Press Ctrl+Shift+F, type `fazhan`, then Space → `發展`. Close Notepad, open it again, type `fazhan`, then Space → still `發展`. Press Ctrl+Shift+F, type `fazhan`, then Space → `发展`.
- [x] **B6 (J-06, config).** Open `%LOCALAPPDATA%\RustPinyin\shared\config.toml` in Notepad and set `page_size = 7` (keep the rest). Save. Type `shi`: the row shows 7 candidates. Then set it back.
- [x] **B7 (J-07, password box).** In a browser sign-in page, click the password box (don't submit anything) and type `nihao` → no candidate list; the box gets the plain letters.
- [x] **B8 (J-08, sandboxed app).** In the Weather app's search box, type `nihao`, then Space → `你好`.
- [x] **B9.** Repeat B1 and B2 in Edge (address bar and a web page text box) and in File Explorer (the search box, or renaming a file).

## C. The fix we just made (fix note §6 tests 5–6)

- [x] **C1.** With Notepad open and RustPinyin active, switch to another input method (Win+Space), type a little, switch back to RustPinyin. Type `shi` → the candidate list still appears.
- [x] **C2.** Leave Notepad open. Repair or reinstall the MSI (run it again → Repair). Without restarting Notepad, type `shi` → the list still appears. (If it doesn't, sign out and in once, then note it here.)
- [x] **C3 (optional, screen reader).** Turn on Narrator (Ctrl+Win+Enter). Type `shi` → Narrator reads the highlighted candidate. Turn Narrator off.

## D. Optional checks (design B.7a)

- [x] **D1 (C-73, optional).** If you have two monitors at different scaling (e.g. 100% and 150%): drag Notepad between them and type `shi` on each → the list is sharp, right-sized, and next to the text.
- [x] **D2 (C-65, optional).** In Resource Monitor → CPU, right-click `rpy-broker.exe` → Suspend Process. Type in Notepad → typing does not freeze. Then Resume Process.
- [x] **D3 (C-64, optional).** The system Chinese/English toggle (Ctrl+Space) and a Shift tap both switch the mode, and the typing behaviour follows (as in B4).

## E. Uninstall (do this last)

- [x] **E1 (J-09).** Uninstall RustPinyin from Settings → Apps. Sign out and back in. RustPinyin is no longer in the input method list. Open Notepad and type → plain English.
- [x] **E2.** Reinstall the MSI if you want to keep using it.

---

**Results** (to be filled in from your report):

- **2026-12-13: all items pass**, reported by the user ("all pass"), on their own PC (Windows 11 Home build 26300) with the MSI built locally from `06d9673` (before the serde_json bump in `0bc362c`, which changes no runtime behaviour the checklist covers). Optional items C3 and D1–D3 are included in "all pass".
- **Smoke suite waiver:** the automated smoke suite (`rpy-smoke`, J-01..J-09 plus `c71_j02_candidate_window_after_input_method_round_trip`) was **not run on a staging VM**. The user decided to test by hand instead ("I think I can test it myself", 2026-12-13). This checklist covers the same journeys manually. Recommended: publish v0.1.0 as a GitHub **pre-release** and run the smoke suite on a VM before v1.0 (to be confirmed by the user at release time).
