#![no_std]

//! Static QEMU virt platform for the RV32 machine-mode bring-up path.
//!
//! The platform owns the minimal device set needed by the freestanding runtime
//! without firmware handoff or FDT parsing.

use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicU8, Ordering},
};

use ax_memory_addr::MemoryAddr;
use ax_plat::{
    console::{
        ConsoleDeviceIdError, ConsoleDeviceIdResult, ConsoleHandoffResult, ConsoleIf,
        ConsoleIrqEvent,
    },
    cpu::CpuTopologyIf,
    impl_plat_interface,
    init::InitIf,
    irq::{
        CPU_LOCAL_IRQ_DOMAIN, CpuId, HwIrq, IpiTarget, IrqAffinity, IrqError, IrqId, IrqIf,
        IrqOrigin, IrqSource, IrqTrigger, RISCV_PLIC_DOMAIN, TrapVector,
    },
    mem::{
        CpuSharedMemoryModel, DCacheOp, IomapAttrs, IomapDecision, IomapError, MemIf, PhysAddr,
        RawRange, StageOneTlbDomain, VirtAddr, VirtualAddressSpaceError, VirtualAddressSpaceLayout,
    },
    platform::PlatformInfoIf,
    power::PowerIf,
    time::{SchedulerClockStability, TimeIf},
};

mod boot;

const RAM_BASE: usize = 0x8000_0000;
const RAM_SIZE: usize = 128 * 1024 * 1024;
const RAM_END: usize = RAM_BASE + RAM_SIZE;

const UART_BASE: usize = 0x1000_0000;
const UART_SIZE: usize = 0x100;
const CLINT_BASE: usize = 0x0200_0000;
const CLINT_SIZE: usize = 0x1_0000;
const CLINT_MTIMECMP: usize = CLINT_BASE + 0x4000;
const CLINT_MTIME: usize = CLINT_BASE + 0xbff8;
const PLIC_BASE: usize = 0x0c00_0000;
const PLIC_SIZE: usize = 0x400_0000;
const PLIC_PRIORITY_BASE: usize = PLIC_BASE;
const PLIC_M_ENABLE: usize = PLIC_BASE + 0x2000;
const PLIC_M_THRESHOLD: usize = PLIC_BASE + 0x20_0000;
const PLIC_M_CLAIM: usize = PLIC_BASE + 0x20_0004;
const PLIC_MAX_SOURCE: u32 = 53;
const TEST_FINISHER: usize = 0x0010_0000;
const TEST_FINISHER_SIZE: usize = 0x1000;
const FINISHER_PASS: u32 = 0x5555;
const FINISHER_RESET: u32 = 0x7777;

const TIMER_HZ: u64 = 10_000_000;
const NANOS_PER_SEC: u128 = 1_000_000_000;

const RISCV_INTERRUPT_BIT: usize = 1usize << (usize::BITS - 1);
const RISCV_M_SOFT_CAUSE: usize = 3;
const RISCV_M_TIMER_CAUSE: usize = 7;
const RISCV_M_EXT_CAUSE: usize = 11;

const IPI_IRQ: IrqId = IrqId::new(CPU_LOCAL_IRQ_DOMAIN, HwIrq(RISCV_M_SOFT_CAUSE as u32));
const TIMER_IRQ: IrqId = IrqId::new(CPU_LOCAL_IRQ_DOMAIN, HwIrq(RISCV_M_TIMER_CAUSE as u32));

const RAM: &[RawRange] = &[(RAM_BASE, RAM_SIZE)];
const MMIO: &[RawRange] = &[
    (TEST_FINISHER, TEST_FINISHER_SIZE),
    (CLINT_BASE, CLINT_SIZE),
    (PLIC_BASE, PLIC_SIZE),
    (UART_BASE, UART_SIZE),
];

const KERNEL_RANGE_UNINIT: u8 = 0;
const KERNEL_RANGE_INITING: u8 = 1;
const KERNEL_RANGE_READY: u8 = 2;

