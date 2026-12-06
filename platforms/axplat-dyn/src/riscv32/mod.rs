//! Machine-mode adapters for single-core and dual-core ESP-IDF RV32 boards.

mod irq;
mod mem;

use core::{num::NonZeroU32, ptr::NonNull};

use ax_plat::console::{
    ConsoleDeviceIdError, ConsoleDeviceIdResult, ConsoleHandoffError, ConsoleHandoffResult,
    ConsoleIrqEvent,
};

const MAX_CPUS: usize = if cfg!(feature = "smp") { 2 } else { 1 };

unsafe extern "C" {
    static mut __percpu_base: u8;
    static __percpu_stride_end: u8;
    #[cfg(feature = "smp")]
    fn _start_secondary();
}

struct Machine;

#[ax_plat::impl_plat_interface]
impl ax_plat::console::ConsoleIf for Machine {
    fn write_bytes(bytes: &[u8]) {
        somehal::console::write_bytes(bytes);
    }

    fn read_bytes(bytes: &mut [u8]) -> usize {
        somehal::console::read_bytes(bytes)
    }

    fn device_id() -> ConsoleDeviceIdResult {
        Err(ConsoleDeviceIdError::NotSpecified)
    }

    fn begin_runtime_handoff() -> ConsoleHandoffResult {
        Err(ConsoleHandoffError::InvalidState)
    }

    fn commit_runtime_handoff() -> ConsoleHandoffResult {
        Err(ConsoleHandoffError::InvalidState)
    }

    fn rollback_runtime_handoff() -> ConsoleHandoffResult {
        Err(ConsoleHandoffError::InvalidState)
    }

    fn fail_runtime_handoff_closed() {}

    fn irq_num() -> Option<ax_plat::irq::IrqId> {
        Some(irq::UART0)
    }

    fn set_input_irq_enabled(enabled: bool) {
        somehal::console::set_input_irq_enabled(enabled);
    }

    fn handle_irq() -> ConsoleIrqEvent {
        let status = somehal::console::handle_irq();
        let mut events = ConsoleIrqEvent::empty();
        if (status & somehal::console::UART_RXFIFO_FULL_INT) != 0 {
            events |= ConsoleIrqEvent::RX_READY;
        }
        if (status & somehal::console::UART_RXFIFO_OVF_INT) != 0 {
            events |= ConsoleIrqEvent::OVERRUN;
        }
        if (status & (somehal::console::UART_PARITY_ERR_INT | somehal::console::UART_FRM_ERR_INT))
            != 0
        {
            events |= ConsoleIrqEvent::RX_ERROR;
        }
        events
    }
}

#[unsafe(no_mangle)]
extern "C" fn __someboot_main() -> ! {
    // Disarm boot-active watchdogs before any lengthy runtime initialization.
    somehal::arch::early_disable_watchdogs();
    // Enable branch prediction, PMA memory map protection, and 400 MHz CPLL clock.
    somehal::arch::early_cpu_and_clock_init();

    let base = &raw mut __percpu_base;
    let stride = (&raw const __percpu_stride_end).addr() - base.addr();
    let count = NonZeroU32::new(MAX_CPUS as u32).unwrap();
    let region = ax_percpu::PerCpuRegion::new(NonNull::new(base).unwrap(), stride, count);
    // SAFETY: The linker reserves `MAX_CPUS` distinct aligned writable areas.
    unsafe { ax_percpu::initialize_layout(region) }.expect("initialize per-CPU layout");
    // SAFETY: Only hart 0 reaches this entry, with interrupts masked.
    unsafe { crate::bind_boot_cpu(cpu_local::CpuIndex::from_u32(0).unwrap()) }
        .expect("bind primary CPU area");
    // SAFETY: The primary hart owns the boot console and its reserved hardware.
    unsafe { somehal::console::init() };
    ax_cpu::boot::init_clic_trap();
    somehal::arch::early_psram_init();
    ax_plat::call_main(0, 0)
}

#[unsafe(no_mangle)]
extern "C" fn __someboot_secondary_main() -> ! {
    #[cfg(feature = "smp")]
    {
        somehal::smp::clear_core1_boot_addr();
        somehal::arch::early_secondary_cpu_init();
        let cpu_id = somehal::smp::current_core_id();
        // SAFETY: Hart 1 runs offline with local interrupts masked; the primary
        // hart froze the per-CPU layout before releasing Core 1.
        unsafe { crate::bind_boot_cpu(cpu_local::CpuIndex::from_u32(cpu_id as u32).unwrap()) }
            .expect("bind secondary CPU area");
        ax_cpu::boot::init_clic_trap();
        ax_plat::call_secondary_main(cpu_id)
    }
    #[cfg(not(feature = "smp"))]
    {
        ax_cpu::interrupt::halt()
    }
}

#[ax_plat::impl_plat_interface]
impl ax_plat::platform::PlatformInfoIf for Machine {
    fn platform_name() -> &'static str {
        somehal::arch::model()
    }
}

#[ax_plat::impl_plat_interface]
impl ax_plat::cpu::CpuTopologyIf for Machine {
    fn resolve_cpu_index(id: usize) -> Option<usize> {
        (id < MAX_CPUS).then_some(id)
    }

    fn cpu_capacity(id: usize) -> Option<u16> {
        (id < MAX_CPUS).then_some(1024)
    }
}

#[ax_plat::impl_plat_interface]
impl ax_plat::power::PowerIf for Machine {
    #[cfg(feature = "smp")]
    fn cpu_boot(cpu_id: usize) {
        assert_eq!(cpu_id, 1, "ESP32-P4 only supports booting HP Core 1");
        let entry = _start_secondary as *const () as usize;
        somehal::smp::boot_core1(entry);
    }

    fn cpu_num() -> usize {
        MAX_CPUS
    }

    fn system_off() -> ! {
        somehal::console::finish();
        ax_cpu::interrupt::halt()
    }

    fn system_reset() -> ! {
        somehal::arch::reset()
    }
}
