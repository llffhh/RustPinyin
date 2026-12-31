# Changelog

All notable changes to RustPinyin are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [0.1.2] - Unreleased

Feature and bug-fix release. **Pre-release:** see "Known limitations". No data is migrated: your learned
words are kept, and you can go back to 0.1.1 without losing them. Sign out and in after installing.

### Changed

- Simplified mode now outputs Simplified characters. Traditional text is no longer rewritten when
  Simplified is off, so words such as 證明了 and 干擾 stay as they are.
- Common words that contain a character with more than one reading, such as 學習 and 國家, are now in the
  system lexicon. Both scripts show them (学习, 国家 in Simplified).
- Lower memory use. On Linux, the three data files take 13.0 MiB instead of 22.8 MiB once loaded, and
  loading peaks at 28.0 MiB instead of 38.9 MiB. All windows of one app share a single copy.
- The `.sha256` file next to the MSI now ends its line with LF, so `sha256sum -c` accepts it.

### Fixed

- Right after you switch to RustPinyin, the candidate window already follows the text when the host
  scrolls or moves it.
- A field that changes to a password field right after you switch to RustPinyin is now noticed.
- A document that is not in focus can no longer push a context change that drops your composition.

### Known limitations

- The MSI is **unsigned**. Windows SmartScreen shows a warning, and Smart App Control may block it.
- The automated smoke suite has not been run on a clean VM. The release checklist is run by hand on one
  PC instead.
- With initials-only abbreviation turned on and a very large imported user dictionary (about 200,000
  unusual entries), a key press can take up to about 0.9 s. The default dictionary and normal use are not
  affected.
- A word that is not in the base dictionary and whose correct reading is a rare one is offered only under
  the common reading. Type it character by character; it is then learned.
- Upgrading from v0.1.0: the old broker keeps running until you sign out. Windows may ask to close
  RustPinyin or to restart. Do not run the v0.1.0 MSI after upgrading.
- Only x64 is supported.

## [0.1.1] - 2026-12-29

Security and bug-fix release. **Pre-release:** see "Known limitations". Every v0.1.0 user should upgrade.
Sign out and in after installing.

### Changed

- Paging keys: `/` is next page and `.` is previous page (they were `=` and `-`). PageDown, PageUp, Down
  and Up are unchanged. While composing, `.` no longer commits the candidate followed by `。`; when idle it
  still types `。`.
- Initials-only abbreviation (`bj` gives 北京) is now **off by default**. An existing `config.toml` is not
  changed: the v0.1.0 template wrote `abbreviation = true`, so it stays on until you edit the file.
- Traditional output and the lexicon use Taiwan standard character forms (for example 吃, 為, 裡, 群
  instead of 喫, 爲, 裏, 羣).
- The package language is now Chinese (Taiwan), LCID 1028 (it was 2052).
- Dependencies: `rusqlite` 0.44.0 (bundled SQLite 3.55.0) and `serde` 1.0.230. `memmap2` is removed.

### Added

- `rpy-ctl shutdown` stops the running broker. The installer uses it when removing the product.
- Ctrl+Delete, the shortcut that forgets the highlighted learned candidate, now reaches the input method.
- `check-config` and schema errors include the line number.

### Fixed

- Upgrade detection (C-87): a new version now finds and replaces an installed version whose package
  language is different, such as v0.1.0.
- The installer no longer hangs while starting the broker.
- Long syllables such as `yue` and `jia` are no longer crowded out by `yu` and `ji`.
- Words with an apostrophe, such as `xi'an`, match whole words and are learned.
- A Shift tap now works in hosts that skip `OnKeyDown` for keys the input method does not take.
- The candidate window follows the text when the host scrolls or moves it, and no longer keeps a pointer
  to a window that was destroyed with its owner.
- A newly connected app no longer misses a user dictionary update that happens while it connects (C-47).
- A busy or locked user dictionary is no longer treated as corrupt, and a backup is checked before it
  replaces the live dictionary.
- The candidate window class is unregistered outside `DllMain`.

### Security

- Password fields: the input scope is read again before each composition, so pages that switch between
  normal and password fields without a focus event are recognised.
