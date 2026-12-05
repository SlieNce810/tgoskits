use core::mem::size_of;

#[cfg(all(target_arch = "riscv64", feature = "fp-simd"))]
use riscv::register::sstatus;
#[cfg(target_arch = "riscv64")]
use riscv::{
    interrupt::{
        Trap,
        supervisor::{Exception as E, Interrupt as I},
    },
    register::{scause as cause_reg, stval as tval_reg},
};

#[cfg(kernel_tls)]
use super::local_state::{CPU_ENTRY_SCRATCH0_OFFSET, CPU_ENTRY_SCRATCH1_OFFSET};
#[cfg(not(kernel_tls))]
use super::local_state::{THREAD_SCRATCH0_OFFSET, THREAD_SCRATCH1_OFFSET};
use super::{
    context::TrapFrame,
    local_state::{CPU_KERNEL_STACK_POINTER_OFFSET, CPU_USER_TRAP_FRAME_OFFSET},
};
use crate::TrapOrigin;
#[cfg(target_arch = "riscv64")]
use crate::trap::PageFaultFlags;

/// Untrusted register image produced and consumed by trap assembly.
#[repr(transparent)]
struct RawTrapFrame(TrapFrame);

const _: () = {
    assert!(size_of::<RawTrapFrame>() == size_of::<TrapFrame>());
    assert!(core::mem::align_of::<RawTrapFrame>() == core::mem::align_of::<TrapFrame>());
    // RISC-V psABI (ilp32/ilp32f/lp64/lp64d) requires 16-byte stack alignment
    // at C call boundaries; trap assembly subtracts `size_of::<RawTrapFrame>()`.
    assert!(size_of::<RawTrapFrame>().is_multiple_of(16));
};

#[cfg(target_arch = "riscv32")]
const _: () = {
    assert!(core::mem::offset_of!(TrapFrame, mepc) == 32 * size_of::<usize>());
    assert!(core::mem::offset_of!(TrapFrame, mstatus) == 33 * size_of::<usize>());
    assert!(core::mem::offset_of!(TrapFrame, mcause) == 34 * size_of::<usize>());
    assert!(core::mem::offset_of!(TrapFrame, mtval) == 35 * size_of::<usize>());
};

/// Lifetime-bound view of a kernel-origin RISC-V trap frame.
///
/// CPU-owned anchor state is absent from the exposed register image. In
/// LinuxCurrent, the kernel scratch CSR (`sscratch` on RV64 S-mode, `mscratch`
/// on RV32 M-mode) is canonical zero and `tp` identifies the current header;
/// UnikernelTls keeps the CPU prefix in the scratch CSR. The saved status word
/// remains owned by trap return and survives probe writeback.
pub struct KernelTrapFrame<'a> {
    raw: &'a mut RawTrapFrame,
    _not_send: core::marker::PhantomData<*mut ()>,
}

impl<'a> KernelTrapFrame<'a> {
    /// Returns the privilege domain represented by this view.
    pub const fn origin(&self) -> TrapOrigin {
        TrapOrigin::Kernel
    }

    /// Copies the saved register image for inspection or probe emulation.
    pub const fn snapshot(&self) -> TrapFrame {
        self.raw.0
    }

    /// Applies task-register changes while preserving trap-return privilege.
    pub fn apply_registers(&mut self, updated: &TrapFrame) {
        let prev = self.raw.0;
        self.raw.0 = *updated;
        self.raw.0.preserve_privilege_from(&prev);
        self.raw.0.regs.gp = prev.regs.gp;
        self.raw.0.regs.tp = prev.regs.tp;
    }

    /// Returns the saved instruction pointer.
    pub const fn ip(&self) -> usize {
        self.raw.0.ip()
    }

    /// Sets the saved instruction pointer.
    pub const fn set_ip(&mut self, ip: usize) {
        self.raw.0.set_ip(ip);
    }

    /// Creates the typed view at the assembly boundary.
    ///
    /// # Safety
    ///
    /// `raw` must be the uniquely borrowed, live kernel-origin frame built
    /// by `trap_vector_base` and must remain valid for `'a`.
    unsafe fn from_raw(raw: &'a mut RawTrapFrame) -> Self {
        debug_assert_eq!(raw.0.origin(), TrapOrigin::Kernel);
        Self {
            raw,
            _not_send: core::marker::PhantomData,
        }
    }
}

