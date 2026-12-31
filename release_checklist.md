# RustPinyin v0.1.2 — manual release checklist

Run on your own Windows 11 PC. Use the `RustPinyin-msi` artifact from the CI run of the commit to be released (pull request or `main`), file `RustPinyin-0.1.2-x64.msi`. The v0.1.1 results do not carry over: v0.1.2 changes the output, the data files and the candidate window code.

Uninstalling is **not** required: item A1 upgrades the installed 0.1.1 in place.

**Switching between two 0.1.2 builds:** they have the same version number, so Windows Installer does not replace one with the other and lists both. Uninstall the old build, sign out and in, then install the new one.

**How to report:** tick each box, or write what happened next to it. Anything marked *(optional)* can be skipped, and is then recorded as "not run".

## A. Install and upgrade

- [ ] **A1 (upgrade, learned words kept).** With v0.1.1 installed and a few learned words (type `shi`, pick candidate 4; note the word), install the v0.1.2 MSI without uninstalling. Settings → Apps lists **one** RustPinyin, version 0.1.2. Note any files-in-use or restart prompt.
- [ ] **A2.** Sign out and back in. In Task Manager → Details, exactly one `rpy-broker.exe` is running. Switch to RustPinyin with Win+Space. Type `shi`: the word you learned under 0.1.1 is still candidate 1. `rpy-ctl.exe status` counts the entries.
- [ ] **A3 (checksum).** In PowerShell, `Get-FileHash` of the MSI matches the `.sha256` file from the release (the file has LF line ends).

## B. Simplified and Traditional output (in Notepad)

Start in Simplified mode (the default). Type each pinyin, then Space.

- [ ] **B1.** `fazhan` → `发展`. `xuexi` → `学习`. `kanzhe` → `看着`. `zhuzuo` → `著作`. `zhengmingle` → `证明了`. `ganrao` → `干扰`. `yushi` → `于是` (the first candidate may differ, but it has no Traditional characters).
- [ ] **B2.** Press Ctrl+Shift+F for Traditional. `fazhan` → `發展`. `xuexi` → `學習`. `kanzhe` → `看著`. `zhuzuo` → `著作`. `zhengmingle` → `證明了`. `ganrao` → `干擾`. `yushi` → `於是`. Each is Traditional text, and nothing is rewritten wrongly.
- [ ] **B3 (learning, both scripts).** In Simplified mode type `shi`, pick a word and note it. Type `shi` again: it is candidate 1. Switch to Traditional (Ctrl+Shift+F) and type `shi`: the same word is candidate 1, in Traditional characters. Then learn a word in Traditional mode and check it in Simplified mode.
- [ ] **B4 (common words).** `guojia` → `国家` (Simplified) and `國家` (Traditional) among the first candidates.
- [ ] **B5 (earlier behaviour).** `nihao` → `你好`. `/` is next page, `.` is previous page. A Shift tap switches Chinese/English once.

## C. Candidate window and password fields (the fix for 0.1.2)

- [ ] **C1 (Notepad).** Open Notepad with a long text, scrolled so you can scroll further. Switch to another input method and then to RustPinyin with Win+Space. Right away (no other click), type `shi`, and scroll the text with the mouse wheel: the candidate window follows the text.
- [ ] **C2 (browser).** The same in a browser text box on a page that can scroll (for example a long page with a text area): the candidate window follows the scrolling right after the switch.
- [ ] **C3 (password field).** In a browser sign-in page, select RustPinyin in the user name box. Then press Tab into a field that the page turns into a password field (for example the password step of a two-step sign-in), and type `nihao` there. No candidate list appears and the field gets the plain letters. If your page has no such field, write "not run".
- [ ] **C4 (composition kept).** Type `nihao` without pressing Space, and leave the text there while a page in the browser updates itself (for example a page that refreshes). The composition is not dropped. *(If you cannot find such a page, write "not run".)*

## D. Optional

- [ ] **D1 (memory, optional).** In Task Manager → Details, add the column "Memory (private working set)". With Notepad active and RustPinyin loaded, note the value for `notepad.exe` and for a browser process. Compare with 0.1.1 if you still have a note of it. The Linux measurement is 13.0 MiB kept per process, down from 22.8 MiB.
- [ ] **D2 (downgrade, optional).** Uninstall 0.1.2, install the 0.1.1 MSI, sign out and in. `rpy-ctl.exe status` still counts every entry, including the words learned under 0.1.2. Then install 0.1.2 again.
- [ ] **D3 (abbreviation, optional).** With `abbreviation = true` in `config.toml`, `bj` gives `北京`.

---

**Results** (to be filled in from your report):

- Not run yet.
- The automated smoke suite is not run on a clean VM: the user decided on 2026-12-31 not to set up a VM.
- The v0.1.1 results (all required items pass, 2026-12-29, MSI from CI run 52284836124, `751d73e`) are in this file at tag `v0.1.1`. The v0.1.0 results are at tag `v0.1.0`.