- Broker pipe and shared memory: explicit access lists that block lower-integrity processes, unpredictable
  section names, limits on connections and message sizes, and time limits on reads and writes.
- Identity checks: both ends must be the same user in the same session, and the client checks that the
  pipe is served by the installed `rpy-broker.exe`.
- `rpy-ctl` does not start the broker from an elevated shell.
- Import and export refuse links, device names, network paths and `..`. Export replaces the file atomically.
- Installer: the install folder is fixed to Program Files and its permissions no longer inherit.
- Size limits on dictionary, config and state files.

### Known limitations

- The MSI is **unsigned**. Windows SmartScreen shows a warning, and Smart App Control may block it.
- Upgrading from v0.1.0: the old broker keeps running until you sign out. Windows may ask to close
  RustPinyin or to restart.
- Do not run the v0.1.0 MSI after upgrading. It cannot see the newer version and would install next to it.
- The automated smoke suite has not yet been run on a clean VM.
- Only x64 is supported.

## [0.1.0] - 2026-12-13

First release. **Pre-release:** see "Known limitations".

### Added

- Full-pinyin input for Windows 11 (build 22000 or later, x64) as a Text Services Framework (TSF)
  input method written in Rust. It loads in Win32, WinUI/UWP and AppContainer apps.
- Pinyin segmentation with the `'` separator, initials-only abbreviation (`bj` gives 北京), optional
  fuzzy pairs, a sentence candidate built from single words, ranking, paging, and picking a word for
  part of the input.
- A horizontal, minimal candidate window: one flat row, light and dark themes, never takes focus,
  follows the caret, per-monitor DPI and multi-monitor aware, and exposed to UI Automation.
- A learned user dictionary: frequency and recency ranking, phrases learned from partial selections,
  import, export, clear, backups, and recovery from a corrupt file.
- Shift tap switches between Chinese and English mode.
- Ctrl+Shift+F switches between Simplified and Traditional output (OpenCC-based conversion).
- Punctuation follows the mode: Chinese punctuation in Chinese mode, English punctuation in English mode.
- No settings app. Options are in `config.toml` (a commented template is created on first run), and
  the `rpy-ctl` console tool handles the user dictionary (`status`, `export`, `import`, `clear`,
  `restore-backup`), `check-config`, `config-path`, `enable` and `delete-my-data`.
- A per-user broker process with no window. It is the only writer of user data.
- A per-machine x64 MSI installer (built in CI with WiX). It refuses Windows builds below 22000.
- No network access from the input method, the broker or `rpy-ctl`, and no logging of typed text.

### Fixed

- Install-folder ACL (C-85): the MSI replaced the folder's permissions and removed the read access
  of ordinary users, so a non-elevated account could not load the input method or start the broker.
  Users now get Read & Execute, and only administrators, SYSTEM and TrustedInstaller can write.
- Candidate window after a DLL reload (C-71, C-68): the candidate window never appeared after the
  input method DLL was unloaded and loaded again in a running process (for example after a reinstall
  or an input-method round trip). It now survives the reload.

### Security

- Updated `serde_json` from 1.0.154 to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650,
  RUSTSEC-2026-0659).

### Known limitations

- The MSI is **unsigned**. Windows SmartScreen shows a warning, and Smart App Control may block it.
- The automated smoke suite has not yet been run on a clean VM. The release checklist was run by hand
  on one PC instead. For this reason v0.1.0 is a pre-release.
- A pre-existing issue, tracked for a later fix: when `DestroyWindow` fails on a window owned by a
  foreign thread, the candidate window code keeps a dangling pointer to it.
- Only x64 is supported. x86 and ARM64 hosts, Taiwan and Hong Kong Traditional variants, and a Store
  listing are planned for later milestones.

[0.1.2]: https://github.com/llffhh/RustPinyin/releases/tag/v0.1.2
[0.1.1]: https://github.com/llffhh/RustPinyin/releases/tag/v0.1.1
[0.1.0]: https://github.com/llffhh/RustPinyin/releases/tag/v0.1.0