impl core::fmt::Debug for KernelTrapFrame<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.snapshot().fmt(formatter)
    }
}

#[cfg(not(kernel_tls))]
core::arch::global_asm!(
    include_asm_macros!(),
    include_str!("trap.S"),
    trapframe_size = const size_of::<RawTrapFrame>(),
    kernel_stack_pointer_offset = const CPU_KERNEL_STACK_POINTER_OFFSET,
    user_trap_frame_offset = const CPU_USER_TRAP_FRAME_OFFSET,
    thread_scratch0_offset = const THREAD_SCRATCH0_OFFSET,
    thread_scratch1_offset = const THREAD_SCRATCH1_OFFSET,
);

#[cfg(kernel_tls)]
core::arch::global_asm!(
    include_asm_macros!(),
    include_str!("trap_tls.S"),
    trapframe_size = const size_of::<RawTrapFrame>(),
    kernel_stack_pointer_offset = const CPU_KERNEL_STACK_POINTER_OFFSET,
    user_trap_frame_offset = const CPU_USER_TRAP_FRAME_OFFSET,
    entry_scratch0_offset = const CPU_ENTRY_SCRATCH0_OFFSET,
    entry_scratch1_offset = const CPU_ENTRY_SCRATCH1_OFFSET,
);

fn handle_breakpoint(tf: &mut KernelTrapFrame<'_>) {
    debug!("Exception(Breakpoint) @ {:#x} ", tf.ip());
    if crate::trap::breakpoint_handler(tf) {
        return;
    }
    tf.set_ip(tf.ip() + 2);
}

#[cfg(target_arch = "riscv64")]
fn handle_page_fault(tf: &mut KernelTrapFrame<'_>, access_flags: PageFaultFlags) {
    let vaddr = va!(tval_reg::read());
    #[cfg(feature = "exception-table")]
    if tf.raw.0.fixup_nofault_exception() {
        return;
    }
    if crate::trap::call_page_fault_handler_with_parent_irqs(
        vaddr,
        access_flags,
        tf.raw.0.sstatus.spie(),
    ) {
        return;
    }
    #[cfg(feature = "exception-table")]
    if tf.raw.0.fixup_exception() {
        return;
    }
    let snapshot = tf.snapshot();
    let bt = crate::trap::diagnostics::BacktraceDisplay(snapshot.backtrace_registers());
    panic!(
        "Unhandled Supervisor Page Fault @ {:#x}, fault_vaddr={:#x} ({:?}):\n{:#x?}\n{}",
        tf.ip(),
        vaddr,
        access_flags,
        snapshot,
        bt
    );
}

/// Raw assembly-to-Rust trap entry.
///
/// # Safety
///
/// `raw_tf` must point to the uniquely borrowed, fully initialized trap frame
/// built by `trap_vector_base`. The frame must remain valid until this function
/// returns to the assembly restore path.
#[unsafe(no_mangle)]
unsafe extern "C" fn riscv_trap_handler(raw_tf: *mut RawTrapFrame) {
    // SAFETY: the caller contract is exactly the trap assembly's frame
    // construction invariant, and this is its only Rust borrow.
    let raw = unsafe { &mut *raw_tf };
    let mut tf = unsafe { KernelTrapFrame::from_raw(raw) };
    handle_trap(&mut tf);
}

