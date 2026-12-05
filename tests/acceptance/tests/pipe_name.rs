//! Acceptance test: only `rpy-ctl` honours `RPY_PIPE_NAME` (C-80, revision 3).
//! `default_pipe_name()` is what the TIP and the broker use, so it must not change when the
//! variable is set. Kept alone in its own test binary because it changes this process's
//! environment. Windows-only (the broker binary side is in broker.rs `c52_broker_executable`).
#![cfg(windows)]

use rpy_core::ipc::default_pipe_name;

#[test]
fn c80_default_pipe_name_ignores_rpy_pipe_name() {
    // SAFETY: this is the only test in this binary, so no other thread reads the environment.
    unsafe { std::env::remove_var("RPY_PIPE_NAME") };
    let before = default_pipe_name();
    assert!(!before.is_empty(), "C-80: default_pipe_name is not empty");
    unsafe { std::env::set_var("RPY_PIPE_NAME", "rpy-acc-decoy-pipe") };
    let during = default_pipe_name();
    unsafe { std::env::remove_var("RPY_PIPE_NAME") };
    assert_eq!(
        during, before,
        "C-80: only rpy-ctl reads RPY_PIPE_NAME; default_pipe_name (TIP, broker) ignores it"
    );
    assert!(
        !during.contains("decoy"),
        "C-80: the override does not leak into default_pipe_name"
    );
}
