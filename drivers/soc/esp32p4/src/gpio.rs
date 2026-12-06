//! ESP32-P4 HP GPIO and IO_MUX basic pin control (`GPIO0..GPIO54`).

use crate::{Peripherals, regs};

/// Maximum valid HP GPIO pin index on ESP32-P4 (`0..55`).
pub const MAX_HP_GPIO: u8 = 54;

impl Peripherals {
    /// Configures an HP GPIO pin (`0..=54`) as a push-pull output driven to `high`.
    pub fn gpio_configure_output(&self, pin: u8, high: bool) {
        assert!(pin <= MAX_HP_GPIO, "invalid ESP32-P4 HP GPIO pin {pin}");

        // Release internal USB PHY pad ownership on GPIO24/25 (USJ) and GPIO26/27 (OTG).
        if pin == 24 || pin == 25 {
            let usj = self.window(regs::USB_SERIAL_JTAG_BASE, regs::USB_SERIAL_JTAG_SIZE);
            let conf0 = usj.read::<u32>(regs::USB_SERIAL_JTAG_CONF0_OFFSET);
            usj.write::<u32>(
                regs::USB_SERIAL_JTAG_CONF0_OFFSET,
                conf0 & !regs::USB_SERIAL_JTAG_USB_PAD_ENABLE,
            );
        } else if pin == 26 || pin == 27 {
            let wrap = self.window(regs::USB_WRAP_BASE, regs::USB_WRAP_SIZE);
            let conf = wrap.read::<u32>(regs::USB_WRAP_OTG_CONF_OFFSET);
            wrap.write::<u32>(
                regs::USB_WRAP_OTG_CONF_OFFSET,
                conf & !regs::USB_WRAP_USB_PAD_ENABLE,
            );
        }

        // Set initial output level before enabling the output driver to avoid glitches.
        self.gpio_set_level(pin, high);

        // Route the simple software GPIO output signal (256) to this pin.
        let gpio = self.window(regs::GPIO_BASE, regs::GPIO_SIZE);
        let func_offset = regs::GPIO_FUNC0_OUT_SEL_CFG_OFFSET + (pin as usize) * 4;
        gpio.write::<u32>(func_offset, regs::GPIO_SIG_GPIO_OUT_IDX);

        // Select GPIO function (`MCU_SEL = 1`) and default drive strength in IO_MUX.
        let iomux = self.window(regs::IO_MUX_BASE, regs::IO_MUX_SIZE);
        let pad_offset = regs::IO_MUX_GPIO0_OFFSET + (pin as usize) * 4;
        let pad = (iomux.read::<u32>(pad_offset)
            & !(regs::IO_MUX_MCU_SEL_MASK | regs::IO_MUX_FUN_IE | regs::IO_MUX_FUN_DRV_MASK))
            | (regs::IO_MUX_FUNC_GPIO << regs::IO_MUX_MCU_SEL_SHIFT)
            | (2u32 << regs::IO_MUX_FUN_DRV_SHIFT);
        iomux.write::<u32>(pad_offset, pad);

        // Enable output driver.
        if pin < 32 {
            gpio.write::<u32>(regs::GPIO_ENABLE_W1TS_OFFSET, 1u32 << pin);
        } else {
            gpio.write::<u32>(regs::GPIO_ENABLE1_W1TS_OFFSET, 1u32 << (pin - 32));
        }
    }

    /// Drives an HP GPIO output pin (`0..=54`) high or low.
    pub fn gpio_set_level(&self, pin: u8, high: bool) {
        assert!(pin <= MAX_HP_GPIO, "invalid ESP32-P4 HP GPIO pin {pin}");
        let gpio = self.window(regs::GPIO_BASE, regs::GPIO_SIZE);
        if pin < 32 {
            let offset = if high {
                regs::GPIO_OUT_W1TS_OFFSET
            } else {
                regs::GPIO_OUT_W1TC_OFFSET
            };
            gpio.write::<u32>(offset, 1u32 << pin);
        } else {
            let offset = if high {
                regs::GPIO_OUT1_W1TS_OFFSET
            } else {
                regs::GPIO_OUT1_W1TC_OFFSET
            };
            gpio.write::<u32>(offset, 1u32 << (pin - 32));
        }
    }
}
