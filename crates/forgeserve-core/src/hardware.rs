use std::path::PathBuf;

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
}

/// Available space for a mounted local storage volume.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StorageVolume {
    pub mount_point: PathBuf,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

/// Detects CPU, memory, and mounted-disk capacity without starting an engine or accessing a model.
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
    }
}

#[cfg(test)]
mod tests {
    use super::detect_hardware;

    #[test]
    fn hardware_snapshot_has_a_platform_architecture() {
        let snapshot = detect_hardware();

        assert_ne!(snapshot.architecture, "");
        assert!(snapshot.logical_cpus > 0);
    }
}
