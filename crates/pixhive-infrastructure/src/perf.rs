use std::{
    fs::{self, File, OpenOptions},
    io::{LineWriter, Write},
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Logger {
    start: Instant,
    writer: Mutex<LineWriter<File>>,
}

static ENABLED: OnceLock<bool> = OnceLock::new();
static LOGGER: OnceLock<Option<Logger>> = OnceLock::new();

pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        std::env::var_os("PIXHIVE_PERF").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    })
}

fn logger() -> Option<&'static Logger> {
    if !enabled() {
        return None;
    }
    LOGGER
        .get_or_init(|| {
            let path = std::env::var_os("PIXHIVE_PERF_FILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let dir = std::env::var_os("PIXHIVE_PERF_DIR")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("target").join("perf"));
                    let stamp = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis();
                    dir.join(format!("perf-{stamp}.jsonl"))
                });
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = fs::create_dir_all(parent);
            }
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()?;
            Some(Logger {
                start: Instant::now(),
                writer: Mutex::new(LineWriter::new(file)),
            })
        })
        .as_ref()
}

pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

pub fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

pub fn write_line(fields: impl FnOnce(f64) -> String) {
    let Some(logger) = logger() else {
        return;
    };
    let ts_ms = ms(logger.start.elapsed());
    let mut line = fields(ts_ms);
    if !line.ends_with('\n') {
        line.push('\n');
    }
    if let Ok(mut writer) = logger.writer.lock() {
        let _ = writer.write_all(line.as_bytes());
    }
}
