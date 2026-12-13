//! A small SDDL DACL reader for the C-85 / C-84 install-folder ACL checks (fix_note.md, 2026-12-08).
//! Portable: it only parses strings. Shared by the acceptance tests and, through `#[path]`, by the
//! smoke suite, so both apply exactly the same rule.
//!
//! Rights are reduced to a file access mask, so `GRGX`, `FA`, `FRFX`, `GA` and hex masks such as
//! `0x1200a9` are all judged the same way.

/// One ACE of a DACL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ace {
    /// `A` (allow), `D` (deny), `OA`, `OD`, ...
    pub ace_type: String,
    /// Two-letter flags, for example `["OI", "CI"]`.
    pub flags: Vec<String>,
    /// The rights reduced to an access mask (generic bits kept as generic bits).
    pub mask: u32,
    /// The trustee, normalised to a SID string (`BU` becomes `S-1-5-32-545`).
    pub sid: String,
    /// The ACE as written.
    pub text: String,
}

impl Ace {
    pub fn is_allow(&self) -> bool {
        self.ace_type == "A" || self.ace_type == "OA"
    }
    pub fn has_flag(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }
    /// Inherited by subfolders and files (`OI` and `CI`) and applies to the folder itself (no `IO`).
    pub fn inherited_by_everything(&self) -> bool {
        self.has_flag("OI") && self.has_flag("CI") && !self.has_flag("IO")
    }
    pub fn grants_read_execute(&self) -> bool {
        self.is_allow() && grants_read_execute(self.mask)
    }
    pub fn grants_write(&self) -> bool {
        self.is_allow() && grants_write(self.mask)
    }
}

pub const SID_USERS: &str = "S-1-5-32-545";
pub const SID_SYSTEM: &str = "S-1-5-18";
pub const SID_ADMINISTRATORS: &str = "S-1-5-32-544";
pub const SID_ALL_APP_PACKAGES: &str = "S-1-15-2-1";
pub const SID_ALL_RESTRICTED_APP_PACKAGES: &str = "S-1-15-2-2";
pub const SID_TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

const GENERIC_ALL: u32 = 0x1000_0000;
const GENERIC_EXECUTE: u32 = 0x2000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const GENERIC_READ: u32 = 0x8000_0000;
/// FILE_GENERIC_READ | FILE_GENERIC_EXECUTE.
const READ_EXECUTE: u32 = 0x0012_00A9;
/// FILE_WRITE_DATA, FILE_APPEND_DATA, FILE_WRITE_EA, FILE_DELETE_CHILD, FILE_WRITE_ATTRIBUTES,
/// DELETE, WRITE_DAC, WRITE_OWNER, GENERIC_WRITE, GENERIC_ALL.
const WRITE_BITS: u32 = 0x0000_0002
    | 0x0000_0004
    | 0x0000_0010
    | 0x0000_0040
    | 0x0000_0100
    | 0x0001_0000
    | 0x0004_0000
    | 0x0008_0000
    | GENERIC_WRITE
    | GENERIC_ALL;

pub fn grants_read_execute(mask: u32) -> bool {
    mask & GENERIC_ALL != 0
        || (mask & GENERIC_READ != 0 && mask & GENERIC_EXECUTE != 0)
        || mask & READ_EXECUTE == READ_EXECUTE
}

pub fn grants_write(mask: u32) -> bool {
    mask & WRITE_BITS != 0
}

fn right_bits(code: &str) -> Option<u32> {
    Some(match code {
        "GA" => GENERIC_ALL,
        "GR" => GENERIC_READ,
        "GW" => GENERIC_WRITE,
        "GX" => GENERIC_EXECUTE,
        "FA" => 0x001F_01FF,
        "FR" => 0x0012_0089,
        "FW" => 0x0012_0116,
        "FX" => 0x0012_00A0,
        "KA" => 0x000F_003F,
        "KR" | "KX" => 0x0002_0019,
        "KW" => 0x0002_0006,
        "CC" => 0x1,
        "DC" => 0x2,
        "LC" => 0x4,
        "SW" => 0x8,
        "RP" => 0x10,
        "WP" => 0x20,
        "DT" => 0x40,
        "LO" => 0x80,
        "CR" => 0x100,
        "SD" => 0x0001_0000,
        "RC" => 0x0002_0000,
        "WD" => 0x0004_0000,
        "WO" => 0x0008_0000,
        _ => return None,
    })
}

/// Reduces an SDDL rights field (`GRGX`, `FA`, `0x1200a9`) to an access mask.
pub fn parse_rights(rights: &str) -> Result<u32, String> {
    let r = rights.trim();
    if let Some(hex) = r.strip_prefix("0x").or_else(|| r.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).map_err(|e| format!("bad hex rights {r:?}: {e}"));
    }
    if !r.len().is_multiple_of(2) {
        return Err(format!("bad rights {r:?}"));
    }
    let mut mask = 0;
    for i in (0..r.len()).step_by(2) {
        let code = &r[i..i + 2];
        mask |= right_bits(code).ok_or_else(|| format!("unknown right {code:?} in {r:?}"))?;
    }
    Ok(mask)
}