static RESERVED_RANGE_STATE: AtomicU8 = AtomicU8::new(KERNEL_RANGE_UNINIT);

#[repr(transparent)]
struct ReservedRangeCell(UnsafeCell<[RawRange; 1]>);

// SAFETY: `RESERVED_RANGE_STATE` enforces single-writer initialization with
// Release publication before any reader observes `KERNEL_RANGE_READY` via
// Acquire and reads the immutable `[RawRange; 1]`.
unsafe impl Sync for ReservedRangeCell {}

static RESERVED_RANGE: ReservedRangeCell = ReservedRangeCell(UnsafeCell::new([(0, 0)]));

fn compute_kernel_reserved_range() -> RawRange {
    unsafe extern "C" {
        static _skernel: [u8; 0];
        static _ekernel: [u8; 0];
    }

    let raw_start = core::ptr::addr_of!(_skernel) as usize;
    let raw_end = core::ptr::addr_of!(_ekernel) as usize;
    assert!(
        raw_end >= raw_start && raw_start >= RAM_BASE && raw_end <= RAM_END,
        "linker kernel range [{raw_start:#x}, {raw_end:#x}) must lie inside RAM [{RAM_BASE:#x}, \
         {RAM_END:#x})"
    );

    let aligned_start = PhysAddr::from_usize(raw_start).align_down_4k().as_usize();
    let aligned_end = PhysAddr::from_usize(raw_end).align_up_4k().as_usize();
    let size = aligned_end
        .checked_sub(aligned_start)
        .expect("aligned kernel end must not precede aligned kernel start");
    assert!(size > 0, "kernel reserved range must be non-empty");
    (aligned_start, size)
}

/// Reads one byte from a device MMIO register.
///
/// # Safety
///
/// `addr` must address a valid readable 8-bit MMIO register inside one of the
/// platform-owned device windows.
#[inline]
unsafe fn read8(addr: usize) -> u8 {
    // SAFETY: caller guarantees `addr` targets a readable 8-bit MMIO register.
    unsafe { core::ptr::read_volatile(addr as *const u8) }
}

/// Writes one byte to a device MMIO register.
///
/// # Safety
///
/// `addr` must address a valid writable 8-bit MMIO register inside one of the
/// platform-owned device windows.
#[inline]
unsafe fn write8(addr: usize, value: u8) {
    // SAFETY: caller guarantees `addr` targets a writable 8-bit MMIO register.
    unsafe { core::ptr::write_volatile(addr as *mut u8, value) }
}

/// Reads one 32-bit word from an aligned device MMIO register.
///
/// # Safety
///
/// `addr` must be 4-byte aligned and address a valid readable 32-bit MMIO
/// register inside one of the platform-owned device windows.
#[inline]
unsafe fn read32(addr: usize) -> u32 {
    // SAFETY: caller guarantees `addr` is 4-byte aligned and targets a readable 32-bit MMIO register.
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}

/// Writes one 32-bit word to an aligned device MMIO register.
///
/// # Safety
///
/// `addr` must be 4-byte aligned and address a valid writable 32-bit MMIO
/// register inside one of the platform-owned device windows.
#[inline]
unsafe fn write32(addr: usize, value: u32) {
    // SAFETY: caller guarantees `addr` is 4-byte aligned and targets a writable 32-bit MMIO register.
    unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
}

fn with_local_irqs_disabled<R>(operation: impl FnOnce() -> R) -> R {
    let was_enabled = riscv::register::mstatus::read().mie();
    // SAFETY: clearing `mstatus.MIE` only masks local machine interrupts.
    unsafe { riscv::register::mstatus::clear_mie() };

    struct RestoreMstatusMie(bool);
    impl Drop for RestoreMstatusMie {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: restores the caller's prior `mstatus.MIE` state.
                unsafe { riscv::register::mstatus::set_mie() };
            }
        }
    }

    let _restore = RestoreMstatusMie(was_enabled);
    operation()
}

