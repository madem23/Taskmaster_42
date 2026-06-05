// supervisor.rs — supervision core
//
// Handles:
// - Maintain a list of all programs and their active processes
// - Start programs marked `autostart: true` on startup, they are started on Add and Reload also
// - Continuously monitor processes (detect failures, restart if necessary)
// - Manage configuration reloading (SIGHUP) without killing unmodified processes

use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;

use crate::config::{self, AutorestartParam, ProgramConfig, TaskmasterConfig};
use crate::logger::{self, log};
use crate::process::{Process, ProcessStates};
use crate::signals::{RELOAD_REQUESTED, SHUTDOWN_REQUESTED};

// ── STRUCTS ───────────────────────────────────────────────────────────────────

pub struct Program {
    pub config: ProgramConfig,
    pub processes: Vec<Process>,
}

pub struct Supervisor {
    config_path: String,
    programs: HashMap<String, Program>, // <program_name, Program>
}

struct ConfigDiff {
    added:   Vec<String>,
    removed: Vec<String>,
    changed: Vec<String>,
}

// ── PUBLIC API (called by shell and main loop) ────────────────────────────────
// IMPORTANT: only non-blocking operations because we are in a mutex

impl Supervisor {
    pub fn new(config_path: String, config: TaskmasterConfig) -> Self {
        let mut programs = HashMap::new();
        for (name, program_config) in config.programs {
            programs.insert(name, Program { config: program_config, processes: Vec::new() });
        }
        Self { config_path, programs }
    }

    pub fn get_programs(&self) -> &HashMap<String, Program> { &self.programs }

    // Called every 200ms by the main loop — advances all state machines
    pub fn tick(&mut self) {
        if RELOAD_REQUESTED.swap(false, SeqCst) {
            let _ = self.update(None);
        }

        // Autostart: create and spawn processes for programs not yet started
        let proc_to_start: Vec<String> = self.programs
            .iter()
            .filter(|(_, program)| program.processes.is_empty())
            .map(|(name, _)| name.clone())
            .collect();
        for name in proc_to_start {
            self.create_and_start_processes(&name);
        }

        // Advance state machines + handle autorestart
        for program in self.programs.values_mut() {
            for process in program.processes.iter_mut() {
                process.tick(&program.config);
                if let ProcessStates::Exited(code, _) = process.get_state() {
                    if process.get_failed_starts() == 0 {
                        let restart_needed = match program.config.autorestart {
                            AutorestartParam::Always     => true,
                            AutorestartParam::Never      => false,
                            AutorestartParam::Unexpected => !program.config.exitcodes.contains(code),
                        };
                        if restart_needed && !process.is_manually_stopped() {
                            let _ = process.spawn(&program.config);
                        }
                    }
                }
            }
        }
    }

    
    // Start one process (foo:foo_01) or all processes of a program (foo)
    pub fn start(&mut self, process_name: &str) -> Result<(), String> {
        let program = self.get_program(process_name)?;
        let mut errors: Vec<String> = Vec::new();

        if process_name.contains(':') {
            if let Some(proc) = program.processes.iter_mut().find(|p| p.get_name() == process_name) {
                if let Err(e) = Self::spawn_one(proc, &program.config) { errors.push(e); }
            } else {
                return Err(format!("{}: ERROR (no such process)", process_name));
            }
        } else {
            for proc in program.processes.iter_mut() {
                if let Err(e) = Self::spawn_one(proc, &program.config) { errors.push(e); }
            }
        }

        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }

    // Stop one process or all processes of a program
    pub fn stop(&mut self, process_name: &str) -> Result<(), String> {
        let program = self.get_program(process_name)?;
        let mut errors: Vec<String> = Vec::new();

        if process_name.contains(':') {
            if let Some(proc) = program.processes.iter_mut().find(|p| p.get_name() == process_name) {
                if let Err(e) = Self::stop_one(proc, &program.config) { errors.push(e); }
            } else {
                return Err(format!("{}: ERROR (no such process)", process_name));
            }
        } else {
            for proc in program.processes.iter_mut() {
                if let Err(e) = Self::stop_one(proc, &program.config) { errors.push(e); }
            }
        }

        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }

    // Restart one process or all processes of a program
    pub fn restart(&mut self, process_name: &str) -> Result<(), String> {
        let program = self.get_program(process_name)?;
        let mut errors: Vec<String> = Vec::new();

        if process_name.contains(':') {
            if let Some(proc) = program.processes.iter_mut().find(|p| p.get_name() == process_name) {
                if let Err(e) = proc.restart(&program.config) { errors.push(e); }
            } else {
                return Err(format!("{}: ERROR (no such process)", process_name));
            }
        } else {
            for proc in program.processes.iter_mut() {
                if let Err(e) = proc.restart(&program.config) { errors.push(e); }
            }
        }

        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }

    // Read config file and report changes without applying them
    pub fn reread(&mut self) -> Result<String, String> {
        let new_config: TaskmasterConfig = match config::load(&self.config_path) {
            Ok(cfg) => {
                log(logger::INFO, "config reloaded".to_string());
                cfg
            },
            Err(e) => {
                log(logger::ERROR, format!("failed to reload config: {e}"));
                return Err(format!("ERROR: failed to reload config: {e}"));
            }
        };
        
        let diff = self.compute_diff(&new_config);

        if diff.added.is_empty() && diff.removed.is_empty() && diff.changed.is_empty() {
            return Ok("No changes detected in config".to_string());
        }

        let mut lines: Vec<String> = Vec::new();
        for name in &diff.added   { lines.push(format!("{}: available", name)); }
        for name in &diff.changed { lines.push(format!("{}: changed", name)); }
        for name in &diff.removed { lines.push(format!("{}: disappeared", name)); }
        Ok(lines.join("\n"))
    }

    // Read config file and apply changes (also triggered by SIGHUP)
    // Accepts None or program (= group) name
    pub fn update(&mut self, input_program_name: Option<&str>) -> Result<String, String> {
        let new_config: TaskmasterConfig = match config::load(&self.config_path) {
            Ok(cfg) => {
                log(logger::INFO, "config reloaded".to_string());
                cfg
            },
            Err(e) => {
                log(logger::ERROR, format!("failed to reload config: {e}"));
                return Err(format!("ERROR: failed to reload config: {e}"));
            }
        };

        let diff = self.compute_diff(&new_config);
        if diff.added.is_empty() && diff.removed.is_empty() && diff.changed.is_empty() {
            return Ok("Nothing to update".to_string());
        }

        // Added: create and start new programs
        for name in &diff.added {
            if input_program_name.map_or(true, |input_name: &str| name == input_name) {
                self.programs.insert(name.clone(), Program {
                    config: new_config.programs[name].clone(),
                    processes: Vec::new(),
                });
                self.create_and_start_processes(name);
            }
        }

        // Removed: stop all processes and remove from map
        for name in &diff.removed {
            if input_program_name.map_or(true, |input_name: &str| name == input_name) {
                if let Some(program) = self.programs.get_mut(name) {
                    for proc in program.processes.iter_mut() { proc.stop(&program.config, false); }
                }
                self.programs.remove(name);
            }
        }

        // Updated: update config and stop running processes.
        // If autostart is false in the new config, keep processes stopped after update.
        for name in &diff.changed {
            if input_program_name.map_or(true, |input_name: &str| name == input_name) {
                if let Some(program) = self.programs.get_mut(name) {
                    program.config = new_config.programs[name].clone();
                    let keep_stopped_after_update = !program.config.autostart;
                    for proc in program.processes.iter_mut() {
                        proc.reset_failed_starts();
                        match proc.get_state() {
                            ProcessStates::Fatal => {
                                if program.config.autostart {
                                    let _ = proc.spawn(&program.config);
                                }
                            },
                            ProcessStates::Stopped | ProcessStates::Exited(_, _) => {},
                            ProcessStates::Backoff => {
                                proc.cancel_backoff();
                                if program.config.autostart {
                                    let _ = proc.spawn(&program.config);
                                }
                            },
                            _ => { proc.stop(&program.config, keep_stopped_after_update); }
                        }
                    }
                }
            }
        }
        let mut lines: Vec<String> = Vec::new();
        for name in &diff.added   { lines.push(format!("{}: added", name)); }
        for name in &diff.changed { lines.push(format!("{}: updated", name)); }
        for name in &diff.removed { lines.push(format!("{}: removed", name)); }
        Ok(lines.join("\n"))
    }

