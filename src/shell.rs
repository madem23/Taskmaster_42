// shell.rs — Interactive control shell
//
// Responsibilities:
//   - Read user commands (with history and line editing via rustyline)
//   - Parse and send commands to the Supervisor
//   - Display results and error messages
//
// Minimum required commands (per subject):
//   status              → show status of all programs
//   start <name>        → start a program
//   stop <name>         → stop a program
//   restart <name>      → restart a program
//   reload              → reload config file (equivalent to SIGHUP)
//   quit/exit/shutdown  → stop taskmaster cleanly


use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::supervisor::{Supervisor, Program};
use crate::process::ProcessStates;
use crate::utils::format_timestamp;
use rustyline::error::ReadlineError;
use rustyline::DefaultEditor;

#[derive(Debug, PartialEq)]
pub enum ShellCommand {
    Empty,
    Status(Vec<String>),
    Start(Vec<String>),
    Stop(Vec<String>),
    Restart(Vec<String>),
    Update(Vec<String>),
    Reread,
    Shutdown,
    Exit,
    Unknown(String),
    Signal(Vec<String>),
}

pub struct Shell {
    supervisor: Arc<Mutex<Supervisor>>,
}

// Main methods for running the shell and executing commands
impl Shell {
    pub fn new(supervisor: Arc<Mutex<Supervisor>>) -> Self {
        Self {
            supervisor
        }
    }

    pub fn run(&self) -> rustyline::Result<()>{
        let mut rl = DefaultEditor::new()?;
        loop {
            let readline = rl.readline("taskmaster> ");
            match readline {
                Ok(line) => {
                    rl.add_history_entry(line.as_str())?;
                    let command = self.parse_command(&line);
                    match command {
                        Ok(cmd) => {
                            self.execute_command(&cmd);
                            if cmd == ShellCommand::Exit || cmd == ShellCommand::Shutdown {
                                break;
                            }
                        },
                        Err(e) => println!("Error: {e}"),
                    }
                },
                Err(ReadlineError::Interrupted) => {
                    println!("CTRL-C");
                    break;
                },
                Err(ReadlineError::Eof) => {
                    println!("CTRL-D");
                    break;
                },
                Err(err) => {
                    println!("Error: {err}");
                    break;
                }
            }
        }
        Ok(())
    }

    fn execute_command(&self, command: &ShellCommand) {
        match command {
            ShellCommand::Empty => {},
            ShellCommand::Unknown(cmd) => println!("*** Unknown syntax: {cmd}"),
            ShellCommand::Start(args) => self.start(args),
            ShellCommand::Stop(args) => self.stop(args),
            ShellCommand::Restart(args) => self.restart(args),
            ShellCommand::Status(args) => self.status(args),
            ShellCommand::Update(args) => self.update(args),
            ShellCommand::Exit => self.exit_shell(),
            ShellCommand::Reread => self.reread(),
            ShellCommand::Shutdown => self.shutdown(),
            ShellCommand::Signal(args) => self.signal(args),
        }
    }
}

// Individual command implementations
impl Shell {
    fn start(&self, args: &[String]) {
        let mut supervisor = self.supervisor.lock().unwrap();
        let target_names = {
            let programs = supervisor.get_programs();
            Self::resolve_target_names(programs, args) 
        };
        for name in target_names {
            let process_exists = supervisor.get_programs().values().flat_map(|p| &p.processes).any(|p| p.get_name() == name);
            if process_exists {
                match supervisor.start(&name) {
                    Ok(_) => println!("{}: started", name),
                    Err(e) => println!("{}: ERROR ({e})", name),
                }
            }
        }
    }

    fn restart(&self, args: &[String]) {
        let mut supervisor = self.supervisor.lock().unwrap();
        let target_names = {
            let programs = supervisor.get_programs();
            Self::resolve_target_names(programs, args) 
        };
        for name in target_names {
            let process_exists = supervisor.get_programs().values().flat_map(|p| &p.processes).any(|p| p.get_name() == name);
            if process_exists {
                match supervisor.restart(&name) {
                    Ok(_) => println!("{}: restarted", name),
                    Err(e) => println!("{}: ERROR ({e})", name),
                }
            }
        }
    }

