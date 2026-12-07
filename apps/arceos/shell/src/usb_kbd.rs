//! USB HID Boot Keyboard background listener feeding keystrokes into ArceOS console stdin.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use ax_driver::usb::{PlatformUsbHost, UsbHostIrqHandler};
use ax_runtime::{
    hal::irq::{
        AutoEnable, IrqRequest, IrqReturn, ShareMode, enable_irq, free_irq, in_irq_context,
        request_irq,
    },
    irq::{FixedIrqWorkerSignal, resolve_binding_irq},
};
use crab_usb::{
    DeviceInfo, Event,
    usb_if::{
        descriptor::{Class, EndpointType},
        endpoint::TransferRequest,
        transfer::Direction,
    },
};
use rdrive::{DeviceGuard, DriverGeneric};

const DRIVER_NAME: &str = "usb-esp32p4-dwc2";

/// Spawns a background thread that initializes the ESP32-P4 USB 2.0 OTG HS host
/// and forwards USB HID keyboard presses into the ArceOS shell stdin queue.
pub fn spawn() {
    let _ = std::thread::Builder::new()
        .name("usb-kbd".into())
        .spawn(|| {
            ax_runtime::task::executor::block_on(run_keyboard_loop());
        });
}

struct IrqWork {
    signal: FixedIrqWorkerSignal,
    stopping: AtomicBool,
}

