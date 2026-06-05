# Taskmaster

A job control daemon written in Rust, inspired by [supervisord](http://supervisord.org/).
Taskmaster starts, monitors, and restarts child processes according to a YAML configuration file.
It provides an interactive control shell and reloads its configuration on SIGHUP — without restarting unmodified processes.

---

## Requirements

- Rust toolchain (`cargo`, `rustc`)
- Linux (VM required per project spec)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
```

---

## Build & Run

```bash
cargo build --release
cargo run <config.yaml>

# Example:
cargo run taskmaster.yaml
```

Taskmaster stays in the foreground and opens an interactive shell.
Logs are written to `taskmaster.log` in the current directory.

---

## Shell Commands

| Command | Description |
|---|---|
| `status` | Show status of all supervised processes |
| `start <name>` | Start a program or a specific process |
| `stop <name>` | Stop a program or a specific process |
| `restart <name>` | Restart a program or a specific process |
| `reread` | Reload config file and report changes (does not apply them) |
| `update [name]` | Apply config changes (add/remove/restart changed programs) |
| `shutdown` | Stop all processes and exit taskmaster |
| `exit` / `quit` | Exit the shell (same as shutdown) |

`<name>` can be a program name (`nginx`) or a specific process (`nginx:nginx_0`).

---

## Configuration File

```yaml
programs:
  my_program:
    command: "/bin/sleep 30"       # command to run (required)
    numprocs: 1                    # number of instances (default: 1)
    process_name: "proc_<process_num>"  # required if numprocs > 1
    autostart: true                # start at launch (default: true)
    autorestart: unexpected        # always | never | unexpected (default: unexpected)
    exitcodes: [0]                 # expected exit codes (default: [0])
    startsecs: 1                   # seconds before considered RUNNING (default: 1)
    startretries: 3                # max spawn attempts before FATAL (default: 3)
    stopsignal: TERM               # signal to stop process (default: TERM)
    stopwaitsecs: 10               # seconds before SIGKILL (default: 10)
    stdout_logfile: AUTO           # AUTO | NONE | /path/to/file (default: AUTO)
    stderr_logfile: AUTO
    environment:
      MY_VAR: "hello"
    directory: "/tmp"              # working directory (default: cwd)
    umask: "022"                   # umask in octal (default: inherited)
```

- `AUTO` → creates `<process_name>-stdout.log` in the current directory
- `NONE` → discards output (`/dev/null`)

---

## Signals

| Signal | Effect |
|---|---|
| `SIGHUP` | Reload config and apply changes (same as `update`) |
| `SIGINT` (Ctrl+C) | Gracefully stop all processes and exit |

---

## Process States

```
STOPPED
  └─► STARTING ──(startsecs ok)──► RUNNING ──► STOPPING ──► STOPPED
           │                           │
           │ (crash before startsecs)  │ (process exits)
           ▼                           ▼
        EXITED ◄──────────────────── EXITED
           │
           └─(startretries exceeded)──► FATAL
```

| State | Description |
|---|---|
| `STOPPED` | Not running (autostart=false or manually stopped) |
| `STARTING` | Spawned, waiting for startsecs before RUNNING |
| `RUNNING` | Running and considered healthy |
| `STOPPING` | Stop signal sent, waiting for exit |
| `EXITED(code)` | Exited normally |
| `KILLED(-1)` | Killed by signal |
| `FATAL` | Too many failed starts, will not retry, or Exit too quick |

---

## Architecture

```
main()
  ├── Arc<Mutex<Supervisor>>     shared between main thread and shell thread
  ├── Shell thread               blocking readline, dispatches commands via lock()
  └── Main loop (200ms tick)     supervisor.tick() — advances all state machines
```

### Source layout

```
src/
├── main.rs        entry point, tick loop, signal setup
├── config.rs      YAML parsing, ProgramConfig structs
├── supervisor.rs  core logic: manages programs and processes
├── process.rs     single process state machine (spawn, stop, kill, tick)
├── shell.rs       interactive shell (rustyline, command dispatch)
└── logger.rs      append-only file logger with timestamps
```

### Autorestart behavior

| State | `never` | `always` | `unexpected` |
|---|---|---|---|
| Exited with expected code | no | yes | no |
| Exited with unexpected code | no | yes | yes |
| Killed by signal (-1) | no | yes | yes |
| Stopped manually | no | no | no |
| Fatal | no | no | no |

---

## Regression Test Scenario

Run with `cargo run test.yaml` before each commit to catch regressions.

### 1. Launch
```
cargo run test.yaml
status
```
Expected:
- `always_restart` → RUNNING
- `no_respawn` → RUNNING or EXITED(0) after 3s
- `broken` → BACKOFF then FATAL
- `fast_exit` → BACKOFF then FATAL
- `hard_stopper`, `usr1_stop`, `env_test`, `workdir_test`, `umask_test`, `live` → RUNNING
- `manual` → STOPPED
- `multi:worker_0/1/2` → RUNNING

### 2. Autorestart always
Wait 6s:
```
status always_restart
```
Expected: new PID, still RUNNING

### 3. Autorestart unexpected — no respawn on clean exit
Wait 4s:
```
status no_respawn
```
Expected: EXITED(0), same PID, no respawn

### 4. Stop → STOPPED, no respawn
```
stop live
status live
```
Expected: STOPPED, does not respawn because manually stopped

### 5. Start manual
```
start manual
status manual
```
Expected: RUNNING

### 6. Stop → STOPPED (not KILLED)
```
stop manual
status manual
```
Expected: STOPPED

### 7. SIGKILL after stopwaitsecs
```
stop hard_stopper
```
Wait 3s, then:
```bash
cat taskmaster.log | grep hard_stopper
```
Expected: `killed (SIGKILL, stopwaitsecs exceeded)`

### 8. Restart
```
restart live
status live
```
Expected: new PID, RUNNING

### 9. File checks
```bash
cat /tmp/env_test.log | grep MY_VAR    # → MY_VAR=hello_taskmaster
cat /tmp/workdir_test.log              # → /tmp
ls -la /tmp/umask_test.txt             # → -rw-------
```

### 10. Reread / Update
Edit `live` in `test.yaml` (e.g. change `autorestart: always`), then:
```
reread
```
Expected: `live: changed`
```
update live
status live
```
Expected: RUNNING with new PID

### 11. Update — add a program
Add a program in `test.yaml`, then:
```
update
status <new>
```
Expected: visible, RUNNING if autostart=true

### 12. Update — remove a program
Remove a program from `test.yaml`, then:
```
update
status <removed>
```
Expected: `ERROR (no such process)`

### 13. SIGHUP
Edit `test.yaml`, then in another terminal:
```bash
pkill -SIGHUP taskmaster
```
Expected: same effect as `update`

### 14. Shutdown
```
shutdown
```
Expected: all processes killed, taskmaster exits cleanly, no orphans:
```bash
ps aux | grep sleep   # should show nothing
```
---

## BONUS:
### More advanced reporting system:
#### For alerts :

```bash
python3 logger_web.py
```
The Python script is a minimal HTTP server that accepts POST requests. It's needed because python3 -m http.server only handles GET — it rejects POST with 501. The script just reads the JSON body and prints it, acting as a simple webhook receiver for testing.
#### For live logging :
```bash
sudo tail -f /var/log/syslog | grep taskmaster
journalctl -f -t taskmaster
```
