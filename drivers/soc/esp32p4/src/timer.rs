//! SYSTIMER Unit 0 routed to per-core non-vectored CLIC inputs on ESP32-P4 HP cores.
//!
//! Hardware comparator allocation:
//! - Target 0: HP Core 0 scheduler oneshot (`INTMTX` 53 -> Core 0 CLIC vector 17)
//! - Target 1: 52-bit counter epoch checkpoint (`INTMTX` 54 -> Core 0 CLIC vector 18)
//! - Target 2: HP Core 1 scheduler oneshot (`INTMTX` 55 -> Core 1 CLIC vector 17)

use core::sync::atomic::{AtomicU32, Ordering};

use mmio_api::MmioRaw;

use crate::{Peripherals, counter, lock::IrqSpinLock, regs, smp};

const NO_DEFERRED_ALARM: u32 = u32::MAX;

static SYSTIMER_LOCK: IrqSpinLock = IrqSpinLock::new();
static HALF_EPOCH: AtomicU32 = AtomicU32::new(0);
// Target 0 (Core 0) and Target 2 (Core 1) retain low 52 bits in hardware while disabled.
static DEFERRED_EPOCH: [AtomicU32; 2] = [
    AtomicU32::new(NO_DEFERRED_ALARM),
    AtomicU32::new(NO_DEFERRED_ALARM),
];

/// External CLIC input routed to the current core's SYSTIMER scheduler comparator.
pub const VECTOR: usize = 17;
/// Private hart-zero CLIC input for 52-bit counter epoch maintenance (SYSTIMER Target 1).
pub const CHECKPOINT_VECTOR: usize = 18;

impl Peripherals {
    /// Initializes SYSTIMER and local CLIC routing for the calling HP core (`0` or `1`).
    pub fn enable_timer(&self) {
        let core_id = smp::current_core_id();
        if core_id == 0 {
            self.enable_timer_core0();
        } else {
            self.enable_timer_core1();
        }
    }

