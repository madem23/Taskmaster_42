// main.rs

mod config;
mod process;
mod supervisor;
mod shell;
mod logger;
mod signals;
mod syslog;
mod webhook;
mod utils;

use std::process::exit;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, thread};
use std::sync::atomic::Ordering::SeqCst;

use crate::shell::Shell;
use crate::signals::SHUTDOWN_REQUESTED;
use crate::supervisor::Supervisor;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: {} <config.yaml>", args[0]);
        exit(1);
    }

    let config = config::load(&args[1]).unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });

    // Install SIGHUP handler — must be done before spawning threads
    signals::setup_signals();
    syslog::init();
    logger::log(logger::INFO, "Taskmaster started".to_string());

    // CREATION OF SUPERVISOR:
    // Created and protected inside a Mutex (on the heap), 
    // wrapped inside Arc which is a shareable pointer on the stack :
    let supervisor = Arc::new(Mutex::new(Supervisor::new(args[1].clone(), config)));

    // CLONING ARC POINTER:
    // Creating a 2nd stack ptr on the same supervisor object in the stack :
    let supervisor_for_shell = Arc::clone(&supervisor);

    // THREAD CREATION:
    // - supervisor_for_shell's ownership moved inside the thread
    let _shell_thread_handle = thread::spawn(move || {
        let _ = Shell::new(supervisor_for_shell).run();
    });

    loop {
        supervisor.lock().unwrap().tick();
        if SHUTDOWN_REQUESTED.load(SeqCst) { break; }
        thread::sleep(Duration::from_millis(200));
    }
    supervisor.lock().unwrap().shutdown();
    syslog::close();
}
