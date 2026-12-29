# fix_note.md — Installing the next version over v0.1.0 is not a major upgrade

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Branch:** `claude/project-thread-bgb9co` (from main `227bdfc`)
> **Design:** `design.md` (approved). This fix does not edit it.
> **Found in:** `installer/RustPinyin.wxs` after commit `989a276`, compared with the released v0.1.0 MSI
> **Date:** 2026-12-28
> **Status:** APPROVED by the user on 2026-12-28, with §4 as a documented limitation; the 0.1.1 version bump is release work, done separately
> **Earlier fix notes:** `fix_notes/0001-c85-install-acl.md`; `fix_notes/0002-c71-window-after-reload.md`

---

## 1. The defect

Installing a build from the current `main` on a PC that has v0.1.0 does not replace v0.1.0. Windows Installer does not see v0.1.0 as an older version of the same product.

Evidence, from the MSI tables:
- Commit `989a276` changed `Package/@Language` from 2052 to 1028. Nothing else about upgrade detection changed. `MajorUpgrade` is the same as in v0.1.0 (`Schedule="afterInstallInitialize"`, no `IgnoreLanguage`).
- The released v0.1.0 MSI (read with `msiinfo` by the orchestrator): `ProductLanguage` = 2052. Its Upgrade table has two rows: {UpgradeCode `88C338F3-…`, VersionMax 0.1.0, Language 2052, Attributes 1, `WIX_UPGRADE_DETECTED`} and {VersionMin 0.1.0, Language 2052, Attributes 2, `WIX_DOWNGRADE_DETECTED`}.
- WiX writes the package language into the Language column of both rows. So a new MSI has Language 1028 in both rows, and FindRelatedProducts skips the installed product, whose language is 2052.
- **Version.** The workspace version (`Cargo.toml`, read by `installer/build-msi.ps1`) is still 0.1.0. The upgrade row's maximum is exclusive (Attributes 1 has no VersionMaxInclusive bit), so a 0.1.0 package would not find an installed 0.1.0 even if languages matched. The bump to 0.1.1 is release work and is not part of this fix, but the upgrade needs it.

**Not reproduced.** This is worked out from the tables only. It has not been run on a machine, and the new CI MSI could not be downloaded here. The likely result today is a second "RustPinyin" entry in Settings → Apps, installed next to v0.1.0, with shared component GUIDs and file paths.

### How to reproduce (expected)
1. Install the v0.1.0 MSI. 2. Build the MSI from `main` with the version set to 0.1.1, and install it. 3. Settings → Apps lists two RustPinyin entries; `HKLM\…\Uninstall` has two product codes with the same UpgradeCode.

## 2. Clauses the defect violates

| ID | Requirement | Violation |
|---|---|---|
| **C-87** Upgrade | "A major upgrade installs into a new `bin\<version>\` … The old broker is sent `Shutdown`" | No major upgrade happens: the old product is not removed and its broker is not stopped |
| **R-11** | Install, uninstall, registration (traced to C-84–C-88) | Two products share one install folder; uninstalling one leaves the other in a broken half state |
| **C-86** (consequence) | Uninstall removes the Run value and the install folder | With two products sharing components, that holds only after both are uninstalled |

## 3. Intended correction (WHAT)

