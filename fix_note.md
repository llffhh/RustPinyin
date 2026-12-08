# fix_note.md — Install folder ACL locks out ordinary users

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Feature branch / worktree:** `feature/m1-pinyin-ime` — `E:\Project\RustPinyin\.claude\worktrees\m1-pinyin-ime`
> **Design:** `design.md` revision 4 (approved). This fix does not edit it.
> **Found in:** the MSI built from `installer/RustPinyin.wxs` at `17faf21`, installed by the user on Windows 11 build 26300
> **Date:** 2026-12-08
> **Status:** APPROVED as a Fix path change by the user on 2026-12-08 ("Approve fix note")

---

## 1. The defect

After a successful per-machine install, **the user cannot type Chinese in any ordinary (non-elevated) app.**

What works:
- The product is listed in installed apps.
- `HKCR\CLSID\{B7E3A1C4-5D2F-4E86-9B0A-3C7F1D2E8A65}\InprocServer32` = `C:\Program Files\RustPinyin\bin\0.1.0\rpy_tip.dll`.
- The profile was added to the user's zh-CN (0804) input methods.
- `HKLM\…\Run\RustPinyinBroker` exists.

What fails:
- A non-elevated account gets "Access is denied" when it lists `C:\Program Files\RustPinyin`, and `icacls` on the folder is denied too.
- No `rpy-broker.exe` process is running after logon.

**Cause.** The `InstallFolderAcl` component (`installer/RustPinyin.wxs`, around line 76) applies
`<PermissionEx Sddl="D:(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;<TrustedInstaller>)">`.
Windows Installer writes this to `MsiLockPermissionsEx` and **replaces** the folder's DACL with it. The grant inherited from Program Files (BUILTIN\Users: Read & Execute) is therefore lost, and every installed file inherits the reduced DACL.

The comment above the component assumed the entries would be *merged* with the inherited ACEs ("the result is the same whether Windows Installer merges the entries or replaces the DACL"). That assumption is wrong for the Users grant, which is not repeated in the SDDL.

**Consequences:**

| Who | Effect |
|---|---|
| Medium-integrity desktop hosts (Notepad, browsers, Office, …) | Cannot load `rpy_tip.dll`; TSF falls back silently, so nothing gets composed |
| AppContainer hosts (Store apps, Start search) | **Also broken.** An AppContainer access check is a *dual* check: the token's user and group SIDs must be granted access, **and** the AppContainer SID (or ALL APPLICATION PACKAGES) must be granted access. With no Users grant, the S-1-15-2-1 and S-1-15-2-2 ACEs alone are not enough |
| Broker | `HKLM\…\Run` starts `rpy-broker.exe` as the logged-on (non-admin) user, which cannot execute it, so no broker runs, no user layer exists and nothing is learned |
| `rpy-ctl` | Cannot be run by the user (`status`, `export`, `enable`, …) |
| Elevated hosts (an admin token with BA enabled) | **Still work**, through the `BA` Full Control ACE. This is a quick way to confirm the diagnosis: an elevated Notepad can type Chinese and a normal one cannot |
| Secure desktop / LogonUI (SYSTEM) | Still works, through the `SY` ACE |

**How to reproduce:**
1. Build the MSI at `17faf21` (CI job) and install it on a Windows 11 x64 machine from an account that is a standard user, or an admin running non-elevated.
2. Run `Get-ChildItem "C:\Program Files\RustPinyin"` in a non-elevated shell: Access is denied.
3. Run `icacls "C:\Program Files\RustPinyin"` in an elevated shell: the DACL holds only the five ACEs above, with no `BUILTIN\Users`.
4. Select RustPinyin in non-elevated Notepad and type `nihao` + Space: Latin text, no composition, no candidate window.
5. Run `Get-Process rpy-broker`: nothing is running.

## 2. Clauses the defect violates

| ID | What it requires | How it is violated |
|---|---|---|
| **C-84** (Install) | Installing produces a working IME for the installing user: files under Program Files, the TIP registered, the broker started by HKLM Run, the IME enabled for that user | Everything is registered, but the user's processes cannot read or execute the installed files |
| **C-66** (Data loading) | The TIP opens `<install>\data\system.rpylex` and `s2t.rpyconv` read-only | Not reachable: the DLL itself cannot load, and the data files cannot be opened (E-03) |
| **C-65 / B.5** (broker start) | The broker is started by HKLM Run at logon (or `ConnectOrLaunch` from a Medium host) | `rpy-broker.exe` cannot be executed by the user |
| **C-52** (Broker executable) | The broker runs per user session | It never starts |
| **C-80–C-83** (`rpy-ctl`) | The user can run `rpy-ctl` | Execution is denied |
| **J-01** | Full pinyin in Notepad: `nihao` + Space gives `你好` | Fails |
| **J-08** | Sandboxed host composes `你好` | Fails (dual access check, see above) |
| **R-01** | A TSF text service that loads in every kind of host | Loads only in elevated and SYSTEM hosts |
| **C-85** (ACLs) | AppContainer SIDs get Read & Execute, inherited; only Administrators, SYSTEM and TrustedInstaller can write | **Not violated as written.** It is the *implementation site* of the defect: the SDDL implements C-85's two AppContainer grants and its write rule, but leaves out the ordinary read access that C-84, C-65, C-66 and J-01 depend on |

## 3. Proposed correction

In `installer/RustPinyin.wxs`, `InstallFolderAcl`, add an inherited Read & Execute ACE for **BUILTIN\Users** (`BU`, S-1-5-32-545) to the SDDL:

```
D:(A;OICI;GRGX;;;BU)(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464)
```

and correct the misleading comment above the component: the DACL is *replaced*, so every grant the folder needs must be listed.

**Why BUILTIN\Users and not Authenticated Users:**
- It is exactly the grant Program Files itself gives.
- `Users` already contains INTERACTIVE and Authenticated Users by default.
- It keeps the installed folder's effective DACL equal to the Program Files default plus nothing new.
- Authenticated Users (`AU`) would also work, but it differs from the Windows default for no benefit.

**What the result must satisfy** (the Coder chooses the exact WiX expression; adding `BU` is the expected minimal edit): on the install folder and on every installed file and subfolder, the effective DACL grants:
- Read & Execute to BUILTIN\Users, ALL APPLICATION PACKAGES and ALL RESTRICTED APPLICATION PACKAGES;
- Full Control to SYSTEM, Administrators and TrustedInstaller;
- no write access to anyone else.

**Out of the fix's scope** (record only):
- **The user's machine today.** The fixed MSI has the same ProductVersion (0.1.0), so it does not major-upgrade over the broken install. The user should **uninstall 0.1.0, then install the fixed MSI**.
- **Interim workaround, if wanted before the fix ships:** from an elevated prompt, `icacls "C:\Program Files\RustPinyin" /grant *S-1-5-32-545:(OI)(CI)RX /T`, then sign out and back in, so the Run key starts the broker.
- **Version:** no version bump is part of this fix.

## 4. Blast radius

- **Code that changes:** one component, `installer/RustPinyin.wxs` → `InstallFolderAcl` (the SDDL string and its comment). Nothing in the Rust crates, `build-msi.ps1` or the CI workflow changes.
  - *Amendment (orchestrator, 2026-12-08):* one step was added to the `installer` job of `.github/workflows/sdlc-ci.yml` to run the locked §6 test 2 against the CI-built MSI. This is test wiring only, with no product change; the Auditor accepted it within the Fix-path classification.
- **Callers and dependants of that folder** (behaviour restored, no change to them): `rpy_tip.dll` in every host, `rpy-broker.exe` (HKLM Run, `ConnectOrLaunch`), `rpy-ctl.exe`, and the data files read by the TIP.
- **Uninstall, upgrade and repair:** these run elevated, so they are unaffected by the user grant. A future major upgrade reapplies the corrected `MsiLockPermissionsEx` row.
- **Tests:** new reproducing tests in `tests/acceptance/` (Reviewer, step 2). No existing test changes.

## 5. Why this qualifies for the Fix path

| Rule (standard_sdlc.md, Fix Path) | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | **Yes** | C-84, C-65/B.5, C-66 and J-01 require the IME and the broker to work for the installing (non-elevated) user. That is impossible without ordinary read and execute access to the install folder |
| Section A does not change | **Yes** | C-85 says the folder "grants Read & Execute to" the two AppContainer SIDs (a minimum, not an exhaustive list of readers), and "only Administrators, SYSTEM and TrustedInstaller can write" (exhaustive, and still true after the fix). Adding a Users *read* grant satisfies C-85 word for word |
| No schema or data migration | **Yes** | An installer ACL only; no user data is touched |
| No new dependency | **Yes** | — |
| No trust-boundary change | **Yes** | TB-6 (installer ↔ system) is unchanged. Ordinary users reading Program Files is the Windows default, and no new writer is added. The AppContainer boundary is unchanged: sandboxed hosts already had to be able to read these files (C-85, B.3) |

**Conclusion:** it qualifies. The fix restores behaviour the approved contract already requires and stays within C-85 as written.

**The other reading, for the user's decision.** One could read C-85 as the *complete* list of who may read the folder. Under that reading the fix would contradict C-85, and the change becomes a design change (full workflow, Phase 1). I do not recommend that reading: it would make C-84, C-65 and J-01 impossible to satisfy. But if you prefer C-85 to say this explicitly, the minimal `design.md` wording change is:

