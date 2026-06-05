// process.rs — an instance of a process
//
// Responsibilities:
// - Model the state of a running process (PID, state, restart counter, etc.)
// - Implement the state machine for the process lifecycle
// - Provide basic operations: spawn, kill, wait

use std::fs::File;
use std::process::{Command, Stdio};

use crate::config::ProgramConfig;
use crate::logger::{ERROR, INFO, WARN, log};
use crate::signals::kill;

#[derive(PartialEq)]
pub enum ExitReason {
    Normal,
    KilledBySignal,
}

#[derive(PartialEq)]
pub enum ProcessStates {
    Starting,
    Running,
    Backoff, // exited before startsecs, waiting to retry
    Stopping,
    Stopped,
    Exited(i32, ExitReason),
    Fatal, // too many start retries
}

impl std::fmt::Display for ProcessStates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProcessStates::Starting => write!(f, "STARTING"),
            ProcessStates::Running => write!(f, "RUNNING"),
            ProcessStates::Stopping => write!(f, "STOPPING"),
            ProcessStates::Stopped => write!(f, "STOPPED"),
            ProcessStates::Exited(code, reason) => {
                let reason_str = match reason {
                    ExitReason::Normal => "EXITED",
                    ExitReason::KilledBySignal => "KILLED",
                };
                write!(f, "{}({code})", reason_str)
            },
            ProcessStates::Backoff => write!(f, "BACKOFF"),
            ProcessStates::Fatal => write!(f, "FATAL"),
        }
    }
}

pub struct Process {
    name: String,
    child: Option<std::process::Child>,
    state: ProcessStates,
    stop_requested_at: Option<std::time::Instant>,
    spawning_requested_at: Option<std::time::Instant>,
    exited_at: Option<std::time::Instant>,
    restart_count: u16,
    failed_starts: u16,
    wants_restart: bool,
    manually_stopped: bool,
}

impl Process {
    pub fn new(name: String) -> Self {
        Self {
            name,
            child: None,
            state: ProcessStates::Stopped,
            stop_requested_at: None,
            spawning_requested_at: None,
            exited_at: None,
            restart_count: 0,
            failed_starts: 0,
            wants_restart: false,
            manually_stopped: false,
        }
    }


    pub fn tick(&mut self, config: &ProgramConfig) {
        match self.state {
            ProcessStates::Running => {
                self.check_exited();
            },
            ProcessStates::Starting => {
                // check if startsecs elapsed, transition to Running before detecting exit
                if let Some(start_time) = self.spawning_requested_at {
                    if get_elapsed_secs(start_time) >= config.startsecs as u64 {
                        self.failed_starts = 0;
                        self.state = ProcessStates::Running;
                        log(INFO, format!("success: '{}' entered RUNNING state", self.name));
                        return;
                    }
                }
                self.check_exited();
                if let ProcessStates::Exited(_, _) | ProcessStates::Stopped = self.state {
                    self.failed_starts += 1;
                    if self.failed_starts >= config.startretries {
                        self.state = ProcessStates::Fatal;
                        log(ERROR, format!("{}: entered FATAL state", self.name));
                    } else {
                        self.spawning_requested_at = Some(std::time::Instant::now());
                        self.state = ProcessStates::Backoff;
                    }
                }
            },
            ProcessStates::Backoff => {
                if let Some(backoff_start) = self.spawning_requested_at {
                    if get_elapsed_secs(backoff_start) >= self.failed_starts as u64 {
                        let _ = self.spawn(config);
                    }
                }
            },
            ProcessStates::Stopping => {
                self.check_exited();
                if self.state == ProcessStates::Stopping {
                    if let Some(stop_time) = self.stop_requested_at {
                        if get_elapsed_secs(stop_time) >= config.stopwaitsecs as u64 {
                            self.kill();
                        }
                    }
                }
            },
            ProcessStates::Stopped   => {},
            ProcessStates::Exited(_, _) => {
                if self.wants_restart {
                    self.wants_restart = false;
                    let _ = self.spawn(config);
                }
            },
            ProcessStates::Fatal     => {},
        }
    }

