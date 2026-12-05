//! ESP32-P4 SYSTIMER Unit 0 adapter for `axplat-dyn`.

pub use esp32p4_peripherals::timer::{CHECKPOINT_VECTOR, VECTOR, freq, ticks_to_nanos};

use super::SOC;

/// Counter stability classification matching `someboot::timer::CounterStability`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterStability {
    Stable,
    Unstable,
}

/// ESP32-P4 SYSTIMER runs from a fixed 40 MHz XTAL / 2.5 = 16 MHz domain.
pub const fn scheduler_clock_stability() -> CounterStability {
    CounterStability::Stable
}

pub fn enable() {
    SOC.enable_timer();
}

pub fn handle_checkpoint() {
    SOC.handle_timer_checkpoint();
}

pub fn ticks() -> u64 {
    SOC.ticks()
}

pub fn set_next_event_at_ticks(deadline: u64) {
    SOC.set_next_event_at_ticks(deadline);
}

pub use set_next_event_at_ticks as resume_oneshot_at_ticks;

pub const fn requires_irq_quiesce() -> bool {
    true
}

pub fn cancel_oneshot() {
    SOC.cancel_oneshot();
}

pub fn set_irq_enabled(enabled: bool) {
    SOC.set_irq_enabled(enabled);
}
