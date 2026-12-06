use core::{arch::naked_asm, cell::UnsafeCell, num::NonZeroU32, ptr::NonNull};

use ax_plat::mem::VirtAddr;

/// Size in bytes of the static primary-core boot stack (16 KiB).
pub(crate) const BOOT_STACK_SIZE: usize = 16 * 1024;
const PERCPU_STORAGE_SIZE: usize = 16 * 1024;

#[repr(C, align(16))]
struct BootStack(UnsafeCell<[u8; BOOT_STACK_SIZE]>);

// SAFETY: `BOOT_STACK` backs the single-core boot stack established in `_start`
// before Rust runs; shared code only reads its immutable address bounds.
unsafe impl Sync for BootStack {}

#[used]
#[unsafe(link_section = ".boot_stack")]
static BOOT_STACK: BootStack = BootStack(UnsafeCell::new([0; BOOT_STACK_SIZE]));

#[repr(C, align(64))]
struct PerCpuStorage(UnsafeCell<[u8; PERCPU_STORAGE_SIZE]>);

// SAFETY: `PERCPU_STORAGE` is initialized once on CPU 0 before traps or tasks
// exist, and subsequent accesses obey `ax_percpu` / `cpu_local` contracts.
unsafe impl Sync for PerCpuStorage {}

#[used]
#[unsafe(link_section = ".percpu.data")]
static PERCPU_STORAGE: PerCpuStorage = PerCpuStorage(UnsafeCell::new([0; PERCPU_STORAGE_SIZE]));

/// Returns the static boot stack base virtual address and byte size for `cpu_id`.
pub(crate) fn boot_stack_bounds(cpu_id: usize) -> (VirtAddr, usize) {
    if cpu_id == 0 {
        let base = core::ptr::addr_of!(BOOT_STACK) as usize;
        (VirtAddr::from_usize(base), BOOT_STACK_SIZE)
    } else {
        (VirtAddr::from_usize(0), 0)
    }
}

/// Bare-metal RV32 M-mode entry point placed at the base of RAM (`0x8000_0000`).
///
/// # Safety
///
/// Must be entered once on CPU 0 in Machine mode before any Rust code or trap
/// handler executes. Requires `link.x` to place `.text._start` at RAM base,
/// keep `[__bss_start, __bss_end)` 4-byte aligned, and retain `.boot_stack`.
#[unsafe(naked)]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text._start")]
unsafe extern "C" fn _start() -> ! {
    naked_asm!(
        // Disable machine-mode interrupts and clear trap/thread anchors before
        // initializing any Rust-visible state.
        "csrci mstatus, 8",
        "csrw mie, zero",
        "csrw mip, zero",
        "csrw mscratch, zero",
        "mv tp, zero",
        // Initialize the RISC-V psABI global pointer without relaxation so
        // the linker cannot fold the sequence into a no-op `mv gp, gp`.
        ".option push",
        ".option norelax",
        "lla gp, __global_pointer$",
        ".option pop",
        // Clear `.sbss`, `.bss`, and `.percpu.data` once before entering Rust.
        // Using `bgeu` guarantees safe termination even if the range is empty.
        "lla t0, __bss_start",
        "lla t1, __bss_end",
        "1:",
        "bgeu t0, t1, 2f",
        "sw zero, 0(t0)",
        "addi t0, t0, 4",
        "j 1b",
        "2:",
        // Switch to the retained 16-byte-aligned boot stack and clear frame
        // registers before calling into Rust.
        "lla sp, __boot_stack_end",
        "mv s0, zero",
        "mv ra, zero",
        "lla t0, {rust_start}",
        "jr t0",
        rust_start = sym rust_start,
    )
}

extern "C" fn rust_start() -> ! {
    // SAFETY: `_start` is the sole boot entry on CPU 0, runs with traps masked
    // before any interrupts or tasks exist, and zeroed `.sbss`/`.bss`/`.percpu.data`.
    unsafe { initialize_percpu() };
    // The common runtime owns the application entry and receives a zero DTB
    // argument because this static platform intentionally has no firmware map.
    ax_plat::call_main(0, 0)
}

/// Initializes the single static CPU-local layout and binds CPU 0.
///
/// # Safety
///
/// Must be called once during single-core bootstrap on CPU 0 with traps masked,
/// after `.bss` and `.percpu.data` have been zero-initialized and before any
/// code queries `cpu_local` or `ax_percpu`.
unsafe fn initialize_percpu() {
    let base = PERCPU_STORAGE.0.get().cast::<u8>();
    let region = ax_percpu::PerCpuRegion::new(
        NonNull::new(base).expect("static per-CPU storage pointer must be non-null"),
        PERCPU_STORAGE_SIZE,
        const { NonZeroU32::new(1).unwrap() },
    );
    // SAFETY: `PERCPU_STORAGE` is exclusively owned, writable, static-lifetime
    // storage aligned to at least 64 bytes and the template alignment, and no
    // CPU area has been bound or accessed yet.
    unsafe { ax_percpu::initialize_layout(region) }
        .unwrap_or_else(|error| panic!("failed to initialize RV32 CPU-local layout: {error:?}"));
    let cpu0 = const { ax_percpu::CpuIndex::from_u32(0).unwrap() };
    let area = ax_percpu::area(cpu0)
        .expect("CPU 0 per-CPU area must exist after layout initialization")
        .cpu_area()
        .expect("CPU 0 prefix must be valid");
    // SAFETY: CPU 0 is offline with machine interrupts masked, and `area`
    // points to the just-initialized permanent CPU-local storage.
    unsafe { cpu_local::install_cpu_area(area) }
        .unwrap_or_else(|error| panic!("failed to install RV32 CPU 0 area: {error:?}"));
}
