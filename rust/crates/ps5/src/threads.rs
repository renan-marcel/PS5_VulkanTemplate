// SPDX-License-Identifier: GPL-3.0-or-later
//! Threads of the console.
use alloc::{boxed::Box, sync::Arc};
use app::crew::{Band, Bell, Crew, Gate, Handle};
use core::{
    cell::UnsafeCell,
    ffi::{c_int, c_void},
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
};

/// The console's locks, conditions and attributes are pointers to its own
/// structures.
type Object = *mut c_void;
type Main = unsafe extern "C" fn(*mut c_void) -> *mut c_void;

unsafe extern "C" {
    fn sceKernelUsleep(microseconds: u32) -> c_int;
    fn pthread_mutex_init(lock: *mut Object, attributes: *const Object) -> c_int;
    fn pthread_mutex_lock(lock: *mut Object) -> c_int;
    fn pthread_mutex_unlock(lock: *mut Object) -> c_int;
    fn pthread_mutex_destroy(lock: *mut Object) -> c_int;
    fn pthread_cond_init(condition: *mut Object, attributes: *const Object) -> c_int;
    fn pthread_cond_wait(condition: *mut Object, lock: *mut Object) -> c_int;
    fn pthread_cond_broadcast(condition: *mut Object) -> c_int;
    fn pthread_cond_destroy(condition: *mut Object) -> c_int;
    fn pthread_attr_init(attributes: *mut Object) -> c_int;
    fn pthread_attr_setstacksize(attributes: *mut Object, size: usize) -> c_int;
    fn pthread_attr_destroy(attributes: *mut Object) -> c_int;
    fn pthread_create(
        thread: *mut *mut c_void,
        attributes: *const c_void,
        main: Main,
        argument: *mut c_void,
    ) -> c_int;
    fn pthread_join(thread: *mut c_void, result: *mut *mut c_void) -> c_int;
}

/// The driver records commands on these threads.
const STACK: usize = 1 << 20;

struct Objects {
    lock: Object,
    bells: [Object; 2],
}

/// Boxed, because waiting threads know the addresses.
struct Door(Box<UnsafeCell<Objects>>);

// These functions are made for several threads.
unsafe impl Send for Door {}
unsafe impl Sync for Door {}

impl Door {
    fn new() -> Option<Self> {
        let door = Self(Box::new(UnsafeCell::new(Objects {
            lock: null_mut(),
            bells: [null_mut(); 2],
        })));
        let none = core::ptr::null();
        // What was not made is null, and dropping leaves it alone.
        let done = unsafe {
            pthread_mutex_init(door.lock(), none) == 0
                && pthread_cond_init(door.bell(Bell::Work), none) == 0
                && pthread_cond_init(door.bell(Bell::Rest), none) == 0
        };
        done.then_some(door)
    }

    fn lock(&self) -> *mut Object {
        unsafe { &raw mut (*self.0.get()).lock }
    }

    fn bell(&self, bell: Bell) -> *mut Object {
        unsafe { &raw mut (*self.0.get()).bells[bell as usize] }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        unsafe {
            for bell in [Bell::Work, Bell::Rest].map(|bell| self.bell(bell)) {
                if !(*bell).is_null() {
                    pthread_cond_destroy(bell);
                }
            }
            if !(*self.lock()).is_null() {
                pthread_mutex_destroy(self.lock());
            }
        }
    }
}

unsafe impl Gate for Door {
    fn lock(&self) {
        unsafe { pthread_mutex_lock(Door::lock(self)) };
    }

    fn unlock(&self) {
        unsafe { pthread_mutex_unlock(Door::lock(self)) };
    }

    fn wait(&self, bell: Bell) {
        unsafe { pthread_cond_wait(self.bell(bell), Door::lock(self)) };
    }

    fn ring(&self, bell: Bell) {
        unsafe { pthread_cond_broadcast(self.bell(bell)) };
    }
}

type Work = Box<dyn FnOnce() + Send>;

unsafe extern "C" fn run(work: *mut c_void) -> *mut c_void {
    // `start` gave it away.
    let work = unsafe { Box::from_raw(work.cast::<Work>()) };
    work();
    null_mut()
}

struct Thread(*mut c_void);

impl Drop for Thread {
    fn drop(&mut self) {
        unsafe { pthread_join(self.0, null_mut()) };
    }
}

fn start(work: Work) -> Option<Thread> {
    let mut attributes = null_mut();
    if unsafe { pthread_attr_init(&mut attributes) } != 0 {
        return None;
    }
    let work = Box::into_raw(Box::new(work));
    let mut thread = null_mut();
    let status = unsafe {
        match pthread_attr_setstacksize(&mut attributes, STACK) {
            0 => pthread_create(
                &mut thread,
                (&raw const attributes).cast(),
                run,
                work.cast(),
            ),
            error => error,
        }
    };
    unsafe { pthread_attr_destroy(&mut attributes) };
    if status != 0 {
        // No thread received the work.
        drop(unsafe { Box::from_raw(work) });
        return None;
    }
    Some(Thread(thread))
}

/// A thread that runs until this is dropped.
struct Patrol {
    stop: Arc<AtomicBool>,
    /// Dropped after the sign to stop, and waits for the thread.
    _thread: Thread,
}

impl Drop for Patrol {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// See [`app::Platform::patrol`].
pub fn patrol(mut look: app::Patrol) -> Option<Box<dyn Handle>> {
    let stop = Arc::new(AtomicBool::new(false));
    let own = stop.clone();
    let main = move || {
        while !own.load(Ordering::Relaxed) {
            unsafe { sceKernelUsleep(100_000) };
            // The report belongs to the main thread.
            look(&|line| crate::console::print(format_args!("{line}")));
        }
    };
    let thread = start(Box::new(main))?;
    Some(Box::new(Patrol {
        stop,
        _thread: thread,
    }))
}

/// Up to `size` threads, or nothing if the console gives none.
pub fn crew(size: usize) -> Option<Box<dyn Crew>> {
    let band = Band::new(Door::new()?, size, start);
    (band.size() > 0).then(|| Box::new(band) as Box<dyn Crew>)
}
