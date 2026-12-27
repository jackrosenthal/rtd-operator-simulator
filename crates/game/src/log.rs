//! The log: on standard error, and in a file to send with a problem report.

use std::backtrace::Backtrace;
use std::fs::{self, File};
use std::path::Path;
use std::sync::Mutex;

use anyhow::Context;
use sysinfo::System;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

/// With the commit in packages.
pub const VERSION: &str = match option_env!("RTD_SIM_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Which file gets a copy of the log.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Copy {
    Off,
    New,
    /// The file of the process which started this one.
    Same,
}

/// A new file keeps the last one as `rtd-sim.old.log`.
fn create(folder: &Path, new: bool) -> anyhow::Result<File> {
    let path = folder.join("rtd-sim.log");
    fs::create_dir_all(folder)?;
    if new && path.exists() {
        fs::rename(&path, path.with_extension("old.log"))?;
    }
    let mut options = File::options();
    let file = options.create(true).append(true).open(&path);
    file.with_context(|| format!("writing {}", path.display()))
}

/// A copy in `folder` also records crashes, and what the computer is.
/// `messages` replaces the usual choice of messages.
pub fn start(copy: Copy, folder: &Path, messages: Option<&str>) {
    let filter = |usual| EnvFilter::new(messages.unwrap_or(usual));
    let console = fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(filter(
            "warn,renet=off,renetcode=off,rtd_sim=info,rtd_race=info",
        ));
    let file = (copy != Copy::Off).then(|| create(folder, copy == Copy::New));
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
            .with_filter(filter(
                "warn,renet=off,renetcode=off,rtd_sim=info,rtd_race=info,rtd_render=info,rtd_audio=info",
            ))
    });
    tracing_subscriber::registry()
        .with(console)
        .with(file)
        .init();
    if let Some(e) = failure {
        tracing::warn!("no log file: {e:#}");
    }
    if logging {
        tracing::info!("RTD Operator Simulator {VERSION} on {}", computer());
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
