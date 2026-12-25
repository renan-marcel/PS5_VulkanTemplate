// SPDX-License-Identifier: GPL-3.0-or-later
//! Threads of the PC.
use app::crew::{Band, Bell, Gate};
use std::{
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    thread::{Builder, JoinHandle},
};

#[derive(Default)]
struct State {
    taken: bool,
    /// How often each bell rang.
    rings: [u64; 2],
}

/// See [`app::Platform::patrol`].
pub fn patrol(mut look: app::Patrol) -> Option<Box<dyn app::crew::Handle>> {
    let (end, ended) = std::sync::mpsc::channel::<()>();
    let main = move || {
        let pause = std::time::Duration::from_millis(100);
        // Dropping the other end is the sign to stop.
        while ended.recv_timeout(pause) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            look(&|line| println!("{line}"));
        }
    };
    let thread = Builder::new().name("watch".into()).spawn(main).ok()?;
    // The fields of a tuple are dropped in this order.
    Some(Box::new((end, Thread(Some(thread)))))
}

/// The standard library's guards cannot leave a function, so this is a lock
/// made with one of them.
#[derive(Default)]
struct Door {
    state: Mutex<State>,
    changed: Condvar,
}

impl Door {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(&self, mut state: MutexGuard<'_, State>, ready: impl Fn(&State) -> bool) {
        while state.taken || !ready(&state) {
            let changed = self.changed.wait(state);
            state = changed.unwrap_or_else(PoisonError::into_inner);
        }
        state.taken = true;
    }
}

// `taken` lets one thread in, and the mutex shows it what the last one did.
unsafe impl Gate for Door {
    fn lock(&self) {
        self.take(self.state(), |_| true);
    }

    fn unlock(&self) {
        self.state().taken = false;
        self.changed.notify_all();
    }

    fn wait(&self, bell: Bell) {
        let mut state = self.state();
        state.taken = false;
        self.changed.notify_all();
        let old = state.rings[bell as usize];
        self.take(state, |state| state.rings[bell as usize] != old);
    }

    fn ring(&self, bell: Bell) {
        self.state().rings[bell as usize] += 1;
        self.changed.notify_all();
    }
}

struct Thread(Option<JoinHandle<()>>);

impl Drop for Thread {
    fn drop(&mut self) {
        if let Some(thread) = self.0.take() {
            // A panic was reported by its thread.
            let _ = thread.join();
        }
    }
}

fn band(size: usize, most: usize) -> Band<impl Gate> {
    let count = std::cell::Cell::new(0);
    Band::new(Door::default(), size, |main| {
        if count.replace(count.get() + 1) == most {
            return None;
        }
        let thread = Builder::new().name("worker".into()).spawn(main);
        thread.ok().map(|thread| Thread(Some(thread)))
    })
}

pub fn crew(size: usize) -> Band<impl Gate> {
    band(size, usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::crew::Crew;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn every_part_runs_once_in_each_turn() {
        let crew = crew(8);
        assert_eq!(crew.size(), 8);
        let runs: [AtomicU32; 8] = Default::default();
        let mut expected = [0; 8];
        for turn in 0..4000 {
            let count = [2, 8, 1, 6, 0, 4][turn % 6];
            // Borrowed from this turn: nobody may use it later.
            let own = [turn; 8];
            crew.run(count, &|at| {
                assert_eq!(own[at], turn);
                runs[at].fetch_add(1, Ordering::Relaxed);
            });
            expected[..count].iter_mut().for_each(|n| *n += 1);
            let found = runs.each_ref().map(|n| n.load(Ordering::Relaxed));
            assert_eq!(found, expected, "turn {turn}");
        }
    }

    #[test]
    fn fewer_threads_do_what_they_can() {
        for most in 0..3 {
            let crew = band(8, most);
            assert_eq!(crew.size(), most);
            let runs = AtomicU32::new(0);
            crew.run(8, &|_| {
                runs.fetch_add(1, Ordering::Relaxed);
            });
            assert_eq!(runs.load(Ordering::Relaxed), most as u32);
        }
    }

    #[test]
    fn a_patrol_ends_with_its_handle() {
        let runs = std::sync::Arc::new(AtomicU32::new(0));
        let own = runs.clone();
        let handle = patrol(Box::new(move |_| {
            own.fetch_add(1, Ordering::Relaxed);
        }));
        while runs.load(Ordering::Relaxed) < 2 {
            std::thread::yield_now();
        }
        drop(handle);
        // The thread is gone, and with it the job's copy.
        assert_eq!(std::sync::Arc::strong_count(&runs), 1);
    }

    #[test]
    fn unused_threads_end() {
        for size in 0..9 {
            drop(crew(size));
        }
    }
}
