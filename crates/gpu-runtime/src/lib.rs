//! # GPU runtime
//!
//! GPU capability detection behind one trait, with a CPU fallback so the
//! workspace builds and runs everywhere.
//!
//! No backend is bundled in this build: no CUDA, no Vulkan, no Metal. The trait
//! exists so the ASR, TTS and burn-in code can be written against a capability
//! question ("can this machine run the model?") instead of a specific vendor,
//! and so a later wave can add a backend without touching those call sites.
//!
//! The crate never guesses: `GpuBackend::capabilities` returns `None` when the
//! backend cannot answer, and the caller falls back to the CPU rather than
//! assuming a device.

use std::fmt;

/// GPU vendor a backend reports for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuVendor {
    /// NVIDIA.
    Nvidia,
    /// AMD.
    Amd,
    /// Intel.
    Intel,
    /// Apple (integrated or discrete).
    Apple,
    /// A vendor the enum does not name.
    Other,
}

/// What a backend can say about a device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuCapabilities {
    /// Vendor of the device.
    pub vendor: GpuVendor,
    /// Device name as the driver reports it.
    pub device_name: String,
    /// Dedicated memory, when the driver reports it.
    ///
    /// `None` means "not reported", not "no memory": integrated GPUs often
    /// share system memory and report nothing here.
    pub memory_bytes: Option<u64>,
    /// True when the device shares system memory with the CPU.
    pub unified_memory: bool,
    /// True when the device runs compute shaders, not only rasterization.
    pub supports_compute: bool,
}

/// A way of asking what this machine can do.
///
/// The trait is dyn-compatible so the application can hold one boxed backend,
/// chosen at start-up, without matching on a vendor enum.
pub trait GpuBackend: Send + Sync + 'static {
    /// Name of the backend, e.g. "cuda", "vulkan", "cpu".
    fn name(&self) -> &str;

    /// Whether the backend is present on this machine.
    fn is_available(&self) -> bool;

    /// What the backend reports about the best device it found.
    ///
    /// `None` when the backend cannot answer, which is the case for every
    /// backend this build ships.
    fn capabilities(&self) -> Option<GpuCapabilities>;
}

/// The fallback: work runs on the CPU.
///
/// It answers every question with "no device", so a caller that honours the
/// answer never tries to load a GPU model on a machine that has none.
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuFallbackBackend;

impl GpuBackend for CpuFallbackBackend {
    fn name(&self) -> &str {
        "cpu"
    }

    fn is_available(&self) -> bool {
        true
    }

    fn capabilities(&self) -> Option<GpuCapabilities> {
        None
    }
}

impl fmt::Display for CpuFallbackBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CPU fallback (no GPU backend in this build)")
    }
}

/// Pick the backend this machine can use.
///
/// Always the CPU fallback in this build; a later wave probes the installed
/// drivers first and only falls back when none answer.
pub fn detect_backend() -> Box<dyn GpuBackend> {
    Box::new(CpuFallbackBackend)
}

/// Whether any backend in this build reports a usable compute device.
pub fn has_compute_device() -> bool {
    detect_backend()
        .capabilities()
        .is_some_and(|capabilities| capabilities.supports_compute)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cpu_fallback_is_always_available() {
        let backend = CpuFallbackBackend;
        assert!(backend.is_available());
        assert_eq!(backend.name(), "cpu");
        assert_eq!(
            backend.to_string(),
            "CPU fallback (no GPU backend in this build)"
        );
    }

    #[test]
    fn no_backend_in_this_build_reports_a_device() {
        let backend = detect_backend();
        assert_eq!(backend.name(), "cpu");
        assert!(backend.capabilities().is_none());
        assert!(!has_compute_device());
    }

    #[test]
    fn the_fallback_is_a_plain_data_type() {
        let backend = CpuFallbackBackend;
        assert_eq!(backend.name(), CpuFallbackBackend::default().name());
        assert_eq!(format!("{:?}", GpuVendor::Nvidia), "Nvidia");
    }
}
