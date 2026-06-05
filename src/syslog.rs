// syslog.rs — send log events to the system logger via FFI

use std::ffi::CString;

unsafe extern "C" {
    fn openlog(ident: *const i8, option: i32, facility: i32);
    fn syslog(priority: i32, fmt: *const i8, msg: *const i8);
    fn closelog();
}

const LOG_PID: i32 = 0x01;

const LOG_DAEMON: i32 = 3 << 3;
const LOG_ERR:     i32 = 3;
const LOG_WARNING: i32 = 4;
const LOG_INFO:    i32 = 6;

pub fn init() {
    let ident = c"taskmaster";
    unsafe { openlog(ident.as_ptr(), LOG_PID, LOG_DAEMON); }
}

pub fn log(level: &str, msg: &str) {
    let priority = match level {
        "ERROR" => LOG_ERR,
        "WARN " => LOG_WARNING,
        _       => LOG_INFO,
    };
    let fmt     = c"%s";
    let Ok(c_msg) = CString::new(msg) else { return; };
    unsafe { syslog(priority, fmt.as_ptr(), c_msg.as_ptr()); }
}

pub fn close() {
    unsafe { closelog(); }
}