    // Stop all processes and exit
    pub fn shutdown(&mut self) {
        log(logger::INFO, "shutting down".to_string());
        for program in self.programs.values_mut() {
            for proc in program.processes.iter_mut() {
                proc.kill(); //hard kill for quick shutdown
            }
        }
        SHUTDOWN_REQUESTED.store(true, SeqCst);
    }

    // Send a specific signal to a process
    pub fn signal(&mut self, process_name: &str, signum: i32) -> Result<(), String> {
        let program = self.get_program(process_name)?;
        let mut errors: Vec<String> = Vec::new();

        if process_name.contains(':') {
            if let Some(proc) = program.processes.iter_mut().find(|p| p.get_name() == process_name) {
                if let Err(e) = proc.send_signal(signum) { errors.push(e); }
            } else {
                return Err(format!("{}: ERROR (no such process)", process_name));
            }
        } else {
            for proc in program.processes.iter_mut() {
                if let Err(e) = proc.send_signal(signum) { errors.push(e); }
            }
        }

        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }
}

// ── PRIVATE HELPERS ───────────────────────────────────────────────────────────

impl Supervisor {
    // Creates Process instances for a program and spawns them if autostart
    fn create_and_start_processes(&mut self, program_name: &str) {
        let Some(program) = self.programs.get_mut(program_name) else { return; };
        let proc_names = Self::find_name(program_name, &program.config);
        for name in proc_names {
            let mut proc = Process::new(name);
            if program.config.autostart { let _ = proc.spawn(&program.config); }
            program.processes.push(proc);
        }
    }

    // Finds the program owning process_name (handles both "foo" and "foo:foo_01")
    fn get_program(&mut self, process_name: &str) -> Result<&mut Program, String> {
        let program_name = process_name
            .split_once(':')
            .map(|(left, _)| left)
            .unwrap_or(process_name);
        self.programs.get_mut(program_name)
            .ok_or_else(|| format!("{}: ERROR (no such process)", process_name))
    }

    // Spawn a single process if not already running
    fn spawn_one(proc: &mut Process, config: &ProgramConfig) -> Result<(), String> {
        match proc.get_state() {
            ProcessStates::Running | ProcessStates::Starting | ProcessStates::Stopping
                => Err(format!("{}: already started", proc.get_name())),
            _ => {
                proc.reset_failed_starts();
                proc.spawn(config).map_err(|e| e.to_string())
            },
        }
    }

    // Stop a single process if running
    fn stop_one(proc: &mut Process, config: &ProgramConfig) -> Result<(), String> {
        match proc.get_state() {
            ProcessStates::Stopping | ProcessStates::Stopped | ProcessStates::Exited(_, _)
                => Err(format!("{}: already stopped", proc.get_name())),
            ProcessStates::Fatal
                => Err(format!("{}: ERROR (not running)", proc.get_name())),
            ProcessStates::Backoff => {
                proc.cancel_backoff();
                Ok(())
            },
            _ => { proc.stop(config, true); Ok(()) } // manual stop from shell
        }
    }

    // Compute diff between current programs and a new config
    fn compute_diff(&self, new_config: &TaskmasterConfig) -> ConfigDiff {
        let mut diff = ConfigDiff { added: vec![], removed: vec![], changed: vec![] };
        for (name, new_prog) in &new_config.programs {
            match self.programs.get(name) {
                None      => diff.added.push(name.clone()),
                Some(old) => if old.config != *new_prog { diff.changed.push(name.clone()); }
            }
        }
        for name in self.programs.keys() {
            if !new_config.programs.contains_key(name) { diff.removed.push(name.clone()); }
        }
        diff
    }

    // Generate process names for a program (handles numprocs and process_name template)
    fn find_name(program_name: &str, program_config: &ProgramConfig) -> Vec<String> {
        let process_name = &program_config.process_name;
        (0..program_config.numprocs).map(|i| {
            if process_name.is_empty() {
                program_name.to_string()
            } else {
                format!("{}:{}", program_name, Self::replace_process_num(process_name, i))
            }
        }).collect()
    }

    // Replace <process_num> placeholder with zero-padded index
    fn replace_process_num(process_name: &str, index: u16) -> String {
        process_name.replace("<process_num>", &format!("{index}"))
    }
}