fn read_mtime() -> u64 {
    loop {
        // SAFETY: `CLINT_MTIME` and `CLINT_MTIME + 4` are aligned 32-bit registers
        // within QEMU virt's CLINT window; the high-low-high sequence yields a
        // tear-free 64-bit counter snapshot on RV32.
        let (high_before, low, high_after) = unsafe {
            (
                read32(CLINT_MTIME + 4),
                read32(CLINT_MTIME),
                read32(CLINT_MTIME + 4),
            )
        };
        if high_before == high_after {
            return (u64::from(high_after) << 32) | u64::from(low);
        }
    }
}

fn write_mtimecmp(value: u64) {
    with_local_irqs_disabled(|| {
        // SAFETY: `CLINT_MTIMECMP` and `CLINT_MTIMECMP + 4` are aligned 32-bit
        // registers within QEMU virt's CLINT window. Writing `u32::MAX` to the
        // high word first prevents spurious intermediate comparator triggers while
        // the low word is updated on RV32.
        unsafe {
            write32(CLINT_MTIMECMP + 4, u32::MAX);
            write32(CLINT_MTIMECMP, value as u32);
            write32(CLINT_MTIMECMP + 4, (value >> 32) as u32);
        }
    });
}

struct Console;

#[impl_plat_interface]
impl ConsoleIf for Console {
    fn write_bytes(bytes: &[u8]) {
        for &byte in bytes {
            // SAFETY: `UART_BASE + 5` is the 8-bit NS16550 LSR register inside
            // QEMU virt's UART MMIO window.
            while unsafe { read8(UART_BASE + 5) } & 0x20 == 0 {
                core::hint::spin_loop();
            }
            // SAFETY: LSR.THRE is set and `UART_BASE` is the 8-bit NS16550 THR register.
            unsafe { write8(UART_BASE, byte) };
        }
    }

    fn read_bytes(bytes: &mut [u8]) -> usize {
        let mut count = 0;
        // SAFETY: `UART_BASE + 5` (LSR) and `UART_BASE` (RBR) are 8-bit registers
        // inside QEMU virt's UART MMIO window.
        while count < bytes.len() && unsafe { read8(UART_BASE + 5) } & 1 != 0 {
            // SAFETY: LSR.DR is set, so reading RBR pops one valid received byte.
            bytes[count] = unsafe { read8(UART_BASE) };
            count += 1;
        }
        count
    }

    fn device_id() -> ConsoleDeviceIdResult {
        Err(ConsoleDeviceIdError::NotSpecified)
    }

    fn begin_runtime_handoff() -> ConsoleHandoffResult {
        Ok(())
    }

    fn commit_runtime_handoff() -> ConsoleHandoffResult {
        Ok(())
    }

    fn rollback_runtime_handoff() -> ConsoleHandoffResult {
        Ok(())
    }

    fn fail_runtime_handoff_closed() {}

    fn irq_num() -> Option<IrqId> {
        None
    }

    fn set_input_irq_enabled(_enabled: bool) {}

    fn handle_irq() -> ConsoleIrqEvent {
        ConsoleIrqEvent::empty()
    }
}

struct Init;

#[impl_plat_interface]
impl InitIf for Init {
    fn init_early(cpu_id: usize, _arg: usize) {
        // SAFETY: `_start` binds CPU 0's per-CPU area before `ax-runtime` calls
        // `init_early`, and the scheduler and local machine interrupts are still offline.
        unsafe { ax_plat::time::init_scheduler_clock(cpu_id) }
            .unwrap_or_else(|error| panic!("failed to initialize scheduler clock: {error}"));
    }

    #[cfg(feature = "smp")]
    fn init_early_secondary(cpu_id: usize) {
        // SAFETY: secondary early initialization precedes scheduler publication
        // and local interrupt enablement on this bound CPU.
        unsafe { ax_plat::time::init_scheduler_clock(cpu_id) }
            .unwrap_or_else(|error| panic!("failed to initialize scheduler clock: {error}"));
    }

