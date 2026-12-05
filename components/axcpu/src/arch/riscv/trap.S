.section .text
.balign 256
.global trap_vector_base
trap_vector_base:
    // LinuxCurrent owns tp as the pinned execution-context header. In kernel
    // mode the scratch CSR (sscratch on S-mode, mscratch on M-mode) is zero;
    // immediately before trap return to user it carries the kernel tp while
    // user tp is live. This swap identifies the trap origin without ever
    // treating a userspace value as a CPU-area pointer.
    TRAP_CSRRW_SCRATCH tp, tp
    bnez    tp, .Ltrap_from_user

    // Kernel trap: recover the interrupted current header and return the
    // scratch CSR to its canonical zero state before any Rust can execute.
    TRAP_CSRR_SCRATCH tp
    TRAP_CSRW_SCRATCH zero
    STR_BYTE t0, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch0_offset})
    STR_BYTE t1, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch1_offset})
    LDR_BYTE t0, tp, %lo(__AX_CPU_TASK_CPU_BASE_OFFSET)
    addi    sp, sp, -{trapframe_size}
    // PUSH_GENERAL_REGS deliberately skips architectural x0. Initialize that
    // storage before Rust borrows RawTrapFrame as a complete typed value.
    STR     zero, sp, 0
    PUSH_GENERAL_REGS
    LDR_BYTE t1, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch0_offset})
    STR     t1, sp, 5           // tf.regs.t0
    LDR_BYTE t1, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch1_offset})
    STR     t1, sp, 6           // tf.regs.t1
    addi    t1, sp, {trapframe_size}
    STR     t1, sp, 2           // tf.regs.sp
    j       .Ltrap_saved

.Ltrap_from_user:
    // User trap: tp is now the trusted kernel current header and the scratch
    // CSR retains the untrusted user tp until it is copied into UserContext.
    STR_BYTE t0, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch0_offset})
    STR_BYTE t1, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch1_offset})
    LDR_BYTE t0, tp, %lo(__AX_CPU_TASK_CPU_BASE_OFFSET)
    LDR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {user_trap_frame_offset})
    STR     sp, t1, 2           // tf.regs.sp
    mv      sp, t1
    PUSH_GENERAL_REGS
    TRAP_CSRR_SCRATCH t1
    STR     t1, sp, 4           // tf.regs.tp
    TRAP_CSRW_SCRATCH zero
    LDR_BYTE t1, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch0_offset})
    STR     t1, sp, 5           // tf.regs.t0
    LDR_BYTE t1, tp, %lo(__AX_CPU_TASK_ARCH_STATE_OFFSET + {thread_scratch1_offset})
    STR     t1, sp, 6           // tf.regs.t1

.Ltrap_saved:
    TRAP_CSRR_EPC t1
    TRAP_CSRR_STATUS t2
    STR     t1, sp, 32          // tf.epc
    STR     t2, sp, 33          // tf.status
    TRAP_SAVE_EXTRA_CSRS

    // Kernel Rust always sees the psABI global pointer, trusted kernel tp, and
    // canonical scratch=0.
    TRAP_CSRW_SCRATCH zero
    .option push
    .option norelax
    lla     gp, __global_pointer$
    .option pop

    TRAP_BRANCH_IF_NOT_KERNEL t2, t2, .Lexit_user

    mv      a0, sp
    la      ra, .Ltrap_return
    j       riscv_trap_handler

.Lexit_user:
    // Return from UserContext::run on the saved kernel continuation. Access
    // CPU state only through the trusted current header recovered into tp.
    LDR_BYTE t0, tp, %lo(__AX_CPU_TASK_CPU_BASE_OFFSET)
    LDR_BYTE sp, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {kernel_stack_pointer_offset})
    LDR     s0, sp, 0
    LDR     s1, sp, 1
    LDR     s2, sp, 2
    LDR     s3, sp, 3
    LDR     s4, sp, 4
    LDR     s5, sp, 5
    LDR     s6, sp, 6
    LDR     s7, sp, 7
    LDR     s8, sp, 8
    LDR     s9, sp, 9
    LDR     s10, sp, 10
    LDR     s11, sp, 11
    LDR     ra, sp, 12
    LDR     gp, sp, 13
    LDR     tp, sp, 14
    addi    sp, sp, 16 * XLENB
    ret

.global enter_user
enter_user:
    addi    sp, sp, -16 * XLENB
    STR     s0, sp, 0
    STR     s1, sp, 1
    STR     s2, sp, 2
    STR     s3, sp, 3
    STR     s4, sp, 4
    STR     s5, sp, 5
    STR     s6, sp, 6
    STR     s7, sp, 7
    STR     s8, sp, 8
    STR     s9, sp, 9
    STR     s10, sp, 10
    STR     s11, sp, 11
    STR     ra, sp, 12
    STR     gp, sp, 13
    STR     tp, sp, 14

    // Publish both sides of the handoff through the CPU area bound to the
    // trusted kernel current header.
    LDR_BYTE t0, tp, %lo(__AX_CPU_TASK_CPU_BASE_OFFSET)
    STR_BYTE sp, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {kernel_stack_pointer_offset})
    STR_BYTE a0, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {user_trap_frame_offset})
    mv      sp, a0

.Ltrap_return:
    TRAP_RESTORE_EXTRA_CSRS
    LDR     t0, sp, 32
    LDR     t1, sp, 33
    TRAP_CSRW_EPC t0
    TRAP_CSRW_STATUS t1

    TRAP_BRANCH_IF_NOT_KERNEL t1, t2, .Lrestore_user_context
    // Kernel return retains canonical scratch=0 and restores kernel gp/tp.
    TRAP_CSRW_SCRATCH zero
    RESTORE_KERNEL_CONTEXT
    j       .Lrestore_context_done
.Lrestore_user_context:
    // Publish trusted kernel tp to the scratch CSR before user tp is restored.
    TRAP_CSRW_SCRATCH tp
    RESTORE_USER_CONTEXT
.Lrestore_context_done:
    LDR     sp, sp, 2
    TRAP_RETURN
