use serde::Serialize;
use std::{
    net::{SocketAddr, TcpStream},
    path::Path,
    process::Command,
    time::Duration,
};

const SUNSHINE_WEB_PORT: u16 = 47_990;

#[derive(Debug, Serialize)]
pub struct StreamingStatus {
    /// Sunshine binary or Flatpak installation is present on this host.
    pub sunshine_installed: bool,
    /// A Sunshine process is visible in the local process table.
    pub sunshine_process_running: bool,
    /// The local Sunshine web service accepts a TCP connection.
    pub sunshine_web_ui_reachable: bool,
    /// A graphics device node is visible to this host.
    pub gpu_device_present: bool,
    /// NVIDIA's diagnostic utility is available.
    pub nvidia_smi_available: bool,
    /// Whether this build has a real client-to-host video transport.
    pub video_transport_supported: bool,
    /// Readiness label deliberately distinguishes diagnostics from streaming.
    pub state: &'static str,
    /// Explicit blockers; never imply that a reachable web UI means a playable stream.
    pub blockers: Vec<&'static str>,
}

fn executable_on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };

    std::env::split_paths(&path).any(|directory| {
        let candidate = directory.join(name);
        candidate.is_file()
    })
}

#[cfg(target_os = "linux")]
fn sunshine_process_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };

    entries.flatten().any(|entry| {
        let name = entry.file_name();
        if !name.to_string_lossy().bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }

        let comm = std::fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
        comm.trim() == "sunshine"
    })
}

#[cfg(not(target_os = "linux"))]
fn sunshine_process_running() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn gpu_device_present() -> bool {
    let dri = std::fs::read_dir("/dev/dri")
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false);
    let nvidia = Path::new("/dev/nvidia0").exists();
    dri || nvidia
}

#[cfg(not(target_os = "linux"))]
fn gpu_device_present() -> bool {
    false
}

fn sunshine_installed() -> bool {
    executable_on_path("sunshine")
        || Path::new("/var/lib/flatpak/app/dev.lizardbyte.sunshine").exists()
        || Path::new("/home").read_dir().is_ok_and(|mut users| {
            users.any(|user| {
                user.ok().is_some_and(|user| {
                    user.path()
                        .join(".local/share/flatpak/app/dev.lizardbyte.sunshine")
                        .exists()
                })
            })
        })
}

fn web_ui_reachable() -> bool {
    let address: SocketAddr = ([127, 0, 0, 1], SUNSHINE_WEB_PORT).into();
    TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
}

pub fn inspect() -> StreamingStatus {
    let installed = sunshine_installed();
    let process_running = sunshine_process_running();
    let web_reachable = web_ui_reachable();
    let gpu_present = gpu_device_present();
    let nvidia_smi = executable_on_path("nvidia-smi");

    let mut blockers = Vec::new();
    if !installed {
        blockers.push("sunshine_not_installed");
    }
    if !process_running {
        blockers.push("sunshine_process_not_detected");
    }
    if !web_reachable {
        blockers.push("sunshine_local_web_service_unreachable");
    }
    if !gpu_present {
        blockers.push("host_gpu_device_not_detected");
    }
    blockers.push("nelroot_gpu_device_passthrough_not_implemented");
    blockers.push("guest_network_publishing_not_implemented");
    blockers.push("nexplay_video_transport_not_implemented");

    let state = if installed && process_running && web_reachable && gpu_present {
        "host_diagnostics_passed"
    } else {
        "unavailable"
    };

    StreamingStatus {
        sunshine_installed: installed,
        sunshine_process_running: process_running,
        sunshine_web_ui_reachable: web_reachable,
        gpu_device_present: gpu_present,
        nvidia_smi_available: nvidia_smi,
        video_transport_supported: false,
        state,
        blockers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sunshine_port_is_loopback_only() {
        let address: SocketAddr = ([127, 0, 0, 1], SUNSHINE_WEB_PORT).into();
        assert!(address.ip().is_loopback());
    }

    #[test]
    fn transport_is_never_reported_as_available_by_diagnostics() {
        let status = inspect();
        assert!(!status.video_transport_supported);
        assert!(status.blockers.contains(&"nexplay_video_transport_not_implemented"));
    }
}
