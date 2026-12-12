use ax_plat::irq::*;
use somehal::{
    arch::{
        sdmmc,
        usb_otg::{self, USB_OTG_VECTOR},
    },
    console::{self, UART0_VECTOR},
    smp::{self, IPI_VECTOR},
    timer::{self, VECTOR},
};

use super::{MAX_CPUS, Machine};

const TIMER: IrqId = IrqId::new(IrqDomainId(0), HwIrq(VECTOR as u32));
const IPI: IrqId = IrqId::new(IrqDomainId(0), HwIrq(IPI_VECTOR as u32));
pub(super) const UART0: IrqId = IrqId::new(IrqDomainId(0), HwIrq(UART0_VECTOR as u32));
const USB_OTG: IrqId = IrqId::new(IrqDomainId(0), HwIrq(USB_OTG_VECTOR as u32));
const SDMMC: IrqId = IrqId::new(IrqDomainId(0), HwIrq(sdmmc::SDMMC_VECTOR as u32));
const RISCV_CLIC_EXCCODE_MASK: usize = 0xfff;

unsafe fn set_sdmmc_irq_enabled(arg: *mut ()) {
    sdmmc::set_irq_enabled(!arg.is_null());
}

#[ax_plat::impl_plat_interface]
impl ax_plat::irq::IrqIf for Machine {
    fn prepare(_vector: TrapVector) {}

    fn init_boot_irqs(cpu_id: usize) -> Result<(), IrqError> {
        if cpu_id >= MAX_CPUS {
            return Err(IrqError::InvalidCpu);
        }
        smp::init_local_ipi(cpu_id);
        console::init_irq(cpu_id);
        usb_otg::init_irq(cpu_id);
        sdmmc::init_irq(cpu_id);
        Ok(())
    }

    #[cfg(feature = "smp")]
    fn init_secondary_boot_irqs(cpu_id: usize) -> Result<(), IrqError> {
        if cpu_id == 0 || cpu_id >= MAX_CPUS {
            return Err(IrqError::InvalidCpu);
        }
        smp::init_local_ipi(cpu_id);
        console::init_secondary_irq(cpu_id);
        usb_otg::init_secondary_irq(cpu_id);
        Ok(())
    }

    fn set_enable(irq: IrqId, enabled: bool) -> Result<(), IrqError> {
        if irq == TIMER {
            timer::set_irq_enabled(enabled);
            return Ok(());
        }
        if irq == IPI {
            smp::set_ipi_enabled(enabled);
            return Ok(());
        }
        if irq == UART0 {
            console::set_clic_irq_enabled(enabled);
            return Ok(());
        }
        if irq == USB_OTG {
            usb_otg::set_clic_irq_enabled(enabled);
            return Ok(());
        }
        if irq == SDMMC {
            if smp::current_core_id() == 0 {
                sdmmc::set_irq_enabled(enabled);
                return Ok(());
            }
            let arg = if enabled {
                core::ptr::NonNull::<()>::dangling().as_ptr()
            } else {
                core::ptr::null_mut()
            };
            // SAFETY: The callback only tests the sentinel and modifies hart 0's CLIC.
            return unsafe { run_on_cpu_sync(CpuId(0), set_sdmmc_irq_enabled, arg) };
        }
        Err(IrqError::InvalidIrq)
    }

    fn set_trigger(irq: IrqId, trigger: IrqTrigger) -> Result<(), IrqError> {
        if (irq == TIMER || irq == IPI || irq == UART0 || irq == USB_OTG || irq == SDMMC)
            && trigger == IrqTrigger::Level
        {
            Ok(())
        } else {
            Err(IrqError::Unsupported)
        }
    }

    fn set_affinity(irq: IrqId, affinity: IrqAffinity) -> Result<(), IrqError> {
        if irq == SDMMC {
            // The controller has one hardware queue owned by the boot hart.
            return match affinity {
                IrqAffinity::Any | IrqAffinity::Fixed(CpuId(0)) => Ok(()),
                IrqAffinity::Fixed(_) => Err(IrqError::Unsupported),
            };
        }
        if irq != TIMER && irq != IPI && irq != UART0 && irq != USB_OTG {
            return Err(IrqError::Unsupported);
        }
        match affinity {
            IrqAffinity::Any => Ok(()),
            IrqAffinity::Fixed(CpuId(cpu)) if cpu < MAX_CPUS => {
                if irq == UART0 {
                    console::route_irq_to_core(cpu, MAX_CPUS);
                } else if irq == USB_OTG {
                    usb_otg::route_irq_to_core(cpu, MAX_CPUS);
                }
                Ok(())
            }
            IrqAffinity::Fixed(_) => Err(IrqError::Unsupported),
        }
    }

    fn handle(vector: TrapVector, origin: IrqOrigin) -> Option<IrqId> {
        let line = vector.0 & RISCV_CLIC_EXCCODE_MASK;
        if line == timer::CHECKPOINT_VECTOR {
            timer::handle_checkpoint();
            return Some(IrqId::new(IrqDomainId(0), HwIrq(line as u32)));
        }
        let cpu = CpuId(smp::current_core_id());
        if line == IPI_VECTOR {
            dispatch_ipi_irq_on(IPI, cpu, origin, || smp::clear_ipi(cpu.0));
            return Some(IPI);
        }
        if line == VECTOR {
            dispatch_irq_on(TIMER, cpu, origin);
            return Some(TIMER);
        }
        if line == UART0_VECTOR {
            dispatch_irq_on(UART0, cpu, origin);
            return Some(UART0);
        }
        if line == USB_OTG_VECTOR {
            dispatch_irq_on(USB_OTG, cpu, origin);
            return Some(USB_OTG);
        }
        if line == sdmmc::SDMMC_VECTOR {
            dispatch_irq_on(SDMMC, cpu, origin);
            return Some(SDMMC);
        }
        None
    }

    fn send_ipi(irq_num: IrqId, target: IpiTarget) -> Result<(), IrqError> {
        if irq_num != IPI {
            return Err(IrqError::InvalidIrq);
        }
        let dest = match target {
            IpiTarget::Current => smp::current_core_id(),
            IpiTarget::Cpu(cpu) => {
                if cpu.0 >= MAX_CPUS {
                    return Err(IrqError::InvalidCpu);
                }
                if !ax_plat::irq::is_cpu_online(cpu.0) {
                    return Err(IrqError::CpuOffline);
                }
                cpu.0
            }
        };
        smp::send_ipi(dest);
        Ok(())
    }

    fn ipi_irq() -> IrqId {
        IPI
    }

    fn resolve_source(source: IrqSource) -> Result<IrqId, IrqError> {
        match source {
            IrqSource::ControllerLine { domain, hwirq } => {
                let id = IrqId::new(domain, hwirq);
                if id == TIMER || id == IPI || id == UART0 || id == SDMMC {
                    Ok(id)
                } else {
                    Err(IrqError::NotFound)
                }
            }
            _ => Err(IrqError::NotFound),
        }
    }

    fn resolve_percpu(hwirq: HwIrq) -> Result<IrqId, IrqError> {
        if hwirq == TIMER.hwirq {
            Ok(TIMER)
        } else if hwirq == IPI.hwirq {
            Ok(IPI)
        } else {
            Err(IrqError::NotFound)
        }
    }
}