    fn init_later(_cpu_id: usize, _arg: usize) {}

    #[cfg(feature = "smp")]
    fn init_later_secondary(_cpu_id: usize) {}
}

struct Platform;

#[impl_plat_interface]
impl PlatformInfoIf for Platform {
    fn platform_name() -> &'static str {
        "riscv32-qemu-virt"
    }
}

struct Topology;

#[impl_plat_interface]
impl CpuTopologyIf for Topology {
    fn resolve_cpu_index(hardware_id: usize) -> Option<usize> {
        (hardware_id == 0).then_some(0)
    }

    fn cpu_capacity(cpu_index: usize) -> Option<u16> {
        (cpu_index == 0).then_some(1024)
    }
}

struct Memory;

#[impl_plat_interface]
impl MemIf for Memory {
    fn cpu_shared_memory_model() -> CpuSharedMemoryModel {
        CpuSharedMemoryModel::Coherent
    }

    fn stage_one_tlb_domain() -> StageOneTlbDomain {
        StageOneTlbDomain::Unavailable
    }

    fn phys_ram_ranges() -> &'static [RawRange] {
        RAM
    }

    fn reserved_phys_ram_ranges() -> &'static [RawRange] {
        if RESERVED_RANGE_STATE.load(Ordering::Acquire) == KERNEL_RANGE_READY {
            // SAFETY: the Acquire load observed `KERNEL_RANGE_READY` stored with
            // Release after the sole write to `RESERVED_RANGE`.
            return unsafe { &*RESERVED_RANGE.0.get() };
        }

        loop {
            match RESERVED_RANGE_STATE.compare_exchange_weak(
                KERNEL_RANGE_UNINIT,
                KERNEL_RANGE_INITING,
                Ordering::Acquire,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    let range = compute_kernel_reserved_range();
                    // SAFETY: this caller won the `UNINIT -> INITING` transition and
                    // exclusively owns `RESERVED_RANGE` until `READY` is published.
                    unsafe { *RESERVED_RANGE.0.get() = [range] };
                    RESERVED_RANGE_STATE.store(KERNEL_RANGE_READY, Ordering::Release);
                    // SAFETY: `RESERVED_RANGE` is initialized and never mutated again.
                    return unsafe { &*RESERVED_RANGE.0.get() };
                }
                Err(KERNEL_RANGE_INITING) => {
                    while RESERVED_RANGE_STATE.load(Ordering::Acquire) == KERNEL_RANGE_INITING {
                        core::hint::spin_loop();
                    }
                    if RESERVED_RANGE_STATE.load(Ordering::Acquire) == KERNEL_RANGE_READY {
                        // SAFETY: the Acquire load observed `KERNEL_RANGE_READY` published
                        // after the winning initializer completed writing `RESERVED_RANGE`.
                        return unsafe { &*RESERVED_RANGE.0.get() };
                    }
                }
                Err(KERNEL_RANGE_READY) => {
                    // SAFETY: `compare_exchange_weak` observed `KERNEL_RANGE_READY`
                    // with Acquire ordering, synchronizing with the Release store
                    // after `RESERVED_RANGE` initialization.
                    return unsafe { &*RESERVED_RANGE.0.get() };
                }
                Err(KERNEL_RANGE_UNINIT) => continue,
                Err(_) => unreachable!("kernel reserved range state must remain valid"),
            }
        }
    }

    fn mmio_ranges() -> &'static [RawRange] {
        MMIO
    }

    fn prepare_iomap(
        addr: PhysAddr,
        size: usize,
        _attrs: IomapAttrs,
    ) -> Result<IomapDecision, IomapError> {
        if size == 0 || addr.as_usize().checked_add(size).is_none() {
            return Err(IomapError::InvalidInput);
        }
        Ok(IomapDecision::Mapped(VirtAddr::from_usize(addr.as_usize())))
    }

    fn phys_to_virt(paddr: PhysAddr) -> VirtAddr {
        VirtAddr::from_usize(paddr.as_usize())
    }

    fn virt_to_phys(vaddr: VirtAddr) -> PhysAddr {
        PhysAddr::from_usize(vaddr.as_usize())
    }

    fn virtual_address_space() -> Result<VirtualAddressSpaceLayout, VirtualAddressSpaceError> {
        Err(VirtualAddressSpaceError::UnsupportedAddressWidth { valen: 32 })
    }

    fn user_aspace_needs_kernel_mappings() -> bool {
        false
    }

    fn dcache_range(_op: DCacheOp, _addr: VirtAddr, _size: usize) {}

    fn dma_coherent_alias(_paddr: PhysAddr, _size: usize) -> Option<VirtAddr> {
        None
    }

    fn dma_coherent_before_map_uncached(_addr: VirtAddr, _size: usize) {}

    fn dma_coherent_before_unmap_uncached(_addr: VirtAddr, _size: usize) {}

    fn dma_coherent_after_mapping_update() {}
}

