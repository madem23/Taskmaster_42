// logger.rs — event logger for taskmaster

use std::fs::OpenOptions;
use std::io::Write;
use crate::utils::format_timestamp;
use std::time::{SystemTime, UNIX_EPOCH};

const LOG_FILE: &str = "taskmaster.log";

pub const INFO:  &str = "INFO ";
pub const WARN:  &str = "WARN ";
pub const ERROR: &str = "ERROR";

// Main logging method — writes to file, syslog, and webhook (ERROR/WARN only)
pub fn log(level: &str, msg: String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let timestamp = format_timestamp(secs);
    let line = format!("{} {}  {}\n", timestamp, level, msg);

    let result = OpenOptions::new()
        .create(true)
        .append(true)
        .open(LOG_FILE)
        .and_then(|mut f| f.write_all(line.as_bytes()));

    if let Err(e) = result {
        eprintln!("logger: failed to write to {}: {}", LOG_FILE, e);
    }

    crate::syslog::log(level, &msg);
    if level == ERROR || level == WARN {
        crate::webhook::send(level, &msg);
    }
}
