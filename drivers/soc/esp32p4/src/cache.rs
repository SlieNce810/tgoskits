//! ESP32-P4 L1 data cache and L2 unified cache range maintenance.
//!
//! Uses direct MMIO `CACHE_SYNC_*` registers (`0x3FF1_0000`) serialized by an
//! IRQ-safe spinlock so cache maintenance is dual-core safe and independent of
//! silicon-revision ROM function addresses.

use core::sync::atomic::{Ordering, fence};

use crate::{Peripherals, lock::IrqSpinLock, regs};

static CACHE_SYNC_LOCK: IrqSpinLock = IrqSpinLock::new();

#[derive(Clone, Copy)]
enum SyncOp {
    Clean,
    Invalidate,
    CleanInvalidate,
}

impl Peripherals {
    /// Writes back dirty cache lines covering `[addr, addr + size)` to memory.
    pub fn dcache_clean(&self, addr: usize, size: usize) {
        self.dcache_sync(addr, size, SyncOp::Clean);
    }

    /// Invalidates cache lines covering `[addr, addr + size)`.
    ///
    /// If either range boundary is not aligned to the 64-byte cache line size,
    /// the operation upgrades to writeback-invalidate so adjacent dirty bytes
    /// sharing a boundary line are never discarded.
    pub fn dcache_invalidate(&self, addr: usize, size: usize) {
        self.dcache_sync(addr, size, SyncOp::Invalidate);
    }

    /// Writes back and invalidates cache lines covering `[addr, addr + size)`.
    pub fn dcache_clean_invalidate(&self, addr: usize, size: usize) {
        self.dcache_sync(addr, size, SyncOp::CleanInvalidate);
    }

    fn dcache_sync(&self, addr: usize, size: usize, op: SyncOp) {
        if size == 0 {
            fence(Ordering::SeqCst);
            return;
        }
        let Some(end) = addr.checked_add(size) else {
            fence(Ordering::SeqCst);
            return;
        };

        let map = cache_map_for_range(addr, end);
        if map == 0 {
            fence(Ordering::SeqCst);
            return;
        }

        let line_mask = regs::CACHE_LINE_SIZE - 1;
        let aligned_start = addr & !line_mask;
        let aligned_end = end.saturating_add(line_mask) & !line_mask;
        let aligned_size = aligned_end.saturating_sub(aligned_start);
        if aligned_size == 0 {
            fence(Ordering::SeqCst);
            return;
        }

        let ctrl_bit = match op {
            SyncOp::Clean => regs::CACHE_WRITEBACK_ENA,
            SyncOp::CleanInvalidate => regs::CACHE_WRITEBACK_INVALIDATE_ENA,
            SyncOp::Invalidate => {
                if (addr & line_mask) != 0 || (end & line_mask) != 0 {
                    regs::CACHE_WRITEBACK_INVALIDATE_ENA
                } else {
                    regs::CACHE_INVALIDATE_ENA
                }
            }
        };

        fence(Ordering::SeqCst);
        let _guard = CACHE_SYNC_LOCK.lock();
        let cache = self.window(regs::CACHE_BASE, regs::CACHE_SIZE);

        while (cache.read::<u32>(regs::CACHE_SYNC_CTRL_OFFSET) & regs::CACHE_SYNC_DONE) == 0 {
            core::hint::spin_loop();
        }
        cache.write(regs::CACHE_SYNC_MAP_OFFSET, map);
        cache.write(regs::CACHE_SYNC_ADDR_OFFSET, aligned_start as u32);
        cache.write(regs::CACHE_SYNC_SIZE_OFFSET, aligned_size as u32);
        cache.write(regs::CACHE_SYNC_CTRL_OFFSET, ctrl_bit);
        while (cache.read::<u32>(regs::CACHE_SYNC_CTRL_OFFSET) & regs::CACHE_SYNC_DONE) == 0 {
            core::hint::spin_loop();
        }
        fence(Ordering::SeqCst);
    }
}

/// Selects the cache levels that may hold lines for `[start, end)`.
const fn cache_map_for_range(start: usize, end: usize) -> u32 {
    if start >= regs::PSRAM_CACHED_START && end <= regs::PSRAM_CACHED_END {
        regs::CACHE_MAP_L1_DCACHE | regs::CACHE_MAP_L2_CACHE
    } else if start >= regs::HP_SRAM_CACHED_START && end <= regs::HP_SRAM_CACHED_END {
        regs::CACHE_MAP_L1_DCACHE
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_map_selects_expected_levels_for_sram_psram_and_mmio() {
        assert_eq!(
            cache_map_for_range(0x4FF4_0000, 0x4FF4_1000),
            regs::CACHE_MAP_L1_DCACHE
        );
        assert_eq!(
            cache_map_for_range(0x4800_0000, 0x4801_0000),
            regs::CACHE_MAP_L1_DCACHE | regs::CACHE_MAP_L2_CACHE
        );
        assert_eq!(cache_map_for_range(0x500C_A000, 0x500C_A100), 0);
    }
}
