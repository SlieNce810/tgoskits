//! ESP32-P4 HP-core branch predictor, PMA region protection, and ASSIST_DEBUG
//! hardware stack guard (`hw_ver3`).

use crate::{Peripherals, regs};

/// Custom ESP32-P4 `MHCR` CSR bits: return stack, branch fold, and BTB.
pub const MHCR_BRANCH_PREDICTOR_MASK: u32 = 0x1030;

/// PMA configuration flags (ESP32-P4 custom CSRs `0xBC0..0xBCF`).
pub const PMA_EN: u32 = 1 << 0;
pub const PMA_X: u32 = 1 << 2;
pub const PMA_W: u32 = 1 << 3;
pub const PMA_R: u32 = 1 << 4;
pub const PMA_L: u32 = 1 << 29;
pub const PMA_TOR: u32 = 0x4000_0000;
pub const PMA_NAPOT: u32 = 0xC000_0000;

pub const PMA_NONE: u32 = PMA_L | PMA_EN;
pub const PMA_RWX: u32 = PMA_L | PMA_EN | PMA_R | PMA_W | PMA_X;

/// Encodes a TOR boundary address for ESP32-P4 `pmaaddr` CSRs (`addr >> 2`).
pub const fn pma_tor_addr(addr: u32) -> u32 {
    addr >> 2
}

/// Encodes a NAPOT base + power-of-two size for ESP32-P4 `pmaaddr` CSRs.
pub const fn pma_napot_addr(base: u32, size: u32) -> u32 {
    debug_assert!(size.is_power_of_two() && size >= 8);
    debug_assert!(base.is_multiple_of(size));
    (base | ((size >> 1) - 1)) >> 2
}

/// Enables the ESP32-P4 HP-core branch predictor (`MHCR` CSR `0x7C1 |= 0x1030`).
///
/// Must be called on every HP core during early boot.
#[cfg(target_arch = "riscv32")]
pub fn enable_branch_predictor() {
    // SAFETY: `MHCR` (0x7C1) is an M-mode ESP32-P4 HP-core control CSR.
    unsafe {
        core::arch::asm!(
            "csrs 0x7c1, {mask}",
            mask = in(reg) MHCR_BRANCH_PREDICTOR_MASK,
            options(nomem, nostack, preserves_flags),
        );
    }
}