    fn stop(&self, args: &[String]) {
        let mut supervisor = self.supervisor.lock().unwrap();
        let target_names = {
            let programs = supervisor.get_programs();
            Self::resolve_target_names(programs, args) 
        };
        for name in target_names {
            let process_exists = supervisor.get_programs().values().flat_map(|p| &p.processes).any(|p| p.get_name() == name);
            if process_exists {
                match supervisor.stop(&name) {
                    Ok(_) => println!("{}: stopped", name),
                    Err(e) => println!("{}: ERROR ({e})", name),
                }
            }
        }
    }

    fn status(&self, args: &[String]) {
        let supervisor = self.supervisor.lock().unwrap();
        let programs = supervisor.get_programs();
        let max_key_len = programs.keys().map(|k| k.len()).max().unwrap_or(0);
        let column_width = max_key_len.max(33);
        let target_names = Self::resolve_target_names(programs, args);
        for name in target_names {
            if let Some(proc) = programs.values().flat_map(|p| &p.processes).find(|p| p.get_name() == name) {
                match proc.get_state() {
                    ProcessStates::Running => {
                        let uptime_str = proc.get_spawning_time()
                            .map(|t| t.elapsed().as_secs())
                            .filter(|&elapsed| elapsed > 0)
                            .map(|elapsed| {
                                let hours = elapsed / 3600;
                                let minutes = (elapsed / 60) % 60;
                                let seconds = elapsed % 60;
                                format!("uptime {hours}:{minutes:02}:{seconds:02}")
                            })
                            .unwrap_or_default();
                        println!("{:<width$} {:<10} {:<11} {}",
                            proc.get_name(),
                            proc.get_state().to_string(),
                            proc.get_pid().map_or("Not started".to_string(), |pid| format!("pid {pid},")),
                            uptime_str,
                            width = column_width
                        );
                    },
                    ProcessStates::Stopped => { 
                        println!("{:<width$} {:<10} Not started",
                            proc.get_name(),
                            proc.get_state().to_string(),
                            width=column_width
                        );
                    },
                    ProcessStates::Starting | ProcessStates::Stopping => {
                        println!("{:<width$} {}",
                            proc.get_name(),
                            proc.get_state().to_string(),
                            width=column_width
                        );
                    },
                    ProcessStates::Fatal | ProcessStates::Backoff => {
                        println!("{:<width$} {:<10} Exited too quickly (process log may have details)",
                            proc.get_name(),
                            proc.get_state().to_string(),
                            width=column_width
                        );
                    },
                    ProcessStates::Exited(_,_) => {
                        let stop_time = proc.get_exit_time()
                            .and_then(|t| {
                                let now_sys = std::time::SystemTime::now();
                                let now_inst = Instant::now();
                                let sys_time = now_sys - now_inst.duration_since(t);
                                sys_time.duration_since(std::time::UNIX_EPOCH).ok()
                            })
                            .map(|t| t.as_secs())
                            .unwrap_or_default();
                        let stop_timestamp = format_timestamp(stop_time);
                        println!("{:<width$} {:<10} {stop_timestamp}",
                            proc.get_name(),
                            proc.get_state().to_string(),
                            width=column_width
                        );
                    }
                }
            }
        }
    }

    fn reread(&self) {
        let msg = self.supervisor.lock().unwrap().reread().unwrap_or_else(|e| e);
        println!("{msg}");
    }

    fn update(&self, args: &[String]) {
        let mut supervisor = self.supervisor.lock().unwrap();
        if args.is_empty() || args.iter().any(|s| s == "all") {
            let msg = supervisor.update(None).unwrap_or_else(|e| e);
            println!("{msg}");
            return;
        }
        for group in args {
            let group_exists = supervisor.get_programs().contains_key(group);
            if !group_exists {
                println!("ERROR: no such group: {group}");
                continue;
            }
            let msg = supervisor.update(Some(group)).unwrap_or_else(|e| e);
            println!("{msg}");
        }
    }
    // args[0] = signal name/number, args[1..] = process names
    fn signal(&self, args: &[String]) {
        if args.len() < 2 {
            println!("ERROR: signal requires a signal name and a process name");
            return;
        }
        let signum = match Self::parse_signal(&args[0]) {
            Some(n) => n,
            None => {
                println!("ERROR: unknown signal '{}'", args[0]);
                return;
            }
        };
        let mut supervisor = self.supervisor.lock().unwrap();
        let target_names = {
            let programs = supervisor.get_programs();
            Self::resolve_target_names(programs, &args[1..])
        };
        for name in target_names {
            match supervisor.signal(&name, signum) {
                Ok(_) => println!("{}: signal sent", name),
                Err(e) => println!("{e}"),
            }
        }
    }