> **C-85 ACLs.** The install directory grants Read & Execute to **BUILTIN\Users (S-1-5-32-545),** ALL APPLICATION PACKAGES (S-1-15-2-1) and ALL RESTRICTED APPLICATION PACKAGES (S-1-15-2-2), inherited by every file. Only Administrators, SYSTEM and TrustedInstaller can write.

Taking that wording means running it as a (one-line) full change: Phase 1 approval of revision 5, then Phase 1.5 for C-85. My recommendation is the Fix path now, and fold that clarification into the next design revision whenever one happens.

## 6. Reproducing tests the Reviewer should lock (step 2)

At least one per violated clause, each naming its IDs. All three fail at `17faf21`.

1. **Acceptance, portable, runs in `cargo test -p rpy-acceptance`: `c85_c84_install_folder_sddl_grants_users_read`.**
   - Reads `installer/RustPinyin.wxs` (workspace-relative) and finds the `PermissionEx` on the install folder's `CreateFolder`.
   - Parses its SDDL and requires:
     - (a) an Allow ACE for `BU` (or `S-1-5-32-545`), with `OI` and `CI`, that includes generic read and execute (`GRGX`, `GA`, `FA`, or the equivalent `FRFX`/`0x1200a9`);
     - (b) the same for `S-1-15-2-1` and `S-1-15-2-2`;
     - (c) no write-capable ACE (`GA`, `GW`, `FA`, `FW`, `WD`, `WO`, `SD`) for any SID other than `SY`, `BA` and the TrustedInstaller SID.
   - Fails today on (a).
   - This catches the regression without an MSI, so it runs on the developer PC and in CI.
2. **Acceptance, Windows, CI only (optional but recommended): `c85_built_msi_lock_permissions_grant_users_read`.**
   - Opens the CI-built MSI (path from `RPY_SMOKE_MSI`, the variable the smoke suite already uses) with the Windows Installer database API.
   - Reads the `MsiLockPermissionsEx` row for `INSTALLFOLDER` and applies the same checks as test 1.
   - When the variable is not set, the test fails with a clear message, like the C-24 latency test. This checks what is actually shipped, not just the source.
3. **Smoke, post-install, on the staging VM, run from a non-elevated token: `c84_j01_standard_user_can_use_install`.**
   - Listing the install folder succeeds.
   - `bin\<version>\rpy_tip.dll`, `data\system.rpylex` and `data\s2t.rpyconv` open for reading.
   - `icacls` (or `GetNamedSecurityInfo`) on the folder succeeds, and shows `BUILTIN\Users:(OI)(CI)(RX)` plus the two AppContainer grants.
   - `rpy-ctl status` exits 0. This proves `rpy-broker.exe` and `rpy-ctl.exe` are executable by the user and that the broker starts.
   - Then J-01 runs as before. J-08 (AppContainer) should be re-run in the same session, since the dual access check made it fail too.
   - It must assert it is running non-elevated (token elevation type limited, or a standard-user account). The defect is invisible from an elevated test process, which is likely why the earlier smoke run only confirmed the build check.

## 7. Other defects visible from this report

1. **The broker Run key and `rpy-ctl`** fail for the same reason. The same change fixes them, so no separate fix is needed (covered in §2 and by test 3).
2. **The AppContainer hosts (J-08)** were broken too, because of the dual access check. The same change fixes them.
3. **The misleading WiX comment** (that "merge or replace gives the same result") caused the defect. Correcting it is part of this fix.
4. **Smoke coverage gap.** The earlier smoke run on the installed MSI did not exercise a non-elevated user. Test 3 adds that. Recommendation for Phase 4: run the whole smoke suite from a non-elevated session; only the install and uninstall steps elevate.
5. **No other defect is visible** in what was reported. Registration (C-56), profile enabling (C-82 mechanism) and the Run key value itself (C-84) all behaved as specified.

## 8. task.md

The Fix path's step 1 normally fills `task.md` with the fix items. This feature's `task.md` is still the live M1 checklist (Coder iterations and checkpoints), and I was asked to write only `fix_note.md`, so I have not changed it. On approval, the orchestrator should append a "Fix: install folder ACL" section with these items (or ask me to):
- `installer/RustPinyin.wxs` — the `InstallFolderAcl` SDDL grants BU Read & Execute, inherited, and the comment is corrected.
- The reproducing tests above pass, and the full acceptance suite and every unit test pass (Fix path regression check).
- The diff stays within `installer/RustPinyin.wxs` (Fix path scope check).
