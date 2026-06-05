// config.rs — Parsing Taskmaster's configuration

use std::{fs, fmt, env};
use std::collections::HashMap;
use std::sync::OnceLock;
use serde::{Serialize, Deserialize};
use serde::de::{self, Deserializer};

#[derive(Debug)]
pub struct ConfigError(String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AutorestartParam {
    Always, 
    Never, 
    Unexpected,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
pub enum StopSignal {
    TERM,
    HUP,
    INT,
    QUIT,
    KILL,
    USR1,
    USR2,
}

#[derive(Deserialize, Debug, Clone)]
pub struct TaskmasterConfig {
    pub programs: HashMap<String, ProgramConfig>, // <name, associated config>
}

impl fmt::Display for TaskmasterConfig {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut program_names: Vec<&String> = self.programs.keys().collect();
        program_names.sort();
        for (index, name) in program_names.iter().enumerate() {
            let program = &self.programs[*name];
            writeln!(f, "{}:", name)?;
            writeln!(f, "{}", program)?;
            if index + 1 < program_names.len() {
                writeln!(f)?;
            }
        }
        Ok(())
    }
}

fn format_autorestart(value: &AutorestartParam) -> &'static str {
    match value {
        AutorestartParam::Always => "always",
        AutorestartParam::Never => "never",
        AutorestartParam::Unexpected => "unexpected",
    }
}

fn format_stopsignal(value: &StopSignal) -> &'static str {
    match value {
        StopSignal::TERM => "TERM",
        StopSignal::HUP => "HUP",
        StopSignal::INT => "INT",
        StopSignal::QUIT => "QUIT",
        StopSignal::KILL => "KILL",
        StopSignal::USR1 => "USR1",
        StopSignal::USR2 => "USR2",
    }
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct ProgramConfig {
    pub command: String,
    pub process_name: String,
    pub numprocs: u16,
    pub autostart: bool,
    pub startsecs: u16,
    pub startretries: u16,
    pub autorestart: AutorestartParam,
    pub exitcodes: Vec<i32>,
    pub stopsignal: StopSignal,
    pub stopwaitsecs: u16,
    pub stdout_logfile: String,
    pub stderr_logfile: String,
    pub environment: HashMap<String, String>,
    pub directory: String,
    #[serde(deserialize_with = "deserialize_umask")]
    pub umask: u16,
}

impl fmt::Display for ProgramConfig {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "    command: {}", self.command)?;
        writeln!(f, "    process_name: {}", self.process_name)?;
        writeln!(f, "    numprocs: {}", self.numprocs)?;
        writeln!(f, "    autostart: {}", self.autostart)?;
        writeln!(f, "    startsecs: {}", self.startsecs)?;
        writeln!(f, "    startretries: {}", self.startretries)?;
        writeln!(f, "    autorestart: {}", format_autorestart(&self.autorestart))?;
        writeln!(f, "    exitcodes: {:?}", self.exitcodes)?;
        writeln!(f, "    stopsignal: {}", format_stopsignal(&self.stopsignal))?;
        writeln!(f, "    stopwaitsecs: {}", self.stopwaitsecs)?;
        writeln!(f, "    stdout_logfile: {}", self.stdout_logfile)?;
        writeln!(f, "    stderr_logfile: {}", self.stderr_logfile)?;
        writeln!(f, "    directory: {}", self.directory)?;
        writeln!(f, "    umask: {:04o}", self.umask)?;
        if self.environment.is_empty() {
            writeln!(f, "    environment: {{}}")?;
        }
        else {
            writeln!(f, "    environment:")?;
            let mut env_vars: Vec<(&String, &String)> = self.environment.iter().collect();
            env_vars.sort_by(|a, b| a.0.cmp(b.0));
            for (key, value) in env_vars {
                writeln!(f, "      {}: {}", key, value)?;
            }
        }
        Ok(())
    }
}

impl Default for ProgramConfig {
    fn default() -> Self {
        Self {
            command: String::from(""),
            process_name: String::from(""),
            numprocs: 1,
            autostart: true,
            startsecs: 1,
            startretries: 3,
            autorestart: AutorestartParam::Unexpected,
            exitcodes: vec![0],
            stopsignal: StopSignal::TERM,
            stopwaitsecs: 10,
            stdout_logfile: String::from("AUTO"),
            stderr_logfile: String::from("AUTO"),
            environment: HashMap::new(),
            directory: get_parent_directory(),
            umask: get_parent_umask(),
        }
    }
}

fn get_parent_directory() -> String {
    env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| String::from("."))
}

fn get_parent_umask() -> u16 {
    static UMASK: OnceLock<u16> = OnceLock::new();
    *UMASK.get_or_init(|| {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn umask(mask: std::ffi::c_uint) -> std::ffi::c_uint;
            }
            unsafe {
                let current_mask = umask(0);
                umask(current_mask);
                current_mask as u16
            }
        }
        #[cfg(not(unix))]
        {
            0o022 
        }
    })
}

// Needed to force the umask field to be parsed as an octal number
fn deserialize_umask<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let a = serde_yml::Value::deserialize(deserializer)?;
    let s = scalar_as_string(a, "umask")?;
    u16::from_str_radix(s.trim(), 8)
        .map_err(|_| de::Error::custom(format!(
            "{} can not be converted to an octal type",
            s,
        )))
}

fn scalar_as_string<E>(value: serde_yml::Value, field: &str) -> Result<String, E>
where
    E: de::Error,
{
    match value {
        serde_yml::Value::Null => Ok(String::from("null")),
        serde_yml::Value::String(text) => Ok(text),
        serde_yml::Value::Number(number) => Ok(number.to_string()),
        serde_yml::Value::Bool(boolean) => Ok(boolean.to_string()),
        _ => Err(de::Error::custom(format!(
            "invalid type for '{}': expected scalar (string, number, or boolean)",
            field
        ))),
    }
}

pub fn load(path: &str) -> Result<TaskmasterConfig, ConfigError> {
    let content: String = fs::read_to_string(path).map_err(|e| ConfigError(format!("Failed to read file '{}': {}", path, e)))?;
    let deserializer = serde_yml::Deserializer::from_str(&content);
    let config: TaskmasterConfig = serde_path_to_error::deserialize(deserializer).map_err(|error| {
            let source = error.into_inner();
            ConfigError(format!("ERROR in file '{}': {}", path, source,))
        })?;
    for (name, program) in &config.programs {
        if program.numprocs > 1 && !program.process_name.contains("<process_num>") {
            return Err(ConfigError(format!(
                "ERROR in file '{}': <process_num> must be present within process_name when numprocs > 1 in section  'program:{}'",
                path,
                name,
            )));
        }
        if program.process_name.contains("*") {
            return Err(ConfigError(format!(
                "ERROR in file '{}': Invalid name: '{}' because of character: '*' in section 'program:{}'",
                path,
                program.process_name,
                name,
            )));
        }
        if program.process_name.contains(":") {
            return Err(ConfigError(format!(
                "ERROR in file '{}': Invalid name: '{}' because of character: ':' in section 'program:{}'",
                path,
                program.process_name,
                name,
            )));
        }
    }
    Ok(config)
}