    // Non-blocking check: updates state
    fn check_exited(&mut self) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                match status.code() {
                    Some(code) => {
                        if self.manually_stopped {
                            log(INFO, format!("stopped: '{}' (exit status {})", self.name, code));
                            self.state = ProcessStates::Stopped;
                        } else {
                            log(INFO, format!("exited: '{}' (exit status {})", self.name, code));
                            self.state = ProcessStates::Exited(code, ExitReason::Normal);
                            self.exited_at = Some(std::time::Instant::now());
                        }
                    }
                    None => {
                        if self.manually_stopped {
                            log(INFO, format!("stopped: '{}' (killed by signal)", self.name));
                            self.state = ProcessStates::Stopped;
                        } else {
                            log(WARN, format!("exited: '{}' (killed by signal)", self.name));
                            self.state = ProcessStates::Exited(-1, ExitReason::KilledBySignal);
                            self.exited_at = Some(std::time::Instant::now());
                        }
                    }
                }
            }
            Ok(None) => {} // still running
            Err(e) => log(ERROR, format!("try_wait error on '{}': {e}", self.name)),
        }
    }

    pub fn kill(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
        }
        log(WARN, format!("killed: '{}' (SIGKILL, stopwaitsecs exceeded)", self.name));
        self.state = ProcessStates::Exited(-1, ExitReason::KilledBySignal);
        self.exited_at = Some(std::time::Instant::now());
    }

    // Spawn the process. Updates state internally (Starting or Fatal)
    pub fn spawn(&mut self, config: &ProgramConfig) -> Result<(), Box<dyn std::error::Error>> {
        unsafe extern "C" { fn umask(mask: std::ffi::c_uint) -> std::ffi::c_uint; }

        let mut command: Command = match build_command(config, &self.name) {
            Ok(cmd) => cmd,
            Err(e) => {
                log(ERROR, format!("{}: {e}", self.name));
                self.state = ProcessStates::Fatal;
                return Err(e);
            }
        };

        // apply umask for the child process, then restore the parent's mask
        let old_mask = unsafe { umask(config.umask as std::ffi::c_uint) };
        let child = command.spawn();
        unsafe { umask(old_mask); }

        match child {
            Ok(child) => {
                self.child = Some(child);
                self.restart_count += 1;
                self.manually_stopped = false;
                self.state = ProcessStates::Starting;
                self.spawning_requested_at = Some(std::time::Instant::now());
                log(INFO, format!("spawned: '{}' with pid {}",  self.name, self.child.as_ref().unwrap().id()));
                Ok(())
            }
            Err(e) => {
                self.failed_starts += 1;
                log(ERROR, format!("{}: spawn error: {e}", self.name));
                if self.failed_starts >= config.startretries {
                    self.state = ProcessStates::Fatal;
                    log(ERROR, format!("{}: entered FATAL state", self.name));

                } else {
                    self.state = ProcessStates::Exited(-1, ExitReason::Normal);
                    self.wants_restart = true;
                    self.exited_at = Some(std::time::Instant::now());
                }
                Err(e.into())
            }
        }
    }

    // Send stopsignal to the process, transition to Stopping.
    // tick() will SIGKILL it if it doesn't exit within stopwaitsecs.
    pub fn stop(&mut self, config: &ProgramConfig, is_manual: bool) {
        if let Some(child) = &self.child {
            let sig_num = stopsignal_to_int(&config.stopsignal);
            unsafe { kill(child.id() as i32, sig_num); }
        }
        log(INFO, format!("stopped: '{}' (signal sent)", self.name));
        self.state = ProcessStates::Stopping;
        self.stop_requested_at = Some(std::time::Instant::now());
        self.manually_stopped = is_manual;
    }

    pub fn restart(&mut self, config: &ProgramConfig) -> Result<(), String> {
        match self.get_state() {
            ProcessStates::Stopping => Err(format!("{}: ERROR (already stopping)", self.get_name())),
            ProcessStates::Stopped | ProcessStates::Exited(_, _) | ProcessStates::Fatal => {
                self.spawn(config).map_err(|e| e.to_string())
            },
            _ => {
                self.stop(config, false);
                self.wants_restart = true;
                Ok(())
            }
        }
    }

    pub fn get_state(&self) -> &ProcessStates { &self.state }
    pub fn get_name(&self) -> &str { &self.name }
    pub fn get_pid(&self) -> Option<u32> { self.child.as_ref().map(|child| child.id()) }
    pub fn get_spawning_time(&self) -> Option<std::time::Instant> { self.spawning_requested_at }
    pub fn get_exit_time(&self) -> Option<std::time::Instant> { self.exited_at }
    pub fn get_failed_starts(&self) -> u16 { self.failed_starts }
    pub fn is_manually_stopped(&self) -> bool { self.manually_stopped }

    // Cancel a pending backoff retry — used when stop is requested during BACKOFF
    pub fn cancel_backoff(&mut self) {
        self.manually_stopped = true;
        self.state = ProcessStates::Stopped;
    }

    pub fn reset_failed_starts(&mut self) {
        self.failed_starts = 0;
    }

    pub fn send_signal(&self, signum: i32) -> Result<(), String> {
        if let Some(child) = &self.child {
            unsafe { kill(child.id() as i32, signum); }
            log(INFO, format!("signal {} sent to process '{}'", signal_name(signum), self.name));
            Ok(())
        } else {
            Err(format!("{}: ERROR (process not started, signal not sent)", self.name))
        }
    }
}