    fn enable_timer_core0(&self) {
        let _guard = SYSTIMER_LOCK.lock();

        // Ensure SYSTIMER APB clock and XTAL-derived 16 MHz counter clock are enabled.
        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let clk2 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL2_OFFSET);
        clkrst.write(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL2_OFFSET,
            clk2 | regs::HP_SYS_CLKRST_SYSTIMER_APB_CLK_EN,
        );
        let peri21 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL21_OFFSET);
        clkrst.write(
            regs::HP_SYS_CLKRST_PERI_CLK_CTRL21_OFFSET,
            (peri21 & !regs::HP_SYS_CLKRST_SYSTIMER_CLK_SRC_SEL)
                | regs::HP_SYS_CLKRST_SYSTIMER_CLK_EN,
        );

        let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
        timer.write(regs::SYSTIMER_CONF_OFFSET, regs::SYSTIMER_UNIT0_WORK_EN);
        timer.write(regs::SYSTIMER_TARGET0_CONF_OFFSET, 0u32);
        timer.write(regs::SYSTIMER_TARGET1_CONF_OFFSET, 0u32);
        timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 0x7u32);
        timer.write(regs::SYSTIMER_INT_ENA_OFFSET, 0x3u32);

        let now = snapshot(&timer);
        HALF_EPOCH.store((now / counter::HALF) as u32, Ordering::Release);
        rearm_checkpoint(&timer, now);

        self.route_intmtx(0, regs::INTMTX_SRC_SYSTIMER_TARGET0, VECTOR);
        self.route_intmtx(0, regs::INTMTX_SRC_SYSTIMER_TARGET1, CHECKPOINT_VECTOR);

        // SAFETY: Called during Core 0 early init with local IRQs masked.
        unsafe { self.init_local_clic() };
        self.configure_local_clic_level(VECTOR, false);
        self.configure_local_clic_level(CHECKPOINT_VECTOR, true);
        self.init_local_ipi(0);
    }

    fn enable_timer_core1(&self) {
        {
            let _guard = SYSTIMER_LOCK.lock();
            let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
            let conf = timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET);
            timer.write(
                regs::SYSTIMER_CONF_OFFSET,
                (conf & !regs::SYSTIMER_TARGET2_WORK_EN) | regs::SYSTIMER_UNIT0_WORK_EN,
            );
            timer.write(regs::SYSTIMER_TARGET2_CONF_OFFSET, 0u32);
            timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 1u32 << 2);
            let ena = timer.read::<u32>(regs::SYSTIMER_INT_ENA_OFFSET);
            timer.write(regs::SYSTIMER_INT_ENA_OFFSET, ena | (1u32 << 2));
        }

        self.route_intmtx(1, regs::INTMTX_SRC_SYSTIMER_TARGET2, VECTOR);
        // SAFETY: Called during Core 1 early init with local IRQs masked.
        unsafe { self.init_local_clic() };
        self.configure_local_clic_level(VECTOR, false);
        self.init_local_ipi(1);
    }

    /// Takes an atomic snapshot of the 64-bit extended SYSTIMER counter.
    pub fn ticks(&self) -> u64 {
        let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
        loop {
            let epoch = HALF_EPOCH.load(Ordering::Acquire);
            let raw = snapshot(&timer);
            if HALF_EPOCH.load(Ordering::Acquire) == epoch {
                return counter::extend(epoch, raw);
            }
        }
    }

    /// Advances the software epoch independently of scheduler comparator masks.
    pub fn handle_timer_checkpoint(&self) {
        let _guard = SYSTIMER_LOCK.lock();
        let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
        let now = counter::extend(HALF_EPOCH.load(Ordering::Acquire), snapshot(&timer));
        HALF_EPOCH.store((now / counter::HALF) as u32, Ordering::Release);
        rearm_checkpoint(&timer, now);

        for (core_id, deferred) in DEFERRED_EPOCH.iter().enumerate() {
            let epoch = deferred.load(Ordering::Relaxed);
            if epoch != NO_DEFERRED_ALARM {
                let (hi_off, lo_off) = target_hi_lo_offsets(core_id);
                let low = (u64::from(timer.read::<u32>(hi_off)) << 32)
                    | u64::from(timer.read::<u32>(lo_off));
                program_event(&timer, core_id, now, (u64::from(epoch) << 52) | low);
            }
        }
    }

    /// Programs an absolute one-shot deadline on the calling core's comparator.
    pub fn set_next_event_at_ticks(&self, deadline: u64) {
        let core_id = smp::current_core_id();
        let _guard = SYSTIMER_LOCK.lock();
        let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
        let now = counter::extend(HALF_EPOCH.load(Ordering::Acquire), snapshot(&timer));
        program_event(&timer, core_id, now, deadline);
    }

    /// Disarms the calling core's scheduler comparator without affecting other targets.
    pub fn cancel_oneshot(&self) {
        let core_id = smp::current_core_id();
        let _guard = SYSTIMER_LOCK.lock();
        let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
        let (work_bit, int_bit) = target_bits(core_id);
        let conf = timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET);
        timer.write(
            regs::SYSTIMER_CONF_OFFSET,
            (conf & !work_bit) | regs::SYSTIMER_UNIT0_WORK_EN,
        );
        timer.write(regs::SYSTIMER_INT_CLR_OFFSET, int_bit);
        DEFERRED_EPOCH[core_id].store(NO_DEFERRED_ALARM, Ordering::Relaxed);
    }

    /// Masks or unmasks the calling core's scheduler timer CLIC input.
    pub fn set_irq_enabled(&self, enabled: bool) {
        self.set_local_clic_enable(VECTOR, enabled);
    }
}

#[inline]
const fn target_bits(core_id: usize) -> (u32, u32) {
    if core_id == 0 {
        (regs::SYSTIMER_TARGET0_WORK_EN, 1u32 << 0)
    } else {
        (regs::SYSTIMER_TARGET2_WORK_EN, 1u32 << 2)
    }
}

#[inline]
const fn target_hi_lo_offsets(core_id: usize) -> (usize, usize) {
    if core_id == 0 {
        (
            regs::SYSTIMER_TARGET0_HI_OFFSET,
            regs::SYSTIMER_TARGET0_LO_OFFSET,
        )
    } else {
        (
            regs::SYSTIMER_TARGET2_HI_OFFSET,
            regs::SYSTIMER_TARGET2_LO_OFFSET,
        )
    }
}