struct Timer;

#[impl_plat_interface]
impl TimeIf for Timer {
    fn current_ticks() -> u64 {
        read_mtime()
    }

    fn ticks_to_nanos(ticks: u64) -> u64 {
        let nanos = (u128::from(ticks) * NANOS_PER_SEC) / u128::from(TIMER_HZ);
        u64::try_from(nanos).unwrap_or(u64::MAX)
    }

    fn scheduler_clock_raw_nanos() -> u64 {
        Self::ticks_to_nanos(Self::current_ticks())
    }

    fn nanos_to_ticks(nanos: u64) -> u64 {
        let ticks = (u128::from(nanos) * u128::from(TIMER_HZ)) / NANOS_PER_SEC;
        u64::try_from(ticks).unwrap_or(u64::MAX)
    }

    fn scheduler_clock_stability() -> SchedulerClockStability {
        SchedulerClockStability::Stable
    }

    fn epochoffset_nanos() -> u64 {
        0
    }

    fn irq_num() -> IrqId {
        TIMER_IRQ
    }

    fn set_oneshot_timer(deadline_ns: u64) {
        let now = Self::current_ticks();
        let deadline_ticks =
            (u128::from(deadline_ns) * u128::from(TIMER_HZ)).div_ceil(NANOS_PER_SEC);
        let deadline = u64::try_from(deadline_ticks)
            .unwrap_or(u64::MAX)
            .max(now.saturating_add(1));
        write_mtimecmp(deadline);
    }

    fn oneshot_timer_requires_irq_quiesce() -> bool {
        true
    }

    fn resume_oneshot_timer(deadline_ns: u64) {
        Self::set_oneshot_timer(deadline_ns);
    }

    fn cancel_oneshot_timer() {
        write_mtimecmp(u64::MAX);
    }
}

struct Irq;

#[impl_plat_interface]
impl IrqIf for Irq {
    fn prepare(_vector: TrapVector) {}

    fn init_boot_irqs(cpu_id: usize) -> Result<(), IrqError> {
        if cpu_id != 0 {
            return Err(IrqError::InvalidCpu);
        }
        // Disarm any stale boot comparator before enabling runtime timer IRQs.
        // SAFETY: disabling local `MTIE` cannot introduce a trap.
        unsafe { riscv::register::mie::clear_mtimer() };
        write_mtimecmp(u64::MAX);

        // SAFETY: `PLIC_M_ENABLE`, `PLIC_M_ENABLE + 4`, and `PLIC_M_THRESHOLD` are
        // aligned 32-bit registers for QEMU virt's M-mode PLIC context 0.
        unsafe {
            write32(PLIC_M_ENABLE, 0);
            write32(PLIC_M_ENABLE + 4, 0);
            write32(PLIC_M_THRESHOLD, 0);
        }
        // SAFETY: all PLIC sources are masked above and the trap handler is installed
        // before runtime interrupts are unmasked via `mstatus.MIE`.
        unsafe { riscv::register::mie::set_mext() };
        Ok(())
    }

