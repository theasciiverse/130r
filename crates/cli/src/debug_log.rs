//! Session log for finding faults, off unless asked for: `130R_DEBUG_LOG=file`
//! appends to a file, and `LOG_LEVEL=debug` (or `RUST_LOG=debug`) writes to the
//! standard error output when that is not the terminal, as in
//! `LOG_LEVEL=debug 130r 2>130r.log`. It holds every key and resize event, the
//! screens entered, what the display and sound found, and one line about the
//! car per second.

use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal as _, Write as _};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};

/// Time between two lines about the car.
const SNAPSHOT_PERIOD: Duration = Duration::from_secs(1);

enum Sink {
    File(File),
    Stderr,
}

struct Log {
    started: Instant,
    sink: Sink,
    last_snapshot: Option<Instant>,
}

fn open() -> Option<Mutex<Log>> {
    let sink = if let Some(path) = engine::profile::env_setting("130R_DEBUG_LOG") {
        Sink::File(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()?,
        )
    } else {
        let asked = ["LOG_LEVEL", "RUST_LOG"].iter().any(|name| {
            std::env::var(name)
                .is_ok_and(|level| matches!(level.to_ascii_lowercase().as_str(), "debug" | "trace"))
        });
        if !asked || io::stderr().is_terminal() {
            return None;
        }
        Sink::Stderr
    };
    Some(Mutex::new(Log {
        started: Instant::now(),
        sink,
        last_snapshot: None,
    }))
}

fn log_file() -> Option<&'static Mutex<Log>> {
    static LOG: OnceLock<Option<Mutex<Log>>> = OnceLock::new();
    LOG.get_or_init(open).as_ref()
}

fn write(log: &mut Log, message: &str) {
    let line = format!("{:.3} {message}\n", log.started.elapsed().as_secs_f64());
    let _ = match &mut log.sink {
        Sink::File(file) => file.write_all(line.as_bytes()),
        Sink::Stderr => io::stderr().write_all(line.as_bytes()),
    };
}

/// Writes one line when a log was asked for.
pub fn log(message: &str) {
    if let Some(Ok(mut log)) = log_file().map(Mutex::lock) {
        write(&mut log, message);
    }
}

/// Reads the next terminal event and logs it.
pub fn read_event() -> io::Result<Event> {
    let event = event::read()?;
    if log_file().is_some() {
        log(&format!("input {event:?}"));
    }
    Ok(event)
}

/// Writes what `describe` returns, at most once per second.
pub fn snapshot(describe: impl FnOnce() -> String) {
    let Some(Ok(mut log)) = log_file().map(Mutex::lock) else {
        return;
    };
    if log
        .last_snapshot
        .is_none_or(|last| last.elapsed() >= SNAPSHOT_PERIOD)
    {
        log.last_snapshot = Some(Instant::now());
        write(&mut log, &describe());
    }
}
