# Changelog

All notable changes to RustPinyin are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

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

[0.1.0]: https://github.com/llffhh/RustPinyin/releases/tag/v0.1.0
