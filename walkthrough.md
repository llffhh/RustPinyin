# RustPinyin 0.1.2 walkthrough

RustPinyin is a Pinyin input method for Windows 11 (build 22000 or later, 64-bit). It has no settings
window and no toolbar. This is a pre-release.

## 1. Download and check the checksum

From the GitHub release, download `RustPinyin-0.1.2-x64.msi` and `RustPinyin-0.1.2-x64.msi.sha256`.
In PowerShell, in the folder you saved them to:

```powershell
(Get-FileHash .\RustPinyin-0.1.2-x64.msi -Algorithm SHA256).Hash
Get-Content .\RustPinyin-0.1.2-x64.msi.sha256
```

The two values must match (ignore upper and lower case). If they do not, do not install the file.

## 2. Install

1. Double-click the MSI.
2. The installer is unsigned, so SmartScreen may say "Windows protected your PC". Click **More info**,
   then **Run anyway**. If Smart App Control blocks the file, you must turn it off or wait for a signed release.
3. Approve the administrator prompt. The install is per machine, into `C:\Program Files\RustPinyin`.
4. **Sign out and sign back in.** This starts the background broker and lets running apps see the new input method.

The installer adds the input method to your Chinese (Simplified, China) language. It adds no Start menu
entry, no shortcut and no PATH change. A silent install is possible with `msiexec /i RustPinyin-0.1.2-x64.msi /qn`.

**Upgrading from 0.1.1 or 0.1.0:** run the new MSI; do not uninstall first. The old broker runs until you sign
out, so step 4 matters. Your dictionary and `config.toml` are kept, including every learned word. To go back to
0.1.1, uninstall 0.1.2 and install 0.1.1: the learned words are kept. Do not run the 0.1.0 MSI afterwards.

## 3. Select the input method

Press **Win+Space** until RustPinyin appears, or pick it from the language switcher in the taskbar.

## 4. Keys

| Key | What it does |
|-----|--------------|
| Letters `a`-`z` | Start or extend a composition. The pinyin is shown underlined in the app, and the candidate list appears. |
| `'` | Separate syllables, for example `xi'an`. |
| Shift (tap on its own) | Switch between Chinese and English mode. Shift held with another key does not switch. |
| Ctrl+Shift+F | Switch between Simplified and Traditional output. Simplified mode gives Simplified characters (`xuexi` gives 学习); Traditional mode gives 學習. |
| Number keys `1`-`9` | Choose that candidate on the page. |
| Space | Choose the highlighted candidate. |
| Enter | Commit the pinyin text as shown, with no learning. |
| Esc | Cancel the composition. |
| `/`, PageDown, Down | Next page. |
| `.`, PageUp, Up | Previous page. |
| Left, Right | Move the highlight. |
| Mouse click | Click a candidate to choose it. |

Punctuation follows the mode: in Chinese mode `,` gives `，` and so on, and in English mode the plain
character is typed. While composing, a punctuation key other than `/`, `.` and `'` first commits the highlighted candidate.
Choosing part of the input converts that part, and the rest stays for the next choice. The phrase you
build is learned and ranked first the next time.

Typing in a password field is passed through, and nothing is learned there. This is also noticed right after
you switch to RustPinyin.

What you learn is stored as Traditional text, and it appears in both scripts.

## 5. Options: `config.toml`

Find the file with:

```powershell
& "C:\Program Files\RustPinyin\rpy-ctl.exe" config-path
```

The broker creates a commented template on first run. Edit it with any text editor. Changes are picked up
no later than the start of your next composition.

```toml
schema = 1
[input]
fuzzy = []                  # any of "z-zh","c-ch","s-sh","l-n","f-h","r-l","an-ang","en-eng","in-ing","ian-iang","uan-uang"
abbreviation = false        # true: initials only, for example bj gives 北京
traditional_hotkey = true   # false turns Ctrl+Shift+F off (it then reaches the app)
[candidates]
page_size = 5               # 3 to 9
[dictionary]
learning = true
[appearance]
theme = "system"            # "system" | "light" | "dark"
font_size_pt = 0            # 0 = default 12, otherwise 9 to 24
```

An unknown key or an out-of-range value makes the file invalid. The input method then keeps the last valid
settings. Check the file with `rpy-ctl check-config`.

## 6. `rpy-ctl` commands

Run `rpy-ctl.exe` from a terminal (it is in `C:\Program Files\RustPinyin`).

| Command | What it does |
|---------|--------------|
| `status` | Show the state of the broker and the user dictionary. |
| `export <file>` | Write the learned dictionary to a file. |
| `import <file>` | Add words from a file; prints added, merged and skipped counts. |
| `clear --yes` | Erase the learned dictionary. |
| `restore-backup --yes` | Go back to the latest dictionary backup. |
| `config-path` | Print the full path of `config.toml`. |
| `check-config` | Check `config.toml`; prints `OK` or the error with the key and line. |
| `enable` | Add RustPinyin to your Chinese (China) input methods again. |
| `shutdown` | Stop the running broker. |
| `delete-my-data --yes` | Stop the broker and delete `%LOCALAPPDATA%\RustPinyin\`. |

Destructive commands do nothing without `--yes`.

## 7. Uninstall

Use **Settings > Apps > Installed apps > RustPinyin > Uninstall**. A copy of the DLL still loaded in a
running app is removed at the next restart. Your learned dictionary and `config.toml` in
`%LOCALAPPDATA%\RustPinyin\` are kept. Run `rpy-ctl delete-my-data --yes` before you uninstall if you want them gone.

## 8. Privacy

The input method, the broker and `rpy-ctl` use no network. Typed text is not logged.

## 9. Licences and data sources

- RustPinyin is dual-licensed MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
- The system lexicon `system.rpylex` is compiled from Rime data: rime-luna-pinyin (commit
  `84685a7e7793e43278ca29368977b79d74d37a03`) and rime-essay (commit `d95eeae056df429ecf993038c325a216f0b28c5b`),
  licensed LGPL-3.0. It is a separate data file in `C:\Program Files\RustPinyin\data`, not linked into any
  program, and can be replaced. The sources and exact commits are in `data/sources/SOURCES.toml`
  and are installed with the product. The `rpy-dictc` tool rebuilds the lexicon from them.
- The converters `s2t.rpyconv` (Simplified to Traditional) and `t2s.rpyconv` (Traditional to Simplified) are
  compiled from OpenCC (commit `f850085cf06f08a0a952336b60eccd9d182ab082`), licensed Apache-2.0.
- All licence texts and the NOTICE are in `C:\Program Files\RustPinyin\licenses`.
