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