    #[cfg(feature = "smp")]
    fn init_secondary_boot_irqs(_cpu_id: usize) -> Result<(), IrqError> {
        Err(IrqError::InvalidCpu)
    }

    fn set_enable(irq: IrqId, enabled: bool) -> Result<(), IrqError> {
        if irq.domain == CPU_LOCAL_IRQ_DOMAIN {
            match irq.hwirq.0 as usize {
                RISCV_M_SOFT_CAUSE => {
                    if enabled {
                        // SAFETY: caller owns the M-mode software interrupt lifecycle.
                        unsafe { riscv::register::mie::set_msoft() };
                    } else {
                        // SAFETY: disabling a local interrupt source cannot cause a trap.
                        unsafe { riscv::register::mie::clear_msoft() };
                    }
                    return Ok(());
                }
                RISCV_M_TIMER_CAUSE => {
                    if enabled {
                        // SAFETY: the runtime installs the timer handler before enabling MTIE.
                        unsafe { riscv::register::mie::set_mtimer() };
                    } else {
                        // SAFETY: disabling a local interrupt source cannot cause a trap.
                        unsafe { riscv::register::mie::clear_mtimer() };
                    }
                    return Ok(());
                }
                RISCV_M_EXT_CAUSE => {
                    if enabled {
                        // SAFETY: the runtime owns the PLIC external interrupt handler.
                        unsafe { riscv::register::mie::set_mext() };
                    } else {
                        // SAFETY: disabling a local interrupt source cannot cause a trap.
                        unsafe { riscv::register::mie::clear_mext() };
                    }
                    return Ok(());
                }
                _ => return Err(IrqError::InvalidIrq),
            }
        }
        if irq.domain == RISCV_PLIC_DOMAIN {
            let source = irq.hwirq.0;
            if source == 0 || source > PLIC_MAX_SOURCE {
                return Err(IrqError::InvalidIrq);
            }
            let enable_reg = PLIC_M_ENABLE + ((source as usize / 32) * core::mem::size_of::<u32>());
            let mask_bit = 1u32 << (source % 32);
            with_local_irqs_disabled(|| {
                if enabled {
                    let priority_reg = PLIC_PRIORITY_BASE + (source as usize) * 4;
                    // SAFETY: `priority_reg` is an aligned 32-bit PLIC source priority
                    // register for `1 <= source <= PLIC_MAX_SOURCE`.
                    unsafe { write32(priority_reg, 1) };
                }
                // SAFETY: `enable_reg` is an aligned 32-bit PLIC context 0 enable
                // register within QEMU virt's PLIC window, protected against local IRQ
                // re-entry by `with_local_irqs_disabled`.
                let mut mask = unsafe { read32(enable_reg) };
                if enabled {
                    mask |= mask_bit;
                } else {
                    mask &= !mask_bit;
                }
                // SAFETY: same register and critical section as the read above.
                unsafe { write32(enable_reg, mask) };
            });
            return Ok(());
        }
        Err(IrqError::Unsupported)
    }

    fn set_trigger(_irq: IrqId, _trigger: IrqTrigger) -> Result<(), IrqError> {
        Err(IrqError::Unsupported)
    }

    fn set_affinity(_irq: IrqId, affinity: IrqAffinity) -> Result<(), IrqError> {
        match affinity {
            IrqAffinity::Any | IrqAffinity::Fixed(CpuId(0)) => Ok(()),
            IrqAffinity::Fixed(_) => Err(IrqError::InvalidCpu),
        }
    }