#[cfg(target_arch = "riscv32")]
fn handle_trap(tf: &mut KernelTrapFrame<'_>) {
    const INTERRUPT_BIT: usize = 1usize << (usize::BITS - 1);
    const EXCCODE_MASK: usize = 0xfff;
    const EXCEPTION_BREAKPOINT: usize = 3;

    // Use the saved `mcause` so CLIC `mpil`/`mpp`/`mpie` bits in `[29:16]` do
    // not interfere with cause decoding, while both standard CLINT/PLIC (3/7/11)
    // and CLIC peripheral IDs (16..4095) live in the low 12 bits.
    let raw_cause = tf.raw.0.mcause;
    let is_interrupt = (raw_cause & INTERRUPT_BIT) != 0;
    let code = raw_cause & EXCCODE_MASK;

    #[cfg(feature = "exception-table")]
    let fixed = !is_interrupt
        && matches!(code, 0 | 1 | 4 | 5 | 6 | 7 | 12 | 13 | 15 | 20 | 21 | 23)
        && tf.raw.0.fixup_nofault_exception();
    #[cfg(not(feature = "exception-table"))]
    let fixed = false;

    if !fixed {
        if is_interrupt {
            crate::trap::dispatch_irq(
                INTERRUPT_BIT | code,
                crate::trap::TrapOrigin::Kernel,
                Some(tf.snapshot().interrupted_context()),
            );
        } else if code == EXCEPTION_BREAKPOINT {
            handle_breakpoint(tf);
        } else {
            let snapshot = tf.snapshot();
            let bt = crate::trap::diagnostics::BacktraceDisplay(snapshot.backtrace_registers());
            panic!(
                "Unhandled machine trap cause={raw_cause:#x} (code={code}) @ {:#x}, \
                 mtval={:#x}:\n{:#x?}\n{}",
                tf.ip(),
                tf.raw.0.mtval,
                snapshot,
                bt
            );
        }
    }

    // Preserve the current hardware `mstatus.FS` across trap return after any
    // preemptive context switch inside an IRQ handler.
    #[cfg(feature = "fp-simd")]
    tf.raw
        .0
        .mstatus
        .set_fs(riscv::register::mstatus::read().fs());
}

#[cfg(target_arch = "riscv64")]
fn handle_trap(tf: &mut KernelTrapFrame<'_>) {
    let cause_csr = cause_reg::read();
    // Only explicitly registered nofault PCs may bypass normal trap policy;
    // an IRQ or an unrelated kernel fault is never consumed by this path.
    #[cfg(feature = "exception-table")]
    let fixed = matches!(
        cause_csr.bits(),
        0 | 1 | 4 | 5 | 6 | 7 | 12 | 13 | 15 | 20 | 21 | 23
    ) && tf.raw.0.fixup_nofault_exception();
    #[cfg(not(feature = "exception-table"))]
    let fixed = false;
    if !fixed {
        if let Ok(cause) = cause_csr.cause().try_into::<I, E>() {
            match cause {
                #[cfg(target_arch = "riscv64")]
                Trap::Exception(E::LoadPageFault) => handle_page_fault(tf, PageFaultFlags::READ),
                #[cfg(target_arch = "riscv64")]
                Trap::Exception(E::StorePageFault) => handle_page_fault(tf, PageFaultFlags::WRITE),
                #[cfg(target_arch = "riscv64")]
                Trap::Exception(E::InstructionPageFault) => {
                    handle_page_fault(tf, PageFaultFlags::EXECUTE)
                }
                Trap::Exception(E::Breakpoint) => handle_breakpoint(tf),
                Trap::Interrupt(_) => {
                    crate::trap::dispatch_irq(
                        cause_csr.bits(),
                        crate::trap::TrapOrigin::Kernel,
                        Some(tf.snapshot().interrupted_context()),
                    );
                }
                _ => {
                    let snapshot = tf.snapshot();
                    let bt =
                        crate::trap::diagnostics::BacktraceDisplay(snapshot.backtrace_registers());
                    panic!(
                        "Unhandled trap {:?} @ {:#x}, tval={:#x}:\n{:#x?}\n{}",
                        cause,
                        tf.ip(),
                        tval_reg::read(),
                        snapshot,
                        bt
                    );
                }
            }
        } else {
            let snapshot = tf.snapshot();
            let bt = crate::trap::diagnostics::BacktraceDisplay(snapshot.backtrace_registers());
            panic!(
                "Unknown trap {:#x?} @ {:#x}:\n{:#x?}\n{}",
                cause_csr.cause(),
                tf.ip(),
                snapshot,
                bt
            );
        }
    }

    // Update tf.sstatus to preserve current hardware FS state
    // This replaces the assembly-level FS handling workaround
    #[cfg(all(target_arch = "riscv64", feature = "fp-simd"))]
    tf.raw.0.sstatus.set_fs(sstatus::read().fs());
}