async fn run_keyboard_loop() {
    let devices = rdrive::get_list::<PlatformUsbHost>();
    let Some(host_dev) = devices.into_iter().find(|dev| {
        dev.lock()
            .map(|guard| guard.name() == DRIVER_NAME)
            .unwrap_or(false)
    }) else {
        return;
    };

    let Ok(mut host) = host_dev.lock() else {
        return;
    };

    if host.disable_irq().is_err() {
        return;
    }
    let Some((binding, handler)) = host.take_binding_irq_handler() else {
        return;
    };
    let Ok(irq) = resolve_binding_irq(binding) else {
        return;
    };

    let handler = Arc::new(handler);
    let work = Arc::new(IrqWork {
        signal: FixedIrqWorkerSignal::new(),
        stopping: AtomicBool::new(false),
    });

    let worker_handler = handler.clone();
    let worker_work = work.clone();
    if std::thread::Builder::new()
        .name("usb-events".into())
        .spawn(move || service_usb_irqs(&worker_handler, &worker_work))
        .is_err()
    {
        return;
    }

    let irq_work = work.clone();
    let request = IrqRequest::new(move |_| {
        if handler.acknowledge_irq() {
            irq_work.signal.notify();
            IrqReturn::Handled
        } else {
            IrqReturn::Unhandled
        }
    })
    .share_mode(ShareMode::Shared)
    .auto_enable(AutoEnable::No);

    let Ok(irq_handle) = request_irq(irq, request) else {
        work.stopping.store(true, Ordering::Release);
        work.signal.notify();
        return;
    };

    if host.host_mut().init().await.is_err()
        || enable_irq(irq_handle).is_err()
        || host.enable_irq().is_err()
    {
        let _ = free_irq(irq_handle);
        work.stopping.store(true, Ordering::Release);
        work.signal.notify();
        return;
    }

    log::info!("USB HID keyboard host ready (plug keyboard into USB-OTG port)");

    loop {
        match host.host_mut().probe_devices().await {
            Ok(probed) => {
                for dev in probed.connected {
                    let vid = dev.vendor_id();
                    let pid = dev.product_id();
                    let Some(info) = dev.into_device_info() else {
                        continue;
                    };
                    if let Some((iface, alt, ep)) = find_hid_keyboard_interface(&info) {
                        log::info!(
                            "USB HID keyboard connected: vid={vid:04x} pid={pid:04x} \
                             iface={iface} ep={ep:#x}"
                        );
                        run_keyboard_session(&mut host, &info, iface, alt, ep).await;
                        log::info!("USB HID keyboard disconnected: vid={vid:04x} pid={pid:04x}");
                    } else {
                        log::info!(
                            "USB device connected (no HID boot keyboard): vid={vid:04x} \
                             pid={pid:04x}"
                        );
                    }
                }
            }
            Err(err) => {
                log::warn!("USB probe_devices error: {err:?}");
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn service_usb_irqs(handler: &UsbHostIrqHandler, work: &IrqWork) {
    loop {
        if work.signal.wait().is_err() || work.stopping.load(Ordering::Acquire) {
            return;
        }
        assert!(
            !in_irq_context(),
            "USB event draining requires task context"
        );
        let mut exhausted = true;
        for _ in 0..32 {
            if matches!(handler.drain_event(), Event::Nothing) {
                exhausted = false;
                break;
            }
        }
        if exhausted {
            work.signal.notify();
            std::thread::yield_now();
        } else if !work.stopping.load(Ordering::Acquire) {
            handler.rearm_irq();
        }
    }
}

fn find_hid_keyboard_interface(info: &DeviceInfo) -> Option<(u8, u8, u8)> {
    // Prefer standard HID Boot Keyboard (class=3, subclass=1, protocol=1).
    for config in info.configurations() {
        for iface in &config.interfaces {
            let alt = iface.first_alt_setting();
            if matches!(alt.class(), Class::Hid) && alt.subclass == 1 && alt.protocol == 1 {
                for ep in &alt.endpoints {
                    if matches!(ep.transfer_type, EndpointType::Interrupt)
                        && matches!(ep.direction, Direction::In)
                    {
                        return Some((alt.interface_number, alt.alternate_setting, ep.address));
                    }
                }
            }
        }
    }
    None
}

async fn run_keyboard_session(
    host: &mut DeviceGuard<PlatformUsbHost>,
    info: &DeviceInfo,
    iface: u8,
    alt: u8,
    ep_addr: u8,
) {
    let Ok(mut device) = host.host_mut().open_device(info).await else {
        return;
    };
    let Ok(session) = device.claim_interface(iface, alt).await else {
        return;
    };
    let Ok(endpoint) = session.endpoint(ep_addr) else {
        return;
    };

    let mut prev_keys = [0u8; 6];
    let mut caps_lock = false;

    loop {
        let mut report = [0u8; 8];
        let transfer = match endpoint
            .wait(TransferRequest::interrupt_in(&mut report))
            .await
        {
            Ok(t) => t,
            Err(_) => break,
        };
        if transfer.actual_length < 8 {
            continue;
        }

        let mods = report[0];
        let shift = (mods & 0x22) != 0; // Left or Right Shift
        let ctrl = (mods & 0x11) != 0; // Left or Right Ctrl
        let keys = &report[2..8];

        // Ignore rollover error reports (`0x01` in all slots).
        if keys[0] == 0x01 {
            continue;
        }

        for &code in keys {
            if code == 0 || prev_keys.contains(&code) {
                continue;
            }
            if code == 0x39 {
                caps_lock = !caps_lock;
                continue;
            }
            if let Some(byte) = hid_scancode_to_ascii(code, shift, caps_lock, ctrl) {
                ax_std::os::arceos::api::stdio::ax_console_inject_input_bytes(&[byte]);
            }
        }
        prev_keys.copy_from_slice(keys);
    }
}

/// Converts a USB HID Boot Keyboard usage code into an ASCII byte for the shell.
fn hid_scancode_to_ascii(code: u8, shift: bool, caps: bool, ctrl: bool) -> Option<u8> {
    if (0x04..=0x1d).contains(&code) {
        let offset = code - 0x04;
        if ctrl {
            return Some(offset + 1); // Ctrl+A..Ctrl+Z -> 0x01..0x1A
        }
        let upper = shift ^ caps;
        return Some(if upper { b'A' + offset } else { b'a' + offset });
    }
    let ch = match code {
        0x1e => {
            if shift {
                b'!'
            } else {
                b'1'
            }
        }
        0x1f => {
            if shift {
                b'@'
            } else {
                b'2'
            }
        }
        0x20 => {
            if shift {
                b'#'
            } else {
                b'3'
            }
        }
        0x21 => {
            if shift {
                b'$'
            } else {
                b'4'
            }
        }
        0x22 => {
            if shift {
                b'%'
            } else {
                b'5'
            }
        }
        0x23 => {
            if shift {
                b'^'
            } else {
                b'6'
            }
        }
        0x24 => {
            if shift {
                b'&'
            } else {
                b'7'
            }
        }
        0x25 => {
            if shift {
                b'*'
            } else {
                b'8'
            }
        }
        0x26 => {
            if shift {
                b'('
            } else {
                b'9'
            }
        }
        0x27 => {
            if shift {
                b')'
            } else {
                b'0'
            }
        }
        0x28 | 0x58 => b'\n', // Enter / Keypad Enter
        0x29 => 0x1b,         // Escape
        0x2a => 0x08,         // Backspace
        0x2b => b'\t',        // Tab
        0x2c => b' ',         // Space
        0x2d => {
            if shift {
                b'_'
            } else {
                b'-'
            }
        }
        0x2e => {
            if shift {
                b'+'
            } else {
                b'='
            }
        }
        0x2f => {
            if shift {
                b'{'
            } else {
                b'['
            }
        }
        0x30 => {
            if shift {
                b'}'
            } else {
                b']'
            }
        }
        0x31 => {
            if shift {
                b'|'
            } else {
                b'\\'
            }
        }
        0x33 => {
            if shift {
                b':'
            } else {
                b';'
            }
        }
        0x34 => {
            if shift {
                b'"'
            } else {
                b'\''
            }
        }
        0x35 => {
            if shift {
                b'~'
            } else {
                b'`'
            }
        }
        0x36 => {
            if shift {
                b'<'
            } else {
                b','
            }
        }
        0x37 => {
            if shift {
                b'>'
            } else {
                b'.'
            }
        }
        0x38 => {
            if shift {
                b'?'
            } else {
                b'/'
            }
        }
        0x54 => b'/',                        // Keypad /
        0x55 => b'*',                        // Keypad *
        0x56 => b'-',                        // Keypad -
        0x57 => b'+',                        // Keypad +
        0x59..=0x61 => b'1' + (code - 0x59), // Keypad 1..9
        0x62 => b'0',                        // Keypad 0
        0x63 => b'.',                        // Keypad .
        _ => return None,
    };
    Some(ch)
}
