// SPDX-License-Identifier: GPL-3.0-or-later
//! The PS5 title: its entry point and what the console lends to the samples.
#![no_std]

extern crate alloc;

mod console;
mod memory;
mod speaker;
mod threads;

use app::{Platform, Settings};
use console::Console;
use core::ffi::{c_char, c_int};
use ps5_vulkan::{Output, vk};

unsafe extern "system" {
    /// RADV, linked into the title.
    fn vk_icdGetInstanceProcAddr(
        instance: vk::Instance,
        name: *const c_char,
    ) -> vk::PFN_vkVoidFunction;
}

/// Called by the startup code. Never returns, because the console reports a
/// crash for a title that ends by itself.
#[unsafe(no_mangle)]
extern "C" fn main(_: c_int, _: *const *const c_char) -> c_int {
    let mut console = Console::open();
    // Whoever opens the title after a test finds the menu.
    let settings = match console.take("test-run.txt") {
        Some(text) => {
            console.start_report();
            Settings::parse(&text)
        }
        None => Ok(Settings::default()),
    };
    console.prepare_vibration();
    // The driver is part of the title.
    let result = settings.and_then(|settings| unsafe {
        app::run(
            vk_icdGetInstanceProcAddr,
            Output::Display,
            &console,
            &settings,
        )
    });
    match result {
        Ok(()) => console.log(format_args!("ends: status 0")),
        Err(error) => console.log(format_args!("ends: status 1, {error}")),
    }
    console::leave()
}

#[cfg(not(test))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    console::print(format_args!("ends: {info}"));
    console::leave()
}
