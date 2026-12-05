//! ESP32-P4 L1/L2 data cache maintenance adapter.

use super::SOC;

pub fn dcache_clean(addr: usize, size: usize) {
    SOC.dcache_clean(addr, size);
}

pub fn dcache_invalidate(addr: usize, size: usize) {
    SOC.dcache_invalidate(addr, size);
}

pub fn dcache_clean_invalidate(addr: usize, size: usize) {
    SOC.dcache_clean_invalidate(addr, size);
}