/// Configures all 16 ESP32-P4 PMA entries to match ESP-IDF's invalid-region
/// protection and cacheability map.
///
/// - `0x4000_0000..0x5000_0000` (Flash, PSRAM, HP ROM, HP L2MEM) is cacheable RWX.
/// - `0x5000_0000..0x8FFC_0000` (HP/LP peripherals and hardware non-cacheable
///   aliases `0x8800_0000`/`0x8FF0_0000`) remains uncached.
/// - Unused address holes and `0x8FFC_0000..0xFFFF_FFFF` are blocked.
#[cfg(target_arch = "riscv32")]
pub fn configure_pma_invalid_regions() {
    macro_rules! pma_set {
        ($cfg_csr:literal, $addr_csr:literal, $addr:expr, $cfg:expr) => {
            // SAFETY: Programming M-mode ESP32-P4 PMA CSRs during early boot
            // with the verified ESP-IDF memory map before external DMA/PSRAM use.
            unsafe {
                let addr_val: u32 = $addr;
                let cfg_val: u32 = $cfg;
                core::arch::asm!(
                    concat!("csrw ", $cfg_csr, ", zero"),
                    concat!("csrw ", $addr_csr, ", {addr}"),
                    concat!("csrw ", $cfg_csr, ", {cfg}"),
                    addr = in(reg) addr_val,
                    cfg = in(reg) cfg_val,
                    options(nomem, nostack, preserves_flags),
                );
            }
        };
    }

    // 0: Gap [0x0000_0000, 0x2000_0000)
    pma_set!(
        0xbc0,
        0xbd0,
        pma_napot_addr(0x0000_0000, 0x2000_0000),
        PMA_NAPOT | PMA_NONE
    );
    // 1..2: Gap [0x3000_0000, 0x3010_0000) between CPU subsystem & HP TCM
    pma_set!(0xbc1, 0xbd1, pma_tor_addr(0x3000_0000), PMA_NONE);
    pma_set!(0xbc2, 0xbd2, pma_tor_addr(0x3010_0000), PMA_TOR | PMA_NONE);
    // 3..4: Gap [0x3010_2000, 0x3FF0_0000) between HP TCM & CPU peripherals
    pma_set!(0xbc3, 0xbd3, pma_tor_addr(0x3010_2000), PMA_NONE);
    pma_set!(0xbc4, 0xbd4, pma_tor_addr(0x3FF0_0000), PMA_TOR | PMA_NONE);
    // 5..6: Gap [0x3FF2_0000, 0x4000_0000) between CPU peripherals & Flash XIP
    pma_set!(0xbc5, 0xbd5, pma_tor_addr(0x3FF2_0000), PMA_NONE);
    pma_set!(0xbc6, 0xbd6, pma_tor_addr(0x4000_0000), PMA_TOR | PMA_NONE);
    // 7: Gap [0x4400_0000, 0x4800_0000) between Flash XIP & PSRAM XIP
    pma_set!(
        0xbc7,
        0xbd7,
        pma_napot_addr(0x4400_0000, 0x0400_0000),
        PMA_NAPOT | PMA_NONE
    );
    // 8..9: Gap [0x4C00_0000, 0x4FC0_0000) between PSRAM XIP & HP ROM
    pma_set!(0xbc8, 0xbd8, pma_tor_addr(0x4C00_0000), PMA_NONE);
    pma_set!(0xbc9, 0xbd9, pma_tor_addr(0x4FC0_0000), PMA_TOR | PMA_NONE);
    // 10..11: Gap [0x4FC2_0000, 0x4FF0_0000) between HP ROM & HP L2MEM
    pma_set!(0xbca, 0xbda, pma_tor_addr(0x4FC2_0000), PMA_NONE);
    pma_set!(0xbcb, 0xbdb, pma_tor_addr(0x4FF0_0000), PMA_TOR | PMA_NONE);
    // 12: Gap [0x4FFC_0000, 0x5000_0000) between HP L2MEM & HP peripherals
    pma_set!(
        0xbcc,
        0xbdc,
        pma_napot_addr(0x4FFC_0000, 0x0004_0000),
        PMA_NAPOT | PMA_NONE
    );
    // 13: Cacheable RWX whitelist [0x4000_0000, 0x5000_0000)
    pma_set!(
        0xbcd,
        0xbdd,
        pma_napot_addr(0x4000_0000, 0x1000_0000),
        PMA_NAPOT | PMA_RWX
    );
    // 14..15: Block [0x8FFC_0000, 0xFFFF_FFFF] while leaving [0x5000_0000, 0x8FFC_0000) uncached
    pma_set!(
        0xbce,
        0xbde,
        pma_tor_addr(regs::HP_SRAM_UNCACHED_END as u32),
        PMA_NONE
    );
    pma_set!(0xbcf, 0xbdf, pma_tor_addr(u32::MAX), PMA_TOR | PMA_NONE);
}

const fn core_offset(core_id: usize, reg_offset: usize) -> usize {
    core_id * regs::ASSIST_DEBUG_CORE_STRIDE + reg_offset
}

