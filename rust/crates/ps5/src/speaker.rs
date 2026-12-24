// SPDX-License-Identifier: GPL-3.0-or-later
//! The sound of the console, on a thread of its own.
use alloc::{boxed::Box, sync::Arc};
use app::Fill;
use core::ffi::{c_int, c_void};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Main = unsafe extern "C" fn(*mut c_void) -> *mut c_void;

unsafe extern "C" {
    fn sceAudioOutInit() -> c_int;
    fn sceAudioOutOpen(
        user: i32,
        kind: i32,
        index: i32,
        frames: u32,
        rate: u32,
        format: i32,
    ) -> c_int;
    fn sceAudioOutOutput(port: i32, frames: *const c_void) -> c_int;
    fn sceAudioOutClose(port: i32) -> c_int;
    fn sceKernelUsleep(microseconds: u32) -> c_int;
    fn pthread_create(
        thread: *mut *mut c_void,
        attributes: *const c_void,
        main: Main,
        argument: *mut c_void,
    ) -> c_int;
    fn pthread_join(thread: *mut c_void, result: *mut *mut c_void) -> c_int;
}

/// Frames that the console takes at once.
const GRAIN: usize = 256;
const SYSTEM_USER: i32 = 0xff;
const MAIN_PORT: i32 = 0;
const STEREO_16: i32 = 1;
/// The title's start may have done it, which is fine.
const ALREADY_INITIALISED: i32 = 0x8026_000e_u32 as i32;

/// The console wants its samples at such an address.
#[repr(align(64))]
struct Grain([[i16; 2]; GRAIN]);

/// What both threads see.
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Grains that the console took and refused.
    played: AtomicU32,
    refused: AtomicU32,
}

/// What the thread owns.
struct Job {
    port: i32,
    shared: Arc<Shared>,
    fill: Fill,
}

/// A sound that plays until this is dropped.
pub struct Speaker {
    port: i32,
    shared: Arc<Shared>,
    thread: *mut c_void,
}

unsafe extern "C" fn run(job: *mut c_void) -> *mut c_void {
    // `Speaker::open` gave it away.
    let mut job = unsafe { Box::from_raw(job.cast::<Job>()) };
    let mut grain = Grain([[0; 2]; GRAIN]);
    while !job.shared.stop.load(Ordering::Relaxed) {
        (job.fill)(&mut grain.0);
        // This waits until the grain has its turn, which sets the pace.
        if unsafe { sceAudioOutOutput(job.port, grain.0.as_ptr().cast()) } < 0 {
            job.shared.refused.fetch_add(1, Ordering::Relaxed);
            unsafe { sceKernelUsleep(5000) };
        } else {
            job.shared.played.fetch_add(1, Ordering::Relaxed);
        }
    }
    // Nothing means: wait until the last grain was heard.
    unsafe { sceAudioOutOutput(job.port, core::ptr::null()) };
    core::ptr::null_mut()
}

impl Speaker {
    /// Plays what `fill` makes, or says which call failed and with what code.
    pub fn open(fill: Fill) -> Result<Self, (&'static str, i32)> {
        let status = unsafe { sceAudioOutInit() };
        if status < 0 && status != ALREADY_INITIALISED {
            return Err(("sceAudioOutInit", status));
        }
        let frames = GRAIN as u32;
        let port = unsafe { sceAudioOutOpen(SYSTEM_USER, MAIN_PORT, 0, frames, 48_000, STEREO_16) };
        if port < 0 {
            return Err(("sceAudioOutOpen", port));
        }
        let shared = Arc::<Shared>::default();
        let job = Box::into_raw(Box::new(Job {
            port,
            shared: shared.clone(),
            fill,
        }));
        let mut thread = core::ptr::null_mut();
        let status = unsafe { pthread_create(&mut thread, core::ptr::null(), run, job.cast()) };
        if status != 0 {
            // No thread received the job.
            unsafe {
                drop(Box::from_raw(job));
                sceAudioOutClose(port);
            }
            return Err(("pthread_create", status));
        }
        Ok(Self {
            port,
            shared,
            thread,
        })
    }

    /// Seconds that were heard, and how often the console refused some.
    pub fn report(&self) -> (f32, u32) {
        let played = self.shared.played.load(Ordering::Relaxed);
        let refused = self.shared.refused.load(Ordering::Relaxed);
        (played as f32 * GRAIN as f32 / 48_000.0, refused)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        unsafe {
            pthread_join(self.thread, core::ptr::null_mut());
            sceAudioOutClose(self.port);
        }
    }
}