#[inline]
const fn target_load_offset(core_id: usize) -> usize {
    if core_id == 0 {
        regs::SYSTIMER_COMP0_LOAD_OFFSET
    } else {
        regs::SYSTIMER_COMP2_LOAD_OFFSET
    }
}

fn snapshot(timer: &MmioRaw) -> u64 {
    timer.write(regs::SYSTIMER_UNIT0_OP_OFFSET, regs::SYSTIMER_UNIT0_UPDATE);
    while timer.read::<u32>(regs::SYSTIMER_UNIT0_OP_OFFSET) & regs::SYSTIMER_UNIT0_VALUE_VALID == 0
    {
        core::hint::spin_loop();
    }

    // Recheck the low word around the high-word read in case another core
    // triggers a concurrent latch update.
    let mut low = timer.read::<u32>(regs::SYSTIMER_UNIT0_VALUE_LO_OFFSET);
    loop {
        let high = timer.read::<u32>(regs::SYSTIMER_UNIT0_VALUE_HI_OFFSET);
        let next_low = timer.read::<u32>(regs::SYSTIMER_UNIT0_VALUE_LO_OFFSET);
        if low == next_low {
            return (u64::from(high) << 32) | u64::from(low);
        }
        low = next_low;
    }
}

// Target 1 wakes hart zero every quarter revolution of the 52-bit counter.
// Caller must hold `SYSTIMER_LOCK`.
fn rearm_checkpoint(timer: &MmioRaw, now: u64) {
    let conf = timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET);
    timer.write(
        regs::SYSTIMER_CONF_OFFSET,
        conf & !regs::SYSTIMER_TARGET1_WORK_EN,
    );
    timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 1u32 << 1);
    let next = now.wrapping_add(counter::HALF / 2) & counter::MASK;
    timer.write(regs::SYSTIMER_TARGET1_HI_OFFSET, (next >> 32) as u32);
    timer.write(regs::SYSTIMER_TARGET1_LO_OFFSET, next as u32);
    timer.write(regs::SYSTIMER_COMP1_LOAD_OFFSET, 1u32);
    timer.write(
        regs::SYSTIMER_CONF_OFFSET,
        conf | regs::SYSTIMER_TARGET1_WORK_EN,
    );
}

// Caller must hold `SYSTIMER_LOCK`.
fn program_event(timer: &MmioRaw, core_id: usize, now: u64, deadline: u64) {
    let (raw, arm) = counter::target(now, deadline);
    let (work_bit, int_bit) = target_bits(core_id);
    let (hi_off, lo_off) = target_hi_lo_offsets(core_id);
    let load_off = target_load_offset(core_id);

    let base_conf =
        (timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET) & !work_bit) | regs::SYSTIMER_UNIT0_WORK_EN;
    timer.write(regs::SYSTIMER_CONF_OFFSET, base_conf);
    timer.write(regs::SYSTIMER_INT_CLR_OFFSET, int_bit);
    timer.write(hi_off, (raw >> 32) as u32);
    timer.write(lo_off, raw as u32);
    timer.write(load_off, 1u32);
    if arm {
        DEFERRED_EPOCH[core_id].store(NO_DEFERRED_ALARM, Ordering::Relaxed);
        timer.write(regs::SYSTIMER_CONF_OFFSET, base_conf | work_bit);
    } else {
        DEFERRED_EPOCH[core_id].store((deadline / counter::MODULUS) as u32, Ordering::Relaxed);
    }
}

/// Fixed SYSTIMER Unit 0 frequency in Hz (40 MHz XTAL divided by 2.5).
pub const fn freq() -> usize {
    16_000_000
}

/// Converts 16 MHz ticks to whole nanoseconds, saturating on overflow.
pub const fn ticks_to_nanos(ticks: u64) -> u64 {
    // Two ticks are exactly 125 ns. Divide first to preserve the full u64 range.
    const TWO_TICKS_NS: u64 = 2_000_000_000 / freq() as u64;
    (ticks / 2)
        .saturating_mul(TWO_TICKS_NS)
        .saturating_add((ticks % 2) * (TWO_TICKS_NS / 2))
}
