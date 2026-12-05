//! SYSTIMER Unit 0 routed to non-vectored CLIC inputs on ESP32-P4 HP cores.

use core::sync::atomic::{AtomicU32, Ordering};

use mmio_api::MmioRaw;

use crate::{Peripherals, counter, regs};

const NO_DEFERRED_ALARM: u32 = u32::MAX;

static HALF_EPOCH: AtomicU32 = AtomicU32::new(0);
// Target 0 retains the low 52 bits in hardware while disabled.
static DEFERRED_EPOCH: AtomicU32 = AtomicU32::new(NO_DEFERRED_ALARM);

/// External CLIC input routed to SYSTIMER Target 0 (Core 0 oneshot alarm).
pub const VECTOR: usize = 17;
/// Private hart-zero CLIC input for 52-bit counter epoch maintenance (SYSTIMER Target 1).
pub const CHECKPOINT_VECTOR: usize = 18;

impl Peripherals {
    /// Enables the SYSTIMER clock, starts Unit 0, and routes Target 0 (masked)
    /// and Target 1 (enabled checkpoint) to Core 0's CLIC.
    pub fn enable_timer(&self) {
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
        // Configure Target 0 and Target 1 for one-shot mode (period_mode = 0, unit 0).
        timer.write(regs::SYSTIMER_TARGET0_CONF_OFFSET, 0u32);
        timer.write(regs::SYSTIMER_TARGET1_CONF_OFFSET, 0u32);
        timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 3u32);
        timer.write(regs::SYSTIMER_INT_ENA_OFFSET, 3u32);

        let now = self.ticks();
        HALF_EPOCH.store((now / counter::HALF) as u32, Ordering::Release);
        rearm_checkpoint(&timer, now);

        // Route SYSTIMER Target 0 and Target 1 through Core 0 Interrupt Matrix.
        self.route_intmtx(0, regs::INTMTX_SRC_SYSTIMER_TARGET0, VECTOR);
        self.route_intmtx(0, regs::INTMTX_SRC_SYSTIMER_TARGET1, CHECKPOINT_VECTOR);

        // SAFETY: Called during single-core early init with local IRQs masked.
        unsafe { self.init_local_clic() };
        self.configure_local_clic_level(VECTOR, false);
        self.configure_local_clic_level(CHECKPOINT_VECTOR, true);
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

    /// Advances the software epoch independently of Target 0's IRQ mask.
    pub fn handle_timer_checkpoint(&self) {
        riscv::interrupt::machine::free(|| {
            let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
            let now = self.ticks();
            HALF_EPOCH.store((now / counter::HALF) as u32, Ordering::Release);
            rearm_checkpoint(&timer, now);
            let epoch = DEFERRED_EPOCH.load(Ordering::Relaxed);
            if epoch != NO_DEFERRED_ALARM {
                let low = (u64::from(timer.read::<u32>(regs::SYSTIMER_TARGET0_HI_OFFSET)) << 32)
                    | u64::from(timer.read::<u32>(regs::SYSTIMER_TARGET0_LO_OFFSET));
                program_event(&timer, now, (u64::from(epoch) << 52) | low);
            }
        });
    }

    /// Programs an absolute one-shot deadline in the 16 MHz SYSTIMER tick domain.
    pub fn set_next_event_at_ticks(&self, deadline: u64) {
        riscv::interrupt::machine::free(|| {
            let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
            program_event(&timer, self.ticks(), deadline);
        });
    }

    /// Disarms the scheduler comparator while keeping the epoch alarm active.
    pub fn cancel_oneshot(&self) {
        riscv::interrupt::machine::free(|| {
            let timer = self.window(regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE);
            let conf = timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET);
            timer.write(
                regs::SYSTIMER_CONF_OFFSET,
                (conf & !regs::SYSTIMER_TARGET0_WORK_EN)
                    | regs::SYSTIMER_UNIT0_WORK_EN
                    | regs::SYSTIMER_TARGET1_WORK_EN,
            );
            timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 1u32);
            DEFERRED_EPOCH.store(NO_DEFERRED_ALARM, Ordering::Relaxed);
        });
    }

    /// Masks or unmasks the scheduler timer CLIC input without stopping the counter.
    pub fn set_irq_enabled(&self, enabled: bool) {
        self.set_local_clic_enable(VECTOR, enabled);
    }
}

fn snapshot(timer: &MmioRaw) -> u64 {
    timer.write(regs::SYSTIMER_UNIT0_OP_OFFSET, regs::SYSTIMER_UNIT0_UPDATE);
    while timer.read::<u32>(regs::SYSTIMER_UNIT0_OP_OFFSET) & regs::SYSTIMER_UNIT0_VALUE_VALID == 0
    {
        core::hint::spin_loop();
    }

    // Recheck the low word around the high-word read in case another reader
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
fn rearm_checkpoint(timer: &MmioRaw, now: u64) {
    let conf = timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET);
    timer.write(
        regs::SYSTIMER_CONF_OFFSET,
        conf & !regs::SYSTIMER_TARGET1_WORK_EN,
    );
    timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 2u32);
    let next = now.wrapping_add(counter::HALF / 2) & counter::MASK;
    timer.write(regs::SYSTIMER_TARGET1_HI_OFFSET, (next >> 32) as u32);
    timer.write(regs::SYSTIMER_TARGET1_LO_OFFSET, next as u32);
    timer.write(regs::SYSTIMER_COMP1_LOAD_OFFSET, 1u32);
    timer.write(
        regs::SYSTIMER_CONF_OFFSET,
        conf | regs::SYSTIMER_TARGET1_WORK_EN,
    );
}

// Target 0 registers and DEFERRED_EPOCH belong to hart zero with IRQs masked.
fn program_event(timer: &MmioRaw, now: u64, deadline: u64) {
    let (raw, arm) = counter::target(now, deadline);
    let base_conf = (timer.read::<u32>(regs::SYSTIMER_CONF_OFFSET)
        & !regs::SYSTIMER_TARGET0_WORK_EN)
        | regs::SYSTIMER_UNIT0_WORK_EN
        | regs::SYSTIMER_TARGET1_WORK_EN;
    timer.write(regs::SYSTIMER_CONF_OFFSET, base_conf);
    timer.write(regs::SYSTIMER_INT_CLR_OFFSET, 1u32);
    timer.write(regs::SYSTIMER_TARGET0_HI_OFFSET, (raw >> 32) as u32);
    timer.write(regs::SYSTIMER_TARGET0_LO_OFFSET, raw as u32);
    timer.write(regs::SYSTIMER_COMP0_LOAD_OFFSET, 1u32);
    if arm {
        DEFERRED_EPOCH.store(NO_DEFERRED_ALARM, Ordering::Relaxed);
        timer.write(
            regs::SYSTIMER_CONF_OFFSET,
            base_conf | regs::SYSTIMER_TARGET0_WORK_EN,
        );
    } else {
        DEFERRED_EPOCH.store((deadline / counter::MODULUS) as u32, Ordering::Relaxed);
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
