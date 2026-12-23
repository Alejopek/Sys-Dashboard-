//! Splits physical memory into parts that always add up to the total.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Composition {
    pub total: u64,
    /// Anonymous process memory plus the small remainder the kernel does not itemize.
    pub apps: u64,
    /// tmpfs and memory shared between processes, which cannot be dropped like cache.
    pub shared: u64,
    pub kernel: u64,
    /// Pages held compressed in RAM by zswap.
    pub compressed: u64,
    /// Files, buffers and reclaimable kernel objects. Freed when applications need it.
    pub cache: u64,
    pub free: u64,
}

impl Composition {
    pub fn read() -> Option<Self> {
        Self::parse(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }

    pub fn parse(body: &str) -> Option<Self> {
        let mut result = Self::default();
        let (mut cached, mut anonymous_files) = (0, 0);
        for line in body.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let Some(bytes) = value
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .map(|kb| kb * 1024)
            else {
                continue;
            };
            match key {
                "MemTotal" => result.total = bytes,
                "MemFree" => result.free = bytes,
                "Cached" => cached = bytes,
                "Shmem" => anonymous_files = bytes,
                "Buffers" | "SReclaimable" => result.cache += bytes,
                "SUnreclaim" | "KernelStack" | "PageTables" | "SecPageTables" | "Percpu" => {
                    result.kernel += bytes
                }
                "Zswap" => result.compressed = bytes,
                _ => {}
            }
        }
        if result.total == 0 {
            return None;
        }
        // The kernel counts tmpfs inside Cached.
        result.shared = anonymous_files.min(cached);
        result.cache += cached - result.shared;
        // Counters are not read atomically. Clamp them so the parts never exceed the total.
        let mut left = result.total;
        for part in [
            &mut result.free,
            &mut result.cache,
            &mut result.shared,
            &mut result.kernel,
            &mut result.compressed,
        ] {
            *part = (*part).min(left);
            left -= *part;
        }
        result.apps = left;
        Some(result)
    }

    pub fn parts(&self) -> [u64; 6] {
        [
            self.apps,
            self.shared,
            self.kernel,
            self.compressed,
            self.cache,
            self.free,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_add_up_without_counting_shared_memory_twice() {
        let c = Composition::parse("MemTotal: 1000 kB\nMemFree: 100 kB\nBuffers: 50 kB\nCached: 400 kB\nSwapCached: 9 kB\nShmem: 150 kB\nSReclaimable: 30 kB\nSUnreclaim: 40 kB\nPageTables: 10 kB\nZswap: 20 kB\nHugePages_Total: 0").unwrap();
        assert_eq!(c.shared, 150 * 1024);
        assert_eq!(c.cache, 330 * 1024);
        assert_eq!(c.kernel, 50 * 1024);
        assert_eq!(c.apps, 350 * 1024);
        assert_eq!(c.parts().iter().sum::<u64>(), c.total);
    }

    #[test]
    fn inconsistent_counters_never_exceed_the_total() {
        let c = Composition::parse("MemTotal: 100 kB\nMemFree: 90 kB\nCached: 80 kB\nShmem: 95 kB")
            .unwrap();
        assert_eq!(c.parts().iter().sum::<u64>(), c.total);
        assert_eq!(Composition::parse("MemFree: 4 kB"), None);
    }

    #[test]
    fn this_machine_is_covered() {
        let c = Composition::read().unwrap();
        assert_eq!(c.parts().iter().sum::<u64>(), c.total);
        assert!(c.apps > 0);
    }
}
