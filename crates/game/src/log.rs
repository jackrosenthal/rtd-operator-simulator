//! The log: on standard error, and in a file to send with a problem report.

use std::backtrace::Backtrace;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::Context;
use sysinfo::System;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

use crate::files;

fn filter(fallback: &str) -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(fallback))
}

pub fn path() -> PathBuf {
    files::config_dir().join("rtd-sim.log")
}

/// Starts a new file, and keeps the last one as `rtd-sim.old.log`.
fn create() -> anyhow::Result<File> {
    let path = path();
    fs::create_dir_all(files::config_dir())?;
    if path.exists() {
        fs::rename(&path, path.with_extension("old.log"))?;
    }
    File::create(&path).with_context(|| format!("writing {}", path.display()))
}

/// `to_file` also records crashes, and what the computer is.
pub fn start(to_file: bool) {
    let console = fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(filter("warn,rtd_sim=info"));
    let file = to_file.then(create);
    let (file, failure) = match file {
        Some(Ok(f)) => (Some(f), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let logging = file.is_some();
    let file = file.map(|f| {
        fmt::layer()
            .with_ansi(false)
            .with_writer(Mutex::new(f))
            .with_filter(filter("warn,rtd_sim=info,rtd_render=info,rtd_audio=info"))
    });
    tracing_subscriber::registry()
        .with(console)
        .with(file)
        .init();
    if let Some(e) = failure {
        tracing::warn!("no log file: {e:#}");
    }
    if logging {
        tracing::info!(
            "RTD Operator Simulator {} on {}",
            env!("CARGO_PKG_VERSION"),
            computer()
        );
        let show = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            tracing::error!("crashed: {info}\n{}", Backtrace::force_capture());
            show(info);
        }));
    }
}

/// The system, the processor, and the memory; no names of people or hosts.
pub fn computer() -> String {
    let os = System::long_os_version().unwrap_or_else(|_| std::env::consts::OS.into());
    let Ok(mut system) = System::new() else {
        return os;
    };
    system.refresh_memory();
    system.refresh_cpu_all();
    let cpu = system.cpus().first().map_or("unknown", |c| c.brand());
    format!(
        "{os}, {cpu}, {} threads, {:.0} GB of memory",
        system.cpus().len(),
        system.total_memory() as f64 / 1e9,
    )
}
