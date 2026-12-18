use std::{path::PathBuf, process::Command};

use sysinfo::{Disks, System};

/// A point-in-time, cross-platform view of host resources relevant to local model hosting.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HardwareSnapshot {
    pub architecture: String,
    pub cpu_name: Option<String>,
    pub logical_cpus: usize,
    pub physical_cpus: Option<usize>,
    pub total_memory_bytes: u64,
    pub available_memory_bytes: u64,
    pub disks: Vec<StorageVolume>,
    pub gpus: Vec<GpuDevice>,
}

/// Available space for a mounted local storage volume.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StorageVolume {
    pub mount_point: PathBuf,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

/// A GPU detected through a local vendor utility.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GpuDevice {
    pub name: String,
    pub total_vram_bytes: u64,
    pub driver_version: Option<String>,
}

/// Detects CPU, memory, storage, and locally reported GPU capacity without starting an engine or
/// accessing a model.
#[must_use]
pub fn detect_hardware() -> HardwareSnapshot {
    let mut system = System::new_all().ok();
    if let Some(system) = &mut system {
        system.refresh_all();
    }
    let disks = Disks::new_with_refreshed_list().map_or_else(
        |_| Vec::new(),
        |disks| {
            disks
                .iter()
                .map(|disk| StorageVolume {
                    mount_point: disk.mount_point().to_path_buf(),
                    total_bytes: disk.total_space(),
                    available_bytes: disk.available_space(),
                })
                .collect()
        },
    );
    HardwareSnapshot {
        architecture: std::env::consts::ARCH.to_owned(),
        cpu_name: system
            .as_ref()
            .and_then(|system| {
                system
                    .cpus()
                    .first()
                    .map(|cpu| cpu.brand().trim().to_owned())
            })
            .filter(|name| !name.is_empty()),
        logical_cpus: system.as_ref().map_or_else(
            || std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
            |system| system.cpus().len(),
        ),
        physical_cpus: System::physical_core_count().ok(),
        total_memory_bytes: system.as_ref().map_or(0, System::total_memory),
        available_memory_bytes: system.as_ref().map_or(0, System::available_memory),
        disks,
        gpus: detect_nvidia_gpus(),
    }
}

fn detect_nvidia_gpus() -> Vec<GpuDevice> {
    let Ok(output) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,driver_version",
            "--format=csv,noheader,nounits",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(parse_nvidia_gpu)
        .collect()
}

fn parse_nvidia_gpu(line: &str) -> Option<GpuDevice> {
    let mut columns = line.split(',').map(str::trim);
    let name = columns.next()?.to_owned();
    let total_vram_mib = columns.next()?.parse::<u64>().ok()?;
    let driver_version = columns
        .next()
        .filter(|version| !version.is_empty())
        .map(ToOwned::to_owned);
    if name.is_empty() {
        return None;
    }
    Some(GpuDevice {
        name,
        total_vram_bytes: total_vram_mib.checked_mul(1024 * 1024)?,
        driver_version,
    })
}

#[cfg(test)]
mod tests {
    use super::{detect_hardware, parse_nvidia_gpu};

    #[test]
    fn hardware_snapshot_has_a_platform_architecture() {
        let snapshot = detect_hardware();

        assert_ne!(snapshot.architecture, "");
        assert!(snapshot.logical_cpus > 0);
    }

    #[test]
    fn parses_nvidia_gpu_capacity() {
        let gpu = parse_nvidia_gpu("NVIDIA Example, 8192, 555.42").expect("GPU");

        assert_eq!(gpu.name, "NVIDIA Example");
        assert_eq!(gpu.total_vram_bytes, 8_589_934_592);
        assert_eq!(gpu.driver_version.as_deref(), Some("555.42"));
    }

    #[test]
    fn ignores_incomplete_nvidia_gpu_rows() {
        assert!(parse_nvidia_gpu("NVIDIA Example, unknown, 555.42").is_none());
    }
}
