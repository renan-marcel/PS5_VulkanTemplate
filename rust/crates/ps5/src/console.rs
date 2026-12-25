// SPDX-License-Identifier: GPL-3.0-or-later
//! Log, files, time and controller of the console.
use crate::{speaker::Speaker, threads};
use alloc::{boxed::Box, ffi::CString, format, vec::Vec};
use app::{
    Fill, Platform,
    crew::{Crew, Handle},
    input::PadSample,
};
use core::cell::Cell;
use core::ffi::{CStr, c_char, c_int, c_long, c_void};
use core::fmt;

unsafe extern "C" {
    fn ps5_klog_capture_stderr(prefix: *const c_char) -> c_int;
    fn sceKernelDebugOutText(channel: c_int, text: *const c_char) -> c_int;
    fn sceKernelUsleep(microseconds: u32) -> c_int;
    fn sceSystemServiceHideSplashScreen() -> c_int;
    fn sceSystemServiceLoadExec(path: *const c_char, arguments: *const *const c_char) -> c_int;
    fn sceUserServiceInitialize(options: *const c_void) -> c_int;
    fn sceUserServiceGetInitialUser(user: *mut i32) -> c_int;
    fn scePadInit() -> c_int;
    fn scePadOpen(user: i32, kind: i32, index: i32, options: *const c_void) -> c_int;
    fn scePadGetHandle(user: i32, kind: i32, index: i32) -> c_int;
    fn scePadRead(handle: i32, samples: *mut PadSample, capacity: i32) -> c_int;
    fn scePadSetVibrationMode(handle: i32, mode: i32) -> c_int;
    fn scePadSetVibration(handle: i32, motors: *const [u8; 2]) -> c_int;
    fn scePadSetLightBar(handle: i32, color: *const [u8; 4]) -> c_int;
    fn scePadResetLightBar(handle: i32) -> c_int;
    fn scePadClose(handle: i32) -> c_int;
    fn clock_gettime(clock: c_int, time: *mut [i64; 2]) -> c_int;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fflush(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
    fn fread(to: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fwrite(from: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fseek(file: *mut c_void, offset: c_long, origin: c_int) -> c_int;
    fn ftell(file: *mut c_void) -> c_long;
    fn mkdir(path: *const c_char, mode: u16) -> c_int;
    fn remove(path: *const c_char) -> c_int;
}

const CLOCK_MONOTONIC: c_int = 4;
/// The motors of the controller turn only in this mode.
const TWO_MOTORS: i32 = 2;
const SEEK_SET: c_int = 0;
const SEEK_END: c_int = 2;
const PREFIX: &CStr = c"[Vulkan Rust Samples] ";

/// Write one line to the kernel log.
pub fn print(line: fmt::Arguments<'_>) {
    let prefix = PREFIX.to_str().unwrap_or_default();
    // A line with a zero byte cannot be shown.
    if let Ok(text) = CString::new(format!("{prefix}{line}\n")) {
        unsafe { sceKernelDebugOutText(0, text.as_ptr()) };
    }
}

/// Ask the shell to close the title, and wait for it.
pub fn leave() -> ! {
    unsafe { sceSystemServiceLoadExec(c"exit".as_ptr(), core::ptr::null()) };
    loop {
        unsafe { sceKernelUsleep(100_000) };
    }
}

/// The console, with the first user's controller.
pub struct Console {
    pad: Option<i32>,
    /// Copy of the log for test runs, because the kernel log may be out of reach.
    report: Option<File>,
    speaker: Cell<Option<Speaker>>,
}

impl Console {
    pub fn open() -> Self {
        // The driver writes its messages to the standard error.
        let captured = unsafe { ps5_klog_capture_stderr(PREFIX.as_ptr()) };
        let splash = unsafe { sceSystemServiceHideSplashScreen() };
        print(format_args!(
            "starts, driver messages {captured}, splash {splash}"
        ));
        let pad = open_pad();
        match pad {
            Ok(handle) => print(format_args!("controller {handle}")),
            Err(code) => print(format_args!("no controller: {code:#010x}")),
        }
        Self {
            pad: pad.ok(),
            report: None,
            speaker: Cell::new(None),
        }
    }

    /// Make the controller obey [`Platform::vibrate`].
    pub fn prepare_vibration(&self) {
        if let Some(handle) = self.pad {
            let status = unsafe { scePadSetVibrationMode(handle, TWO_MOTORS) };
            self.log(format_args!("vibration mode: {status:#x}"));
        }
    }

    /// Read a file and delete it: the next start does not find it again.
    pub fn take(&self, path: &str) -> Option<Vec<u8>> {
        let bytes = self.read(path)?;
        let name = full(path)?;
        // SAFETY: the name ends with a zero and outlives the call.
        if unsafe { remove(name.as_ptr()) } != 0 {
            self.log(format_args!(
                "{path} stays, and the next start reads it again"
            ));
        }
        Some(bytes)
    }

    /// Copy the log to `test-results.txt` from here on.
    pub fn start_report(&mut self) {
        self.report = File::open("test-results.txt", c"wb");
        if self.report.is_none() {
            print(format_args!("no test-results.txt"));
        }
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        if let Some(handle) = self.pad {
            unsafe { scePadClose(handle) };
        }
    }
}

fn open_pad() -> Result<i32, i32> {
    let mut user = -1;
    // Fails if another part of the title did it already, which is fine.
    unsafe { sceUserServiceInitialize(core::ptr::null()) };
    for code in unsafe { [sceUserServiceGetInitialUser(&mut user), scePadInit()] } {
        if code < 0 {
            return Err(code);
        }
    }
    let mut handle = -1;
    // A title can start before the service knows the controller.
    for _ in 0..10 {
        handle = unsafe { scePadOpen(user, 0, 0, core::ptr::null()) };
        if handle >= 0 {
            return Ok(handle);
        }
        unsafe { sceKernelUsleep(100_000) };
    }
    // The title may hold it already.
    match unsafe { scePadGetHandle(user, 0, 0) } {
        open if open >= 0 => Ok(open),
        _ => Err(handle),
    }
}

/// Where a file of the title's folder is.
fn full(path: &str) -> Option<CString> {
    CString::new(format!("/app0/{path}")).ok()
}

/// An open file.
struct File(*mut c_void);

impl File {
    fn open(path: &str, mode: &CStr) -> Option<Self> {
        let path = full(path)?;
        let file = unsafe { fopen(path.as_ptr(), mode.as_ptr()) };
        (!file.is_null()).then_some(Self(file))
    }

    fn write(&self, bytes: &[u8]) -> bool {
        let written = unsafe { fwrite(bytes.as_ptr().cast(), 1, bytes.len(), self.0) };
        written == bytes.len()
    }

    /// Close it and report whether everything was written.
    fn close(self) -> bool {
        let status = unsafe { fclose(self.0) };
        core::mem::forget(self);
        status == 0
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe { fclose(self.0) };
    }
}

/// Monotonic nanoseconds.
fn now() -> u64 {
    let mut time = [0; 2];
    unsafe { clock_gettime(CLOCK_MONOTONIC, &mut time) };
    time[0] as u64 * 1_000_000_000 + time[1] as u64
}

impl Platform for Console {
    fn clock(&self) -> Option<fn() -> u64> {
        Some(now)
    }

    fn crew(&self, size: usize) -> Option<Box<dyn Crew>> {
        threads::crew(size)
    }

    fn sleep(&self, nanoseconds: u64) {
        let time = (nanoseconds / 1000).min(u32::MAX.into());
        unsafe { sceKernelUsleep(time as u32) };
    }

    fn patrol(&self, look: app::Patrol) -> Option<Box<dyn Handle>> {
        threads::patrol(look)
    }

    fn log(&self, line: fmt::Arguments<'_>) {
        print(line);
        if let Some(file) = &self.report {
            // Flushed at once, so a crash does not lose it.
            file.write(format!("{line}\n").as_bytes());
            unsafe { fflush(file.0) };
        }
    }

    fn now(&self) -> u64 {
        now()
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let file = File::open(path, c"rb")?;
        let size = unsafe {
            if fseek(file.0, 0, SEEK_END) != 0 {
                return None;
            }
            let size = usize::try_from(ftell(file.0)).ok()?;
            if fseek(file.0, 0, SEEK_SET) != 0 {
                return None;
            }
            size
        };
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).ok()?;
        bytes.resize(size, 0);
        let read = unsafe { fread(bytes.as_mut_ptr().cast(), 1, size, file.0) };
        (read == size).then_some(bytes)
    }

    fn write(&self, path: &str, bytes: &[u8]) -> bool {
        if let Some((folder, _)) = path.rsplit_once('/')
            && let Ok(folder) = CString::new(format!("/app0/{folder}"))
        {
            // It may exist. Opening the file tells if it does not.
            unsafe { mkdir(folder.as_ptr(), 0o777) };
        }
        let Some(file) = File::open(path, c"wb") else {
            return false;
        };
        let written = file.write(bytes);
        file.close() && written
    }

    fn pad(&self, samples: &mut [PadSample]) -> usize {
        let Some(handle) = self.pad else { return 0 };
        // The console returns at most 64 samples.
        let capacity = samples.len().min(64) as i32;
        let count = unsafe { scePadRead(handle, samples.as_mut_ptr(), capacity) };
        usize::try_from(count).unwrap_or(0)
    }

    fn play(&self, fill: Fill) -> bool {
        // The port of an older sound must close first.
        self.speaker.set(None);
        match Speaker::open(fill) {
            Ok(speaker) => {
                self.speaker.set(Some(speaker));
                true
            }
            Err((what, code)) => {
                print(format_args!("no sound: {what} {code:#010x}"));
                false
            }
        }
    }

    fn vibrate(&self, motors: [u8; 2]) {
        if let Some(handle) = self.pad {
            let status = unsafe { scePadSetVibration(handle, &motors) };
            if status < 0 {
                self.log(format_args!("no vibration: {status:#010x}"));
            }
        }
    }

    fn light(&self, color: Option<[u8; 3]>) {
        let Some(handle) = self.pad else { return };
        let status = match color {
            Some([r, g, b]) => unsafe { scePadSetLightBar(handle, &[r, g, b, 0]) },
            None => unsafe { scePadResetLightBar(handle) },
        };
        if status < 0 {
            self.log(format_args!("no light: {status:#010x}"));
        }
    }

    fn quiet(&self) {
        if let Some(speaker) = self.speaker.take() {
            let (seconds, refused) = speaker.report();
            self.log(format_args!("{seconds:.1} s of sound, {refused} refused"));
        }
        self.vibrate([0; 2]);
        self.light(None);
    }
}
