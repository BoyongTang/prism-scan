//! File routing based on available CPU workers and the native memory architecture.
use super::{Backend, Engine, PrismError, ScalarEngine, SimdEngine, MIB};

const SPEC_THRESHOLD: u64 = 64 << 20;
const MULTICORE_SIMD_MAX: u64 = 4 << 30;

#[derive(Clone, Copy)]
pub(super) struct AdaptiveDispatcher {
    pub bytes: u64,
    pub simd_reason: &'static str,
    pub metal_reason: &'static str,
}

impl AdaptiveDispatcher {
    pub fn for_file(
        requested_mib: Option<usize>,
        engine: Engine,
        threads: usize,
    ) -> Result<Self, &'static str> {
        Self::resolve(requested_mib, || {
            matches!(engine, Engine::Auto)
                && prefer_multicore_simd(
                    cfg!(all(target_os = "macos", target_arch = "aarch64")),
                    std::thread::available_parallelism().map_or(1, |n| n.get()),
                    threads,
                )
        })
    }

    pub fn resolve(
        requested_mib: Option<usize>,
        prefer_cpu: impl FnOnce() -> bool,
    ) -> Result<Self, &'static str> {
        if let Some(mib) = requested_mib {
            return Ok(Self {
                bytes: (mib as u64)
                    .checked_mul(MIB as u64)
                    .ok_or("GPU threshold exceeds u64")?,
                simd_reason: "input below explicit GPU threshold",
                metal_reason: "explicit GPU threshold reached with unified-memory Metal",
            });
        }
        if prefer_cpu() {
            // Use the largest size sampled in P3 as a conservative CPU-first window.
            // This is a policy for multicore Apple Silicon, not a measured crossover.
            return Ok(Self {
                bytes: MULTICORE_SIMD_MAX + 1,
                simd_reason: "multicore Apple Silicon: SIMD through 4 GiB",
                metal_reason: "above multicore Apple Silicon SIMD range with unified-memory Metal",
            });
        }
        Ok(Self {
            bytes: SPEC_THRESHOLD,
            simd_reason: "input below default 64 MiB GPU threshold",
            metal_reason: "default 64 MiB threshold reached with unified-memory Metal",
        })
    }

    pub(super) fn select(
        self,
        engine: Engine,
        bytes: usize,
        threads: usize,
        open_gpu: impl FnOnce(Engine, bool) -> Result<Backend, PrismError>,
    ) -> Result<(Backend, &'static str), PrismError> {
        let simd = || Backend::cpu(Box::new(SimdEngine::detect()), threads);
        match engine {
            Engine::Scalar => Ok((
                Backend::cpu(Box::new(ScalarEngine), threads),
                "explicit scalar request",
            )),
            Engine::Simd => Ok((simd(), "explicit SIMD request")),
            Engine::Metal => Ok((open_gpu(engine, false)?, "explicit Metal request")),
            Engine::Vulkan => Ok((open_gpu(engine, false)?, "explicit wgpu/WGSL request")),
            Engine::Auto if (bytes as u64) < self.bytes => Ok((simd(), self.simd_reason)),
            Engine::Auto => {
                let (preferred, reason) = if cfg!(target_os = "macos") {
                    (Engine::Metal, self.metal_reason)
                } else {
                    (Engine::Vulkan, "GPU threshold reached with hardware Vulkan")
                };
                match open_gpu(preferred, true) {
                    Ok(device) => Ok((device, reason)),
                    Err(PrismError::MetalUnavailable) => {
                        Ok((simd(), "no suitable unified-memory Metal device"))
                    }
                    Err(PrismError::VulkanUnavailable) => {
                        Ok((simd(), "no suitable hardware Vulkan adapter"))
                    }
                    Err(error) => Err(error),
                }
            }
        }
    }
}

fn prefer_multicore_simd(apple_silicon: bool, available: usize, requested: usize) -> bool {
    // Four 16 MiB macro-chunks can be scanned concurrently at the usual
    // 64 MiB GPU threshold. Respect CPU limits and explicitly smaller pools.
    apple_silicon && available >= 4 && (requested == 0 || requested >= 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::{ChunkKernel, PrismError};

    #[test]
    fn multicore_policy_respects_available_and_requested_workers() {
        for (apple, available, requested, expected) in [
            (true, 8, 0, true),
            (true, 4, 4, true),
            (true, 3, 8, false),
            (true, 8, 2, false),
            (false, 16, 0, false),
        ] {
            assert_eq!(prefer_multicore_simd(apple, available, requested), expected);
        }
    }

    #[test]
    fn multicore_policy_stops_after_four_gib() {
        let calibrated = AdaptiveDispatcher::resolve(None, || true).unwrap();
        let standard = AdaptiveDispatcher::resolve(None, || false).unwrap();
        for bytes in [0, 16 << 20, 64 << 20, 256 << 20, 1 << 30, 4u64 << 30] {
            if let Ok(size) = usize::try_from(bytes) {
                let (_, reason) = calibrated
                    .select(Engine::Auto, size, 1, |_, _| {
                        panic!("probed Metal inside calibrated range")
                    })
                    .unwrap();
                assert_eq!(reason, calibrated.simd_reason);
            }
        }
        assert_eq!(standard.bytes, 64 << 20);
        if let Ok(size) = usize::try_from((4u64 << 30) + 1) {
            assert!(matches!(
                calibrated.select(Engine::Auto, size, 1, |_, _| Err(PrismError::Metal(
                    "probed".into()
                ))),
                Err(PrismError::Metal(_))
            ));
        }
        assert!(matches!(
            standard.select(Engine::Auto, 64 << 20, 1, |_, _| Err(PrismError::Metal(
                "probed".into()
            ))),
            Err(PrismError::Metal(_))
        ));
    }

    #[test]
    fn auto_probes_platform_hardware_and_only_explicit_wgpu_permits_software() {
        let forced = AdaptiveDispatcher::resolve(Some(0), || false).unwrap();
        let (backend, _) = forced
            .select(Engine::Auto, 0, 1, |preferred, auto| {
                assert!(auto);
                if cfg!(target_os = "macos") {
                    assert!(matches!(preferred, Engine::Metal));
                    Err(PrismError::MetalUnavailable)
                } else {
                    assert!(matches!(preferred, Engine::Vulkan));
                    Err(PrismError::VulkanUnavailable)
                }
            })
            .unwrap();
        assert_eq!(backend.name(), SimdEngine::detect().name());
        assert!(matches!(
            forced.select(Engine::Vulkan, 0, 1, |preferred, auto| {
                assert!(!auto);
                assert!(matches!(preferred, Engine::Vulkan));
                Err(PrismError::VulkanUnavailable)
            }),
            Err(PrismError::VulkanUnavailable)
        ));
    }

    #[test]
    fn explicit_threshold_bypasses_host_detection() {
        let forced =
            AdaptiveDispatcher::resolve(Some(0), || panic!("unnecessary host detection")).unwrap();
        assert!(matches!(
            forced.select(Engine::Auto, 32, 1, |_, _| Err(PrismError::Metal(
                "probed".into()
            ))),
            Err(PrismError::Metal(_))
        ));
        let threshold =
            AdaptiveDispatcher::resolve(Some(2), || panic!("unnecessary host detection")).unwrap();
        assert_eq!(threshold.bytes, 2 << 20);
        let (_, reason) = threshold
            .select(Engine::Auto, (2 << 20) - 1, 1, |_, _| {
                panic!("below override threshold")
            })
            .unwrap();
        assert_eq!(reason, "input below explicit GPU threshold");
    }
}
