use serde::Serialize;
use std::{fs, path::Path};

#[derive(Debug, Clone, Serialize)]
pub struct ProviderMetadata {
    pub architecture: String,
    pub operating_system: String,
    pub logical_cpus: usize,
    pub memory_total_mb: Option<u64>,
    pub gpu_detected: bool,
    pub gpu_devices: Vec<String>,
    pub runtime: &'static str,
    pub agent_version: &'static str,
}

pub fn collect() -> ProviderMetadata {
    let logical_cpus = std::thread::available_parallelism().map(usize::from).unwrap_or(1);
    let memory_total_mb = fs::read_to_string("/proc/meminfo").ok().and_then(|contents| {
        contents.lines().find_map(|line| {
            let value = line.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok()?;
            Some(value / 1024)
        })
    });
    let gpu_devices = fs::read_dir("/sys/class/drm").ok().into_iter().flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("card"))
        .filter_map(|entry| fs::read_to_string(entry.path().join("device/vendor")).ok())
        .map(|vendor| vendor.trim().to_owned())
        .filter(|vendor| !vendor.is_empty())
        .collect::<Vec<_>>();
    let mut gpu_devices = gpu_devices;
    gpu_devices.sort();
    gpu_devices.dedup();

    ProviderMetadata {
        architecture: std::env::consts::ARCH.to_owned(),
        operating_system: std::env::consts::OS.to_owned(),
        logical_cpus,
        memory_total_mb,
        gpu_detected: !gpu_devices.is_empty(),
        gpu_devices,
        runtime: "nelroot",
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
    }
}
