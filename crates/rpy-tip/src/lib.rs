//! `rpy-tip` — the TSF text service DLL (design.md A.6, A.7).
//!
//! STUB written by the Phase 1.5 Reviewer so the locked acceptance suite compiles.
//! The GUID constants are contract values (design.md A.6). `registration_plan` is
//! `todo!()`; the DLL exports (DllGetClassObject, DllCanUnloadNow, DllRegisterServer,
//! DllUnregisterServer) are not stubbed and are the Coder's to add.

use windows_core::GUID;

pub const CLSID_TEXT_SERVICE: GUID = GUID::from_u128(0xB7E3A1C4_5D2F_4E86_9B0A_3C7F1D2E8A65);
pub const GUID_PROFILE: GUID = GUID::from_u128(0xE4C2F9A7_1B3D_4A58_8C6E_0F9D2B7A1C34);
pub const GUID_DISPLAY_ATTRIBUTE_INPUT: GUID =
    GUID::from_u128(0x5A1D7E3C_9F42_4B0E_A6C8_2D4E7F9B1A53);
pub const GUID_PRESERVED_KEY_SCRIPT: GUID = GUID::from_u128(0xC93B5E17_2A6D_4F08_B1E4_7D85A0C3F962);
pub const LANGID_ZH_CN: u16 = 0x0804;

#[derive(Debug, Clone, PartialEq)]
pub struct RegistrationPlan {
    pub clsid: GUID,
    pub profile: GUID,
    pub langid: u16,
    pub description: String,
    pub icon_index: u32,
    pub threading_model: &'static str,
    pub categories: Vec<GUID>,
}

pub fn registration_plan() -> RegistrationPlan {
    todo!()
}