impl Peripherals {
    /// Arms the `ASSIST_DEBUG` hardware stack-pointer range monitor for `core_id` (`0` or `1`).
    ///
    /// When `enable_irq` is true, `INTR_RLS` is also asserted so an out-of-range
    /// stack pointer raises `INTMTX_SRC_ASSIST_DEBUG` (source 127).
    pub fn enable_stack_guard(
        &self,
        core_id: usize,
        sp_min: usize,
        sp_max: usize,
        enable_irq: bool,
    ) {
        assert!(core_id < 2, "ESP32-P4 only has HP cores 0 and 1");
        assert!(sp_min < sp_max, "stack guard requires sp_min < sp_max");

        let dbg = self.window(regs::ASSIST_DEBUG_BASE, regs::ASSIST_DEBUG_SIZE);

        // Disable monitoring and IRQ before reprogramming bounds.
        let ena = dbg.read::<u32>(core_offset(core_id, regs::ASSIST_DEBUG_INTR_ENA_OFFSET))
            & !regs::ASSIST_DEBUG_SP_SPILL_BOTH;
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_ENA_OFFSET),
            ena,
        );

        let rls = dbg.read::<u32>(core_offset(core_id, regs::ASSIST_DEBUG_INTR_RLS_OFFSET))
            & !regs::ASSIST_DEBUG_SP_SPILL_BOTH;
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_RLS_OFFSET),
            rls,
        );

        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_SP_MIN_OFFSET),
            sp_min as u32,
        );
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_SP_MAX_OFFSET),
            sp_max as u32,
        );
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_RCD_EN_OFFSET),
            regs::ASSIST_DEBUG_RCD_RECORDEN | regs::ASSIST_DEBUG_RCD_PDEBUGEN,
        );
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_CLR_OFFSET),
            regs::ASSIST_DEBUG_SP_SPILL_BOTH,
        );
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_ENA_OFFSET),
            ena | regs::ASSIST_DEBUG_SP_SPILL_BOTH,
        );
        if enable_irq {
            dbg.write(
                core_offset(core_id, regs::ASSIST_DEBUG_INTR_RLS_OFFSET),
                rls | regs::ASSIST_DEBUG_SP_SPILL_BOTH,
            );
        }
    }

    /// Disables the `ASSIST_DEBUG` hardware stack monitor for `core_id`.
    pub fn disable_stack_guard(&self, core_id: usize) {
        assert!(core_id < 2, "ESP32-P4 only has HP cores 0 and 1");
        let dbg = self.window(regs::ASSIST_DEBUG_BASE, regs::ASSIST_DEBUG_SIZE);
        let ena = dbg.read::<u32>(core_offset(core_id, regs::ASSIST_DEBUG_INTR_ENA_OFFSET))
            & !regs::ASSIST_DEBUG_SP_SPILL_BOTH;
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_ENA_OFFSET),
            ena,
        );
        let rls = dbg.read::<u32>(core_offset(core_id, regs::ASSIST_DEBUG_INTR_RLS_OFFSET))
            & !regs::ASSIST_DEBUG_SP_SPILL_BOTH;
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_RLS_OFFSET),
            rls,
        );
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_CLR_OFFSET),
            regs::ASSIST_DEBUG_SP_SPILL_BOTH,
        );
    }

    /// Returns the raw `ASSIST_DEBUG` stack-spill status bits (`SP_SPILL_MIN | SP_SPILL_MAX`).
    pub fn stack_guard_raw_status(&self, core_id: usize) -> u32 {
        assert!(core_id < 2, "ESP32-P4 only has HP cores 0 and 1");
        let dbg = self.window(regs::ASSIST_DEBUG_BASE, regs::ASSIST_DEBUG_SIZE);
        dbg.read::<u32>(core_offset(core_id, regs::ASSIST_DEBUG_INTR_RAW_OFFSET))
            & regs::ASSIST_DEBUG_SP_SPILL_BOTH
    }

    /// Returns the captured offending PC from `ASSIST_DEBUG_CORE_n_SP_PC_REG`.
    pub fn stack_guard_pc(&self, core_id: usize) -> u32 {
        assert!(core_id < 2, "ESP32-P4 only has HP cores 0 and 1");
        let dbg = self.window(regs::ASSIST_DEBUG_BASE, regs::ASSIST_DEBUG_SIZE);
        dbg.read::<u32>(core_offset(core_id, regs::ASSIST_DEBUG_SP_PC_OFFSET))
    }

    /// Clears latched `ASSIST_DEBUG` stack-spill flags for `core_id`.
    pub fn clear_stack_guard_irq(&self, core_id: usize) {
        assert!(core_id < 2, "ESP32-P4 only has HP cores 0 and 1");
        let dbg = self.window(regs::ASSIST_DEBUG_BASE, regs::ASSIST_DEBUG_SIZE);
        dbg.write(
            core_offset(core_id, regs::ASSIST_DEBUG_INTR_CLR_OFFSET),
            regs::ASSIST_DEBUG_SP_SPILL_BOTH,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_pma_napot_and_tor_matching_esp_idf() {
        assert_eq!(pma_napot_addr(0x0000_0000, 0x2000_0000), 0x03ff_ffff);
        assert_eq!(pma_napot_addr(0x4000_0000, 0x1000_0000), 0x11ff_ffff);
        assert_eq!(pma_napot_addr(0x4400_0000, 0x0400_0000), 0x117f_ffff);
        assert_eq!(pma_napot_addr(0x4FFC_0000, 0x0004_0000), 0x13ff_7fff);
        assert_eq!(pma_tor_addr(0x8FFC_0000), 0x23ff_0000);
    }

    #[test]
    fn assist_debug_core_offsets_match_hw_ver3() {
        assert_eq!(core_offset(0, regs::ASSIST_DEBUG_SP_MIN_OFFSET), 0x38);
        assert_eq!(core_offset(0, regs::ASSIST_DEBUG_SP_PC_OFFSET), 0x40);
        assert_eq!(core_offset(1, regs::ASSIST_DEBUG_INTR_ENA_OFFSET), 0x80);
        assert_eq!(core_offset(1, regs::ASSIST_DEBUG_SP_MIN_OFFSET), 0xb8);
        assert_eq!(core_offset(1, regs::ASSIST_DEBUG_SP_PC_OFFSET), 0xc0);
    }
}