1. A package built from this repository finds an installed RustPinyin with the same UpgradeCode **whatever its language** (2052, 1028 or any other), in both the upgrade row and the downgrade row. Any lower version is removed as a major upgrade; a higher version is refused with the existing `DowngradeErrorMessage`.
2. The package language stays **1028** (the user's choice in `989a276`). It is not reverted.
3. Everything else in the upgrade is unchanged: `Schedule`, version ranges, `MigrateFeatures`, the custom actions and their conditions.

**Proposed form:** `IgnoreLanguage="yes"` on `MajorUpgrade`. The Coder may author it some other way if the outcome in item 1 holds.
- **Verified:** in the MSI Upgrade table, "If Language is null or an empty string (""), FindRelatedProducts … detects all languages" (Microsoft Learn, *Upgrade table*).
- **Verified in the WiX v7.0.1 source** (`src/wix/WixToolset.Core/Compiler.cs`, tag `v7.0.1`): `IgnoreLanguage="yes"` sets the language to null for the rows `MajorUpgrade` writes; without it they get `Package/@Language`. CI test 2 (§6) checks the built MSI.

## 4. Second-order issue: the v0.1.0 broker during the upgrade

Analysis:
- With `afterInstallInitialize`, RemoveExistingProducts removes v0.1.0 completely before the new product's own actions run. v0.1.0's `rpy-ctl` has no `shutdown` command, so v0.1.0's uninstall cannot stop its broker.
- The new product's `ShutdownBroker` runs `[INSTALLFOLDER]rpy-ctl.exe shutdown` before RemoveFiles, which comes **before** InstallFiles. On an upgrade, `rpy-ctl.exe` has already been removed with the old product, and the new one is not in place yet. The action fails, and `Return="ignore"` hides the failure. This is true for any old version. For upgrades from 0.1.1 onward, the old package's own `ShutdownBroker` runs inside its removal while its `rpy-ctl` is still present, so C-87 holds there. This is reasoned from the sequence and not tested.
- So, upgrading from v0.1.0: the v0.1.0 broker keeps running. Windows Installer may report its exe as in use (a files-in-use prompt, or a restart flag, 3010). The new `StartBroker` finds the pipe already served (E-21) and exits 0 (C-51). The old broker serves until sign-out. At the next logon the Run key starts the new broker. The IPC `PROTOCOL_VERSION` is 1 in both v0.1.0 and `main` (checked with git), so the versions can talk to each other. New TIP instances also check the broker's image path (SEC-02); if Windows Installer moved the running exe aside, they may refuse the old broker until sign-out, and learning is then unavailable until then (not tested).

**Decision (recommended): a documented limitation, not in scope.** Reasons:
- v0.1.0 is already released and cannot be changed. Stopping its broker from the new package would need new install machinery: `rpy-ctl` carried in the Binary table and run before RemoveExistingProducts, or a different `Schedule`. Both change install sequencing, which this fix should not touch.
- The effect is limited (typing still works; learning may pause) and ends at sign-out, and signing out and in is already a documented install step (README, walkthrough step 4).
- v0.1.0 is a pre-release with very few installs.

The v0.1.1 release notes say: "Upgrading from v0.1.0: sign out and in after installing. Windows may ask to close RustPinyin or to restart." **If you want this in scope instead**, say so, and I will add the Binary-table option to this note.

The ineffective new-product `ShutdownBroker` on upgrades is recorded for the next `design.md` revision. It is not fixed here.

## 5. Blast radius

- **Code the fix may touch:** `installer/RustPinyin.wxs` (`MajorUpgrade` only). Test wiring only: one step in the `installer` job of `.github/workflows/sdlc-ci.yml` (§6). This follows the precedent of fix 0001.
- **Callers / consumers:** Windows Installer FindRelatedProducts and RemoveExistingProducts; the conditions that read `WIX_UPGRADE_DETECTED` (`ShutdownBroker`) and `UPGRADINGPRODUCTCODE` (`UnregisterTip`, in the old package); `build-msi.ps1` (passes `Version`); the CI `installer` job; the release pipeline; the locked smoke test `c87_major_upgrade` (`smoke.rs`).
- **Behaviour change:** the new package also finds RustPinyin products of other languages. Only one UpgradeCode exists, so there is nothing else for it to find.
- **Not fixable from this side:** the v0.1.0 MSI cannot see a 1028 product. Running the v0.1.0 MSI after the upgrade installs it next to the new version and is not refused. Release-notes item.
- **Not touched:** all crates, the IPC protocol, data formats, `design.md`, the package language, the version number.

## 6. Reproducing tests (Reviewer, step 2)

1. **Portable, default suite: `c87_major_upgrade_ignores_language`** (new file, for example `tests/acceptance/tests/major_upgrade.rs`, written like `install_acl.rs`). It reads `installer/RustPinyin.wxs`. There is exactly one `MajorUpgrade`; it has `IgnoreLanguage="yes"`, or the form the Reviewer pins from §3; it has no `AllowDowngrades`. `Package/@Language` is still 1028, so the fix cannot revert the LCID. Fails today.
2. **Windows, CI only, `#[ignore]`: `c87_built_msi_upgrade_rows_detect_any_language`.** It reads the MSI named by `RPY_SMOKE_MSI` with `rpy_acceptance::win::msi_query`:
   - `SELECT UpgradeCode, VersionMin, VersionMax, Language, Attributes, ActionProperty FROM Upgrade`.
   - There is a `WIX_UPGRADE_DETECTED` row: UpgradeCode `{88C338F3-1FAF-4733-BD88-34636F91EAF2}`, Language null or empty, no OnlyDetect (2) and no LanguagesExclusive (1024) bits, VersionMin null, VersionMax = `ProductVersion` from the Property table.
   - There is a `WIX_DOWNGRADE_DETECTED` row: Language null or empty, OnlyDetect set.
   - Together these mean that every lower version, in any language, is upgraded. A null-versus-empty check must accept both; the Reviewer should confirm what `msi_query` returns for a null cell. Fails today (Language 1028).
   - **CI wiring:** in the `installer` job, after "Build the MSI", next to the C-85 step: set `RPY_SMOKE_MSI` the same way and run `cargo test -p rpy-acceptance --locked --test major_upgrade -- --ignored`, throwing on a non-zero exit. The Reviewer may instead widen the existing C-85 step.
3. **Manual, on the user's PC (after the version bump to 0.1.1):** with v0.1.0 installed, install the new MSI. Then check:
   - Settings → Apps lists **one** RustPinyin, version 0.1.1;
   - `InprocServer32` points at `bin\0.1.1\rpy_tip.dll`;
   - `bin\0.1.0\` is gone, or goes at the next restart;
   - sign out and in: one `rpy-broker.exe` is running, and typing `shi` in Notepad shows the list;
   - running the 0.1.1 MSI again offers Repair/Remove, not a second install.

   Known and accepted under §4: before sign-out the old broker may still be running.
- The locked smoke test `c87_major_upgrade` (staging) is unchanged. Its "old broker is shut down" assertion is expected to fail with v0.1.0 as the base (§4). It applies to two builds of the fixed code (0.1.1 → a later build).

## 7. Why this qualifies for the Fix path

| Rule | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | Yes | C-87 already requires a major upgrade, and it does not depend on the package language |
| Section A does not change | Yes | No clause, error or invariant changes. §4 is a limitation for one source version, recorded in the release notes, not a contract change |
| No schema or data migration | Yes | The MSI Upgrade table is installer metadata; no user data changes |
| No new dependency | Yes | WiX 7.0.1 is already pinned |
| No trust-boundary change | Yes | TB-6 is unchanged: the same writes and the same custom actions |

**Conclusion:** it qualifies, if you accept §4 as a documented limitation. If you want C-87's "old broker is sent `Shutdown`" enforced for v0.1.0 too, this becomes a larger installer change, and I recommend the full workflow for it.

**For your decision:** (1) approve §4 as a documented limitation, or bring it into scope; (2) confirm the 0.1.1 version bump is done at release time and not in this fix.