/// Normalises an SDDL trustee (alias or SID string) to a SID string.
pub fn normalise_sid(s: &str) -> String {
    let t = s.trim();
    let sid = match t {
        "BU" => SID_USERS,
        "BA" => SID_ADMINISTRATORS,
        "SY" => SID_SYSTEM,
        "AC" => SID_ALL_APP_PACKAGES,
        "AU" => "S-1-5-11",
        "WD" => "S-1-1-0",
        "IU" => "S-1-5-4",
        "CO" => "S-1-3-0",
        "OW" => "S-1-3-4",
        "PU" => "S-1-5-32-547",
        "BG" => "S-1-5-32-546",
        "LS" => "S-1-5-19",
        "NS" => "S-1-5-20",
        _ => return t.to_ascii_uppercase(),
    };
    sid.to_string()
}

/// Parses the DACL (`D:` part) of an SDDL string into its ACEs.
pub fn parse_dacl(sddl: &str) -> Result<Vec<Ace>, String> {
    let start = sddl.find("D:").ok_or_else(|| format!("no DACL (D:) in {sddl:?}"))?;
    let mut rest = &sddl[start + 2..];
    // DACL flags (P, AI, AR, NO_ACCESS_CONTROL) come before the first ACE.
    if let Some(p) = rest.find('(') {
        rest = &rest[p..];
    } else {
        return Ok(vec![]);
    }
    let mut aces = Vec::new();
    while let Some(body) = rest.strip_prefix('(') {
        let end = body.find(')').ok_or_else(|| format!("unterminated ACE in {sddl:?}"))?;
        let ace = &body[..end];
        rest = &body[end + 1..];
        let fields: Vec<&str> = ace.split(';').collect();
        if fields.len() < 6 {
            return Err(format!("ACE {ace:?} has {} fields, expected 6", fields.len()));
        }
        let flags = fields[1];
        if !flags.len().is_multiple_of(2) {
            return Err(format!("bad ACE flags {flags:?}"));
        }
        aces.push(Ace {
            ace_type: fields[0].to_string(),
            flags: (0..flags.len())
                .step_by(2)
                .map(|i| flags[i..i + 2].to_string())
                .collect(),
            mask: parse_rights(fields[2])?,
            sid: normalise_sid(fields[5]),
            text: format!("({ace})"),
        });
    }
    // Anything left must be another SDDL part (S:, O:, G:) or nothing.
    let tail = rest.trim();
    if !(tail.is_empty() || tail.starts_with("S:") || tail.starts_with("O:") || tail.starts_with("G:")) {
        return Err(format!("unexpected text after the DACL: {tail:?}"));
    }
    Ok(aces)
}

/// The fix_note.md §6 rule for the install folder DACL. Returns every violation found, with the
/// clause it breaks, so a test can report them all at once.
///
/// - C-84/C-66/C-65/J-01: an inherited (`OI`+`CI`) Allow Read & Execute ACE for BUILTIN\Users.
/// - C-85: the same for ALL APPLICATION PACKAGES and ALL RESTRICTED APPLICATION PACKAGES.
/// - C-85: no write-capable Allow ACE for any SID other than SYSTEM, Administrators and TrustedInstaller.
pub fn install_folder_violations(aces: &[Ace]) -> Vec<String> {
    let mut v = Vec::new();
    for (sid, name, clause) in [
        (SID_USERS, "BUILTIN\\Users (BU)", "C-84/C-66/C-65/J-01"),
        (SID_ALL_APP_PACKAGES, "ALL APPLICATION PACKAGES (S-1-15-2-1)", "C-85"),
        (
            SID_ALL_RESTRICTED_APP_PACKAGES,
            "ALL RESTRICTED APPLICATION PACKAGES (S-1-15-2-2)",
            "C-85",
        ),
    ] {
        if !aces
            .iter()
            .any(|a| a.sid == sid && a.grants_read_execute() && a.inherited_by_everything())
        {
            v.push(format!(
                "{clause}: no inherited (OI CI) Allow Read & Execute ACE for {name}"
            ));
        }
    }
    let writers = [SID_SYSTEM, SID_ADMINISTRATORS, SID_TRUSTED_INSTALLER];
    for a in aces.iter().filter(|a| a.grants_write()) {
        if !writers.contains(&a.sid.as_str()) {
            v.push(format!(
                "C-85: {} grants write access to {}; only SYSTEM, Administrators and TrustedInstaller may write",
                a.text, a.sid
            ));
        }
    }
    v
}
