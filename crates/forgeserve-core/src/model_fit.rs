use crate::HardwareSnapshot;

const GIB: u64 = 1024 * 1024 * 1024;

/// A conservative capacity classification, not a performance measurement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FitLevel {
    Likely,
    Limited,
    Insufficient,
}

impl FitLevel {
    /// A label intended for user-interface presentation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Likely => "likely fits",
            Self::Limited => "may run slowly",
            Self::Insufficient => "insufficient capacity",
        }
    }
}

/// A capacity estimate for a quantized model file on one machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelFit {
    pub minimum_ram_bytes: u64,
    pub recommended_ram_bytes: u64,
    pub minimum_vram_bytes: u64,
    pub memory: FitLevel,
    pub gpu: Option<FitLevel>,
}

/// Estimates model capacity from its on-disk quantized size and the current hardware snapshot.
///
/// This deliberately reserves headroom for runtime allocations and context. It does not predict
/// tokens per second; use a completed local benchmark for measured performance.
#[must_use]
pub fn assess_model_fit(model_bytes: u64, hardware: &HardwareSnapshot) -> ModelFit {
    let minimum_ram_bytes = model_bytes
        .saturating_add(model_bytes / 8)
        .saturating_add(2 * GIB);
    let recommended_ram_bytes = model_bytes
        .saturating_add(model_bytes / 4)
        .saturating_add(4 * GIB);
    let accelerator_memory_bytes = model_bytes.saturating_add(GIB);
    let memory = if hardware.available_memory_bytes >= minimum_ram_bytes {
        FitLevel::Likely
    } else if hardware.total_memory_bytes >= minimum_ram_bytes {
        FitLevel::Limited
    } else {
        FitLevel::Insufficient
    };
    let gpu = hardware
        .gpus
        .iter()
        .map(|gpu| gpu.total_vram_bytes)
        .max()
        .map(|vram| {
            if vram >= accelerator_memory_bytes {
                FitLevel::Likely
            } else {
                FitLevel::Limited
            }
        });
    ModelFit {
        minimum_ram_bytes,
        recommended_ram_bytes,
        minimum_vram_bytes: accelerator_memory_bytes,
        memory,
        gpu,
    }
}

#[cfg(test)]
mod tests {
    use crate::{GpuDevice, HardwareSnapshot};

    use super::{FitLevel, GIB, assess_model_fit};

    fn hardware(
        available_memory_bytes: u64,
        total_memory_bytes: u64,
        vram: Option<u64>,
    ) -> HardwareSnapshot {
        HardwareSnapshot {
            architecture: "x86_64".to_owned(),
            cpu_name: None,
            logical_cpus: 8,
            physical_cpus: Some(4),
            total_memory_bytes,
            available_memory_bytes,
            disks: Vec::new(),
            gpus: vram
                .map(|total_vram_bytes| {
                    vec![GpuDevice {
                        name: "Example GPU".to_owned(),
                        total_vram_bytes,
                        driver_version: None,
                    }]
                })
                .unwrap_or_default(),
        }
    }

    #[test]
    fn marks_capacity_that_is_available_now_as_likely() {
        let fit = assess_model_fit(4 * GIB, &hardware(12 * GIB, 16 * GIB, Some(8 * GIB)));

        assert_eq!(fit.memory, FitLevel::Likely);
        assert_eq!(fit.gpu, Some(FitLevel::Likely));
    }

    #[test]
    fn distinguishes_busy_memory_from_insufficient_total_memory() {
        let limited = assess_model_fit(4 * GIB, &hardware(2 * GIB, 16 * GIB, None));
        let insufficient = assess_model_fit(12 * GIB, &hardware(2 * GIB, 8 * GIB, None));

        assert_eq!(limited.memory, FitLevel::Limited);
        assert_eq!(insufficient.memory, FitLevel::Insufficient);
    }
}
