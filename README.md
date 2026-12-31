# RustPinyin

An open-source full-pinyin input method for Windows 11, written in Rust, using the Text Services Framework (TSF).

> **Status: pre-release (v0.1.2).** The MSI is unsigned and the automated smoke suite has not been run on a clean VM. See [CHANGELOG.md](CHANGELOG.md).

<!-- TODO: add a screenshot of the candidate window. -->

## Features

- Full-pinyin input for Windows 11 (build 22000 or later, x64), in Win32, WinUI/UWP and AppContainer apps.
- Pinyin segmentation with `'`, optional initials-only abbreviation (`bj` gives 北京; off by default), optional fuzzy pairs, sentence candidates, ranking and paging.
- A horizontal, minimal candidate window (light and dark themes, per-monitor DPI, UI Automation).
- A learned user dictionary (import, export, clear, backups, recovery).
- Shift switches Chinese/English; Ctrl+Shift+F switches Simplified/Traditional. Both scripts are real output: Simplified mode gives Simplified characters, and Traditional text is not rewritten.
- Words with more than one reading (學習, 國家) are in the lexicon.
- Light on memory: one copy of the dictionary data per app, 13 MiB once loaded (Linux measurement).
- Punctuation follows the mode.
- No settings app: options are in `config.toml`, and the `rpy-ctl` console tool manages the user dictionary.
- A per-user broker process, and a per-machine MSI installer.
- No network access and no logging of typed text.

## Install

Download the MSI and its `.sha256` file from the [Releases page](https://github.com/llffhh/RustPinyin/releases). The MSI is unsigned, so Windows SmartScreen shows a warning: click **More info**, then **Run anyway**. Sign out and in after installing, then select RustPinyin with Win+Space. Full steps are in [walkthrough.md](walkthrough.md).

## Keys at a glance

| Key | Action |
|-----|--------|
| Shift (tap) | Chinese / English |
| Ctrl+Shift+F | Simplified / Traditional |
| `1`-`9`, Space, mouse click | Choose a candidate |
| `/` / `.` (also PageDown / PageUp) | Next / previous page |
| Enter / Esc | Commit the pinyin as typed / cancel |

## Building from source

The Rust toolchain is pinned in `rust-toolchain.toml`.

```powershell
cargo build --release --workspace

# Build the dictionary data (same as .github/workflows/sdlc-ci.yml)
mkdir target/rpy-data
cargo run --release -p rpy-dictc -- rime --dict data/sources/rime-luna-pinyin/luna_pinyin.dict.yaml --essay data/sources/rime-essay/essay.txt --out target/rpy-data/system.rpylex --source "rime-luna-pinyin@84685a7 + rime-essay@d95eeae" --t2s-phrases data/sources/opencc/TSPhrases.txt --t2s-chars data/sources/opencc/TSCharacters.txt
cargo run --release -p rpy-dictc -- opencc --phrases data/sources/opencc/STPhrases.txt --chars data/sources/opencc/STCharacters.txt --out target/rpy-data/s2t.rpyconv --source "OpenCC@f850085"
cargo run --release -p rpy-dictc -- opencc --direction t2s --phrases data/sources/opencc/TSPhrases.txt --chars data/sources/opencc/TSCharacters.txt --out target/rpy-data/t2s.rpyconv --source "OpenCC@f850085"
```

To build the MSI, run `installer/build-msi.ps1` from the repository root. It needs the .NET SDK and installs WiX 7 as a pinned dotnet tool (`dotnet tool restore`); WiX 7 requires accepting the OSMF EULA (the script runs `wix eula accept wix7`, so read it first).

## Project layout

| Path | What it is |
|------|------------|
| `crates/rpy-engine` | Pinyin engine: segmentation, candidates, key handling |
| `crates/rpy-dict` | System lexicon and converter readers, learned user dictionary store |
| `crates/rpy-core` | Shared config, IPC protocol and types |
| `crates/rpy-broker` | Per-user broker process, the only writer of user data |
| `crates/rpy-tip` | The TSF text service DLL (`rpy_tip.dll`) and candidate window |
| `crates/rpy-ctl` | Console tool for the user dictionary and config |
| `crates/rpy-dictc` | Build tool that compiles the Rime and OpenCC data |
| `installer/` | WiX sources and the MSI build script |
| `data/`, `licenses/` | Pinned upstream data sources and licence texts |
| `tests/` | Acceptance and smoke tests |

## Contributing

Issues and pull requests are welcome. CI must pass: formatting, clippy, tests, SAST, secret scan and dependency scan.

## Licence

The code is licensed MIT OR Apache-2.0 ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). The dictionary data from Rime luna-pinyin and essay is LGPL-3.0, shipped as separate replaceable files. The OpenCC data (Simplified-to-Traditional and Traditional-to-Simplified) is Apache-2.0. See [NOTICE](NOTICE) and [licenses/](licenses/).
