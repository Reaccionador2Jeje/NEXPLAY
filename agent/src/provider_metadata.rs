use serde::Serialize;
use std::{env, fs};

#[derive(Debug, Clone, Serialize)]
pub struct ProviderMetadata {
    pub architecture: String,
    pub operating_system: String,
    pub logical_cpus: usize,
    pub memory_total_mb: Option<u64>,
    pub gpu_detected: bool,
    pub gpu_devices: Vec<String>,
    pub runtime: &'static str,
    pub runtime_mode: &'static str,
    pub gpu_passthrough: bool,
    pub stream_ready: bool,
    pub agent_version: &'static str,
}

/// Runtime mode for this host. `local` means the game runs directly on the
/// player's own machine; `remote` is a standalone community/provider host that
/// must pass through GPU and stream video before it can receive sessions.
pub fn runtime_mode() -> &'static str {
    match env::var("NEXPLAY_RUNTIME_MODE").as_deref() {
        Ok("local") => "local",
        _ => "remote",
    }
}

pub fn collect() -> ProviderMetadata {
    let logical_cpus = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1);
    let memory_total_mb = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|contents| {
            contents.lines().find_map(|line| {
                let value = line
                    .strip_prefix("MemTotal:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()?;
                Some(value / 1024)
            })
        });
    let gpu_devices = fs::read_dir("/sys/class/drm")
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("card"))
        .filter_map(|entry| fs::read_to_string(entry.path().join("device/vendor")).ok())
        .map(|vendor| vendor.trim().to_owned())
        .filter(|vendor| !vendor.is_empty())
        .collect::<Vec<_>>();
    let mut gpu_devices = gpu_devices;
    gpu_devices.sort();
    gpu_devices.dedup();

    let mode = runtime_mode();
    let gpu_detected = !gpu_devices.is_empty();
    // A local host plays directly on its own GPU, so it needs no passthrough
    // and no video transport. A remote host is never advertised as stream-ready
    // until GPU passthrough and the Sunshine transport are verified.
    let gpu_passthrough = mode == "remote"
        && gpu_detected
        && env::var("NEXPLAY_GPU_PASSTHROUGH").as_deref() == Ok("1");
    let stream_ready = mode == "local"
        || (gpu_passthrough && env::var("NEXPLAY_STREAM_READY").as_deref() == Ok("1"));

    ProviderMetadata {
        architecture: std::env::consts::ARCH.to_owned(),
        operating_system: std::env::consts::OS.to_owned(),
        logical_cpus,
        memory_total_mb,
        gpu_detected,
        gpu_devices,
        runtime: "nelroot",
        runtime_mode: mode,
        gpu_passthrough,
        stream_ready,
        agent_version: env!("CARGO_PKG_VERSION"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_has_valid_basics() {
        let metadata = collect();
        assert!(metadata.logical_cpus >= 1);
        assert!(!metadata.architecture.is_empty());
        assert_eq!(metadata.runtime, "nelroot");
        assert!(metadata.runtime_mode == "local" || metadata.runtime_mode == "remote");
    }
}
