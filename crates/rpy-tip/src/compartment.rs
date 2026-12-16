//! C-64: the two keyboard compartments that carry the IME state the system can change. OPENCLOSE holds whether
//! the IME is on (a closed IME eats no keys). INPUTMODE_CONVERSION holds the conversion mode, whose NATIVE bit
//! means Chinese. The compartments belong to the thread manager's global compartment manager. A new instance
//! starts open and in Chinese mode.

use std::mem::ManuallyDrop;

use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED,
    GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION, GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,
    ITfCompartment, ITfCompartmentEventSink, ITfCompartmentMgr, ITfContext, ITfSource,
    ITfThreadMgr, TF_CONVERSIONMODE_NATIVE,
};
use windows::core::{Interface, Result};

/// The two advised compartments and the cookies that undo the advise.
pub struct Compartments {
    pub open: ITfCompartment,
    pub mode: ITfCompartment,
    cookies: Vec<(ITfSource, u32)>,
}

/// A `VT_I4` variant holding `v`, as compartments store their values.
pub fn variant_i4(v: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: v },
            }),
        },
    }
}

/// The `VT_I4` value of a variant, or None for any other type.
pub fn i4_of(var: &VARIANT) -> Option<i32> {
    // SAFETY: reads the union member selected by the type tag checked first.
    unsafe {
        if var.Anonymous.Anonymous.vt == VT_I4 {
            Some(var.Anonymous.Anonymous.Anonymous.lVal)
        } else {
            None
        }
    }
}

/// Whether an OPENCLOSE value means the IME is open. A missing or non-integer value counts as closed.
pub fn is_open(var: &VARIANT) -> bool {
    i4_of(var).is_some_and(|v| v != 0)
}

/// Whether a conversion-mode value means Chinese (the NATIVE bit is set).
pub fn is_chinese(var: &VARIANT) -> bool {
    i4_of(var).is_some_and(|v| (v as u32) & TF_CONVERSIONMODE_NATIVE != 0)
}

/// The conversion-mode value for Chinese (`native = true`) or English (`native = false`).
pub fn mode_value(native: bool) -> i32 {
    if native {
        TF_CONVERSIONMODE_NATIVE as i32
    } else {
        0
    }
}

/// Gets both compartments from the thread manager, writes the start state (open, Chinese; C-64) and advises the
/// sink on each. On failure nothing stays advised.
pub fn advise(
    ptim: &ITfThreadMgr,
    tid: u32,
    sink: &ITfCompartmentEventSink,
) -> Result<Compartments> {
    // SAFETY: a plain query on the thread manager TSF passed in.
    let mgr = unsafe { ptim.GetGlobalCompartment() }?;
    // SAFETY: the GUIDs are statics; the returned compartments are owned by TSF.
    let open = unsafe { mgr.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) }?;
    // SAFETY: as above.
    let mode = unsafe { mgr.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION) }?;
    let mut out = Compartments {
        open,
        mode,
        cookies: Vec::new(),
    };
    let result = (|| -> Result<()> {
        for comp in [out.open.clone(), out.mode.clone()] {
            let source: ITfSource = comp.cast()?;
            // SAFETY: the interface id and the sink stay valid until UnadviseSink in `unadvise`.
            let cookie = unsafe { source.AdviseSink(&ITfCompartmentEventSink::IID, sink) }?;
            out.cookies.push((source, cookie));
        }
        write_open(&out.open, tid, true)?;
        write_mode(&out.mode, tid, true)?;
        Ok(())
    })();
    match result {
        Ok(()) => Ok(out),
        Err(e) => {
            unadvise(out);
            Err(e)
        }
    }
}

/// Removes the advises made by `advise`. Errors are ignored: the thread manager is going away anyway.
pub fn unadvise(c: Compartments) {
    for (source, cookie) in c.cookies {
        // SAFETY: undoes the advise made in `advise`.
        let _ = unsafe { source.UnadviseSink(cookie) };
    }
}

/// Writes the OPENCLOSE value (1 open, 0 closed).
pub fn write_open(comp: &ITfCompartment, tid: u32, open: bool) -> Result<()> {
    let var = variant_i4(i32::from(open));
    // SAFETY: the variant is valid for the call; TSF copies it.
    unsafe { comp.SetValue(tid, &var) }
}

/// Writes the conversion mode (NATIVE bit set for Chinese).
pub fn write_mode(comp: &ITfCompartment, tid: u32, native: bool) -> Result<()> {
    let var = variant_i4(mode_value(native));
    // SAFETY: the variant is valid for the call; TSF copies it.
    unsafe { comp.SetValue(tid, &var) }
}

/// Reads one compartment value.
pub fn read(comp: &ITfCompartment) -> Option<VARIANT> {
    // SAFETY: a plain query on the compartment.
    unsafe { comp.GetValue() }.ok()
}

/// Returns true when the context (or thread manager) marks keyboard input as disabled or empty
/// (`GUID_COMPARTMENT_KEYBOARD_DISABLED` or `GUID_COMPARTMENT_EMPTYCONTEXT`, SEC-01).
pub fn is_keyboard_disabled_or_empty(ctx: &ITfContext) -> bool {
    let Ok(mgr) = ctx.cast::<ITfCompartmentMgr>() else {
        return false;
    };
    for guid in [
        &GUID_COMPARTMENT_KEYBOARD_DISABLED,
        &GUID_COMPARTMENT_EMPTYCONTEXT,
    ] {
        // SAFETY: static compartment GUID queried on the valid context compartment manager.
        if let Ok(comp) = unsafe { mgr.GetCompartment(guid) }
            && let Some(val) = read(&comp)
            && i4_of(&val).is_some_and(|v| v != 0)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i4_round_trips_through_a_variant() {
        assert_eq!(i4_of(&variant_i4(7)), Some(7));
        assert_eq!(i4_of(&variant_i4(0)), Some(0));
    }

    #[test]
    fn open_means_non_zero() {
        assert!(is_open(&variant_i4(1)));
        assert!(!is_open(&variant_i4(0)));
    }

    #[test]
    fn native_bit_selects_chinese() {
        assert!(is_chinese(&variant_i4(1)));
        assert!(is_chinese(&variant_i4(0b11)));
        assert!(!is_chinese(&variant_i4(0)));
        assert!(!is_chinese(&variant_i4(0b10)));
        assert_eq!(mode_value(true), 1);
        assert_eq!(mode_value(false), 0);
    }
}
