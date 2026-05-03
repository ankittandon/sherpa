//! Push-to-talk global hotkey via NSEvent's flagsChanged monitor.
//!
//! Adapted from Fluent (which has been working well there). One hotkey only,
//! configurable. Calls `on_press` when the modifier+device key goes down and
//! `on_release` when it goes back up.
//!
//! Why NSEvent and not Tauri's globalShortcut plugin? globalShortcut fires
//! on key activation but doesn't give you press/release granularity, which
//! we need for hold-to-talk.

use objc2::msg_send;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct HotkeyInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub modifier_flag: u64,
    pub device_flag: u64,
}

/// Set of supported hotkey identifiers. Add more by extending this table.
pub const HOTKEYS: &[HotkeyInfo] = &[
    HotkeyInfo {
        id: "left_control",
        label: "Left Control",
        // NSEventModifierFlagControl = 1 << 18
        modifier_flag: 1 << 18,
        // 0x0001 = device-dependent flag for left control
        device_flag: 0x0001,
    },
    HotkeyInfo {
        id: "right_control",
        label: "Right Control",
        modifier_flag: 1 << 18,
        device_flag: 0x2000,
    },
    HotkeyInfo {
        id: "left_option",
        label: "Left Option",
        // NSEventModifierFlagOption = 1 << 19
        modifier_flag: 1 << 19,
        device_flag: 0x0020,
    },
    HotkeyInfo {
        id: "right_option",
        label: "Right Option",
        modifier_flag: 1 << 19,
        device_flag: 0x0040,
    },
    HotkeyInfo {
        id: "fn_key",
        label: "Fn",
        // NSEventModifierFlagFunction = 1 << 23
        modifier_flag: 1 << 23,
        device_flag: 0,
    },
];

pub fn hotkey_index(id: &str) -> usize {
    HOTKEYS.iter().position(|h| h.id == id).unwrap_or(0)
}

pub struct Hotkey {
    pressed: Arc<AtomicBool>,
    index: Arc<AtomicUsize>,
}

impl Hotkey {
    pub fn new(initial_id: &str) -> Self {
        Self {
            pressed: Arc::new(AtomicBool::new(false)),
            index: Arc::new(AtomicUsize::new(hotkey_index(initial_id))),
        }
    }

    pub fn set_id(&self, id: &str) {
        self.index.store(hotkey_index(id), Ordering::Relaxed);
    }

    /// Install the global flagsChanged monitor. Must be called on the main
    /// thread. The press/release closures fire on the main thread too —
    /// keep them quick (post to a channel, don't block).
    pub fn install<P, R>(&self, on_press: P, on_release: R)
    where
        P: Fn() + 'static + Send,
        R: Fn() + 'static + Send,
    {
        let pressed = self.pressed.clone();
        let index = self.index.clone();

        // NSEventMaskFlagsChanged = 1 << 12
        let mask: u64 = 1 << 12;

        let block = block2::RcBlock::new(move |event: *mut objc2::runtime::AnyObject| {
            if event.is_null() { return; }
            let flags: u64 = unsafe { msg_send![event, modifierFlags] };

            let info = HOTKEYS.get(index.load(Ordering::Relaxed)).unwrap_or(&HOTKEYS[0]);

            let modifier_down = (flags & info.modifier_flag) != 0;
            let key_down = if info.device_flag != 0 {
                modifier_down && (flags & info.device_flag) != 0
            } else {
                modifier_down
            };

            let was_pressed = pressed.load(Ordering::SeqCst);
            if key_down && !was_pressed {
                pressed.store(true, Ordering::SeqCst);
                on_press();
            } else if !key_down && was_pressed {
                pressed.store(false, Ordering::SeqCst);
                on_release();
            }
        });

        unsafe {
            let _monitor: *mut objc2::runtime::AnyObject = msg_send![
                objc2::class!(NSEvent),
                addGlobalMonitorForEventsMatchingMask: mask,
                handler: &*block
            ];
        }

        log::info!("Sherpa hotkey monitor installed");
    }
}
