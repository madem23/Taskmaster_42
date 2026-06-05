// signals.rs — Unix signal handling via FFI


use std::sync::atomic::{AtomicBool, Ordering};

// ── STATIC ────────────────────────────────────────────────────────────────────
// `static` = lives for the entire duration of the program (not dropped).
// Required here because:
//   - signal handlers run outside of any normal call stack
//   - they need access to shared state without any context/pointer
//   - a `let` variable in main() could be dropped before the handler runs
//
// `AtomicBool` instead of `bool` because thread and async-signal-safe (Mutex is NOT)
pub static RELOAD_REQUESTED: AtomicBool = AtomicBool::new(false);

pub static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

// ── FFI DECLARATION ───────────────────────────────────────────────────────────
// Tells the Rust compiler to link against them using the C ABI (calling convention).
// We declare `signal()` and `kill()` from the C standard library (libc).
unsafe extern "C" {
    unsafe fn signal(signum: i32, handler: usize) -> usize;
    // kill(pid, sig) sends signal `sig` to process `pid`
    // returns 0 on success, -1 on error
    pub unsafe fn kill(pid: i32, sig: i32) -> i32;
}

// ── SIGNAL HANDLER ────────────────────────────────────────────────────────────
// `extern "C" fn` = function with C calling convention.
// Required because the C `signal()` function expects a C function pointer.
// A regular Rust fn has a different ABI and cannot be passed directly.
//
// Rules inside a signal handler (async-signal-safety):
//   ✅ AtomicBool::store()  — safe
//   ❌ println!()           — uses malloc internally → forbidden
//   ❌ Mutex::lock()        — could deadlock if signal interrupted a lock
//   ❌ Vec::push()          — heap allocation → forbidden
// Ordering::SeqCst = "Sequential Consistency" -> store is visible to ALL threads immediately
extern "C" fn handle_sighup(_signum: i32) {
    RELOAD_REQUESTED.store(true, Ordering::SeqCst);
}

extern "C" fn handle_sigint(_signum: i32) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

//1 =  SIGHUP, 2 = SIGINT
pub fn setup_signals() {
    unsafe {
        signal(1, handle_sighup as *const () as usize);
        signal(2, handle_sigint as *const () as usize);
    }
}