fn build_command(config: &ProgramConfig, name: &str) -> Result<Command, Box<dyn std::error::Error>> {
          let Some((cmd, args)) = parse_cmd(&config.command) else {
            return Err("empty command".into());
        };

        let stdout_path = open_logfile(&config.stdout_logfile, &name, "stdout")?;
        let stderr_path = open_logfile(&config.stderr_logfile, &name, "stderr")?;

        let mut command = Command::new(cmd);
        command.args(&args);
        command.current_dir(&config.directory);
        command.envs(&config.environment);
        command.stdin(Stdio::null());
        command.stdout(stdout_path);
        command.stderr(stderr_path);
        Ok(command)
}

fn parse_cmd(command: &str) -> Option<(String, Vec<String>)> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for c in command.chars() {
        match (c, in_quotes) {
            ('\'', _)        => in_quotes = !in_quotes,
            (' ', false)     => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            },
            _                => current.push(c),
        }
    }
    if in_quotes { //unclosed quotes
        return None;
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    let mut iter = tokens.into_iter();
    let cmd = iter.next()?;
    let args: Vec<String> = iter.collect();
    Some((cmd, args))
}

fn signal_name(signum: i32) -> String {
    match signum {
         1 => "HUP".to_string(),
         2 => "INT".to_string(),
         3 => "QUIT".to_string(),
         9 => "KILL".to_string(),
        10 => "USR1".to_string(),
        12 => "USR2".to_string(),
        15 => "TERM".to_string(),
        n  => n.to_string(),
    }
}

fn get_elapsed_secs(start: std::time::Instant) -> u64 {
    start.elapsed().as_secs()
}

fn stopsignal_to_int(sig: &crate::config::StopSignal) -> i32 {
    use crate::config::StopSignal::*;
    match sig {
        TERM => 15,
        HUP  =>  1,
        INT  =>  2,
        QUIT =>  3,
        KILL =>  9,
        USR1 => 10,
        USR2 => 12,
    }
}

fn open_logfile(path: &str, process_name: &str, stream: &str) -> Result<Stdio, std::io::Error> {
    match path {
        "NONE" => Ok(Stdio::null()),
        _ => {
            let path = if path == "AUTO" {
                format!("{}-{}.log", process_name, stream)
            } else {
                path.to_string()
            };
            if let Some(parent) = std::path::Path::new(&path).parent() {
                std::fs::create_dir_all(parent)?;
            }
            File::create(&path).map(Stdio::from)
        }
    }
}

