use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

type Sink = Arc<dyn Fn(&str) + Send + Sync>;

static SINK: OnceLock<Sink> = OnceLock::new();

pub fn install_sink(sink: Sink) {
    let _ = SINK.set(sink);
}

pub fn enabled() -> bool {
    SINK.get().is_some()
}

pub fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

pub fn write_fields(fields: impl FnOnce() -> String) {
    let Some(sink) = SINK.get() else {
        return;
    };
    sink(&fields());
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
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