    fn handle(vector: TrapVector, origin: IrqOrigin) -> Option<IrqId> {
        if vector.0 & RISCV_INTERRUPT_BIT == 0 {
            return None;
        }
        let cause = vector.0 & !RISCV_INTERRUPT_BIT;
        let irq = match cause {
            RISCV_M_TIMER_CAUSE => TIMER_IRQ,
            RISCV_M_EXT_CAUSE => {
                // SAFETY: `PLIC_M_CLAIM` is an aligned 32-bit register in QEMU virt's
                // M-mode PLIC context 0 window.
                let claim = unsafe { read32(PLIC_M_CLAIM) };
                if claim == 0 {
                    return None;
                }
                IrqId::new(RISCV_PLIC_DOMAIN, HwIrq(claim))
            }
            _ => return None,
        };
        ax_plat::irq::dispatch_irq(irq, origin);
        if cause == RISCV_M_EXT_CAUSE {
            // SAFETY: `irq.hwirq.0` is the non-zero source claimed above and must
            // be written back to `PLIC_M_CLAIM` to complete the transaction.
            unsafe { write32(PLIC_M_CLAIM, irq.hwirq.0) };
        }
        Some(irq)
    }

    fn send_ipi(_irq_num: IrqId, _target: IpiTarget) -> Result<(), IrqError> {
        Err(IrqError::Unsupported)
    }

    fn ipi_irq() -> IrqId {
        IPI_IRQ
    }

    fn resolve_source(source: IrqSource) -> Result<IrqId, IrqError> {
        match source {
            IrqSource::ControllerLine { domain, hwirq } if domain == CPU_LOCAL_IRQ_DOMAIN => {
                Self::resolve_percpu(hwirq)
            }
            IrqSource::ControllerLine { domain, hwirq } if domain == RISCV_PLIC_DOMAIN => {
                if hwirq.0 == 0 || hwirq.0 > PLIC_MAX_SOURCE {
                    return Err(IrqError::InvalidIrq);
                }
                Ok(IrqId::new(domain, hwirq))
            }
            IrqSource::ControllerLine { .. } => Err(IrqError::InvalidIrq),
            _ => Err(IrqError::Unsupported),
        }
    }

    fn resolve_percpu(hwirq: HwIrq) -> Result<IrqId, IrqError> {
        match hwirq.0 as usize {
            RISCV_M_SOFT_CAUSE | RISCV_M_TIMER_CAUSE | RISCV_M_EXT_CAUSE => {
                Ok(IrqId::new(CPU_LOCAL_IRQ_DOMAIN, hwirq))
            }
            _ => Err(IrqError::InvalidIrq),
        }
    }
}

struct Power;

/// Returns the static boot stack start address and byte length for `cpu_id`.
pub fn boot_stack_bounds(cpu_id: usize) -> (VirtAddr, usize) {
    boot::boot_stack_bounds(cpu_id)
}

/// Attempts to initialize the platform epoch offset; unsupported on static RV32 QEMU virt.
pub fn try_init_epoch_offset(_epoch: u64) -> bool {
    false
}

#[impl_plat_interface]
impl PowerIf for Power {
    #[cfg(feature = "smp")]
    fn cpu_boot(cpu_id: usize) {
        panic!("SMP boot is unsupported on static uniprocessor RV32 platform (cpu_id={cpu_id})");
    }

    fn system_off() -> ! {
        // SAFETY: disabling local machine interrupts prevents wakeups after power-off request.
        unsafe { riscv::register::mstatus::clear_mie() };
        // SAFETY: `TEST_FINISHER` is the aligned 32-bit SiFive Test Finisher MMIO register.
        unsafe { write32(TEST_FINISHER, FINISHER_PASS) };
        loop {
            riscv::asm::wfi();
        }
    }

    fn system_reset() -> ! {
        // SAFETY: disabling local machine interrupts prevents wakeups after reset request.
        unsafe { riscv::register::mstatus::clear_mie() };
        // SAFETY: `TEST_FINISHER` is the aligned 32-bit SiFive Test Finisher MMIO register.
        unsafe { write32(TEST_FINISHER, FINISHER_RESET) };
        loop {
            riscv::asm::wfi();
        }
    }

    fn cpu_num() -> usize {
        1
    }
}