    fn exit_shell(&self) {
        println!("Exiting shell...");
    }

    fn shutdown(&self) {
        self.supervisor.lock().unwrap().shutdown();
        println!("Shutting down...");
    }


}

// Helper methods for parsing commands and resolving target process names
impl Shell {
    fn check_command_args(&self, command: &str, args: &Vec<String>) -> Result<(), String> {
        match command {
            "status" | "update" | "exit" | "quit" => Ok(()),
            "start" | "stop" | "restart" | "signal" => {
                if !args.is_empty() {
                    Ok(())
                } else {
                    Err(format!("{} requires a process name", command))
                }
            },
            "reread" | "shutdown" => {
                if args.is_empty() {
                    Ok(())
                } else {
                    Err(format!("{} accepts no arguments", command))
                }
            },
            _ => Ok(())
        }
    }

    fn parse_command(&self, input: &str) -> Result<ShellCommand, String> {
        let parts: Vec<&str> = input.trim().split_whitespace().collect();
        if parts.is_empty() {
            return Ok(ShellCommand::Empty);
        }
        let command = parts[0];
        let args: Vec<String> = parts[1..].iter().map(|s| s.to_string()).collect();
        self.check_command_args(command, &args)?;
        match parts[0].to_lowercase().as_str() {
            "status" => Ok(ShellCommand::Status(args)),
            "start" => Ok(ShellCommand::Start(args)),
            "stop" => Ok(ShellCommand::Stop(args)),
            "restart" => Ok(ShellCommand::Restart(args)),
            "reread" => Ok(ShellCommand::Reread),
            "update" => Ok(ShellCommand::Update(args)),
            "shutdown" => Ok(ShellCommand::Shutdown),
            "quit" | "exit" => Ok(ShellCommand::Exit),
            "signal" => Ok(ShellCommand::Signal(args)),
            _ => Ok(ShellCommand::Unknown(input.to_string())),
        }
    }

    fn parse_group(s: &str) -> Option<&str> {
        match s.split_once(':') {
            Some((group_name, "*")) => Some(group_name),
            _ => None,
        }
    }

    fn resolve_target_names(programs: &std::collections::HashMap<String, Program>, args: &[String]) -> Vec<String> {
        let mut target_names = Vec::new();
        if args.is_empty() || args.iter().any(|s| s == "all") {
            for program in programs.values() {
                for proc in &program.processes {
                    target_names.push(proc.get_name().to_string());
                }
            }
            return target_names;
        }
        for arg in args {
            let mut all_processes_iter = programs.values().flat_map(|p| &p.processes);
            if let Some(proc) = all_processes_iter.find(|p| p.get_name() == arg) {
                target_names.push(proc.get_name().to_string());
            } 
            else if let Some(group_name) = Self::parse_group(arg) {
                if let Some(program) = programs.get(group_name) {
                    for proc in &program.processes {
                        target_names.push(proc.get_name().to_string());
                    }
                } else {
                    println!("{group_name}: ERROR (no such group)");
                }
            } 
            else {
                println!("{arg}: ERROR (no such process)");
            }
        }
        target_names
    }

    fn parse_signal(sig: &str) -> Option<i32> {
        match sig {
            s if s.starts_with("SIG") => Self::parse_signal(s.strip_prefix("SIG").unwrap()),
            "HUP"  => Some(1),
            "INT"  => Some(2),
            "QUIT" => Some(3),
            "KILL" => Some(9),
            "USR1" => Some(10),
            "USR2" => Some(12),
            "TERM" => Some(15),
            s => match s.parse::<i32>().ok() {
                Some(n) if matches!(n, 1|2|3|9|10|12|15) => Some(n),
                _ => None,
            }
        }
    }
}