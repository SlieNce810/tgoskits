#[cfg(any(
    all(target_arch = "x86_64", feature = "acpi"),
    all(target_arch = "loongarch64", any(feature = "fdt", feature = "acpi")),
    all(any(target_arch = "aarch64", target_arch = "riscv64"), feature = "fdt")
))]
use log::{debug, info};
#[cfg(any(
    all(target_arch = "x86_64", feature = "acpi"),
    all(target_arch = "loongarch64", any(feature = "fdt", feature = "acpi")),
    all(any(target_arch = "aarch64", target_arch = "riscv64"), feature = "fdt")
))]
use rdrive::probe::OnProbeError;

#[cfg(all(target_arch = "x86_64", feature = "acpi"))]
mod cmos;
#[cfg(any(test, all(target_arch = "x86_64", feature = "acpi")))]
mod cmos_decode;
#[cfg(any(
    test,
    all(target_arch = "x86_64", feature = "acpi"),
    all(target_arch = "loongarch64", any(feature = "fdt", feature = "acpi")),
    all(target_arch = "riscv64", feature = "fdt")
))]
mod datetime;
#[cfg(all(feature = "fdt", any(target_arch = "aarch64", target_arch = "riscv64")))]
mod fdt;
#[cfg(all(feature = "fdt", target_arch = "riscv64"))]
mod goldfish;
#[cfg(all(target_arch = "loongarch64", any(feature = "fdt", feature = "acpi")))]
mod loongson;
#[cfg(any(
    test,
    all(target_arch = "loongarch64", any(feature = "fdt", feature = "acpi"))
))]
mod loongson_decode;
#[cfg(all(feature = "fdt", target_arch = "aarch64"))]
mod pl031;
#[cfg(all(feature = "fdt", target_arch = "riscv64"))]
mod starfive;
#[cfg(any(test, all(target_arch = "riscv64", feature = "fdt")))]
mod starfive_decode;

#[cfg(any(
    all(target_arch = "x86_64", feature = "acpi"),
    all(target_arch = "loongarch64", any(feature = "fdt", feature = "acpi")),
    all(any(target_arch = "aarch64", target_arch = "riscv64"), feature = "fdt")
))]
fn init_epoch_offset(node_name: &str, unix_timestamp: u64) -> Result<(), OnProbeError> {
    if unix_timestamp == 0 {
        return Err(OnProbeError::other(alloc::format!(
            "[{node_name}] returned zero unix timestamp"
        )));
    }

    let epoch_time_nanos = unix_timestamp * 1_000_000_000;
    if axklib::time::try_init_epoch_offset(epoch_time_nanos) {
        info!("Initialized wall clock from {node_name}");
    } else {
        debug!("Skipping RTC {node_name} because epoch offset is already initialized",);
    }

    Ok(())
}
