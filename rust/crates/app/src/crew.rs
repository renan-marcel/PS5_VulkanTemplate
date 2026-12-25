// SPDX-License-Identifier: GPL-3.0-or-later
//! Threads that share the parts of a job, over what a platform has.
use alloc::{boxed::Box, sync::Arc, vec::Vec};
use core::cell::UnsafeCell;

/// The job of a turn. It gets the number of the thread.
type Job<'a> = dyn Fn(usize) + Sync + 'a;

/// Threads that wait for work.
pub trait Crew {
    /// How many there are. It can be fewer than what was asked for.
    fn size(&self) -> usize;

    /// Run `job` on the first `count` threads, at most [`Crew::size`], and wait
    /// until all of them are done.
    fn run(&self, count: usize, job: &Job<'_>);
}

/// Where a thread waits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bell {
    /// For a job.
    Work,
    /// For the others to finish.
    Rest,
}

/// A lock with two conditions.
///
/// # Safety
/// Between `lock` and `unlock`, only one thread runs, and it sees what the
/// threads before it did.
pub unsafe trait Gate: Send + Sync {
    fn lock(&self);
    /// Only the thread that has the lock may call it, and [`Gate::wait`].
    fn unlock(&self);
    /// Leave the lock, wait, and take it again. It may return too early.
    fn wait(&self, bell: Bell);
    /// Wake all threads that wait there.
    fn ring(&self, bell: Bell);
}

/// A thread that was started. Dropping it waits for its end.
pub trait Handle {}
impl<T> Handle for T {}

struct State {
    /// Counts the jobs.
    turn: u64,
    /// The job lives until `left` is zero.
    job: Option<*const Job<'static>>,
    count: usize,
    left: usize,
    stop: bool,
}

struct Shared<G> {
    gate: G,
    state: UnsafeCell<State>,
}

// The gate protects the state, and jobs are `Sync`.
unsafe impl<G: Gate> Send for Shared<G> {}
unsafe impl<G: Gate> Sync for Shared<G> {}

impl<G: Gate> Shared<G> {
    fn with<R>(&self, act: impl FnOnce(&mut State) -> R) -> R {
        self.gate.lock();
        // Nobody else is between the two calls.
        let out = act(unsafe { &mut *self.state.get() });
        self.gate.unlock();
        out
    }

    /// Wait until the state gives an answer.
    fn until<R>(&self, bell: Bell, ask: impl Fn(&mut State) -> Option<R>) -> R {
        self.gate.lock();
        loop {
            if let Some(out) = ask(unsafe { &mut *self.state.get() }) {
                self.gate.unlock();
                return out;
            }
            self.gate.wait(bell);
        }
    }

    /// What each thread does.
    fn serve(&self, number: usize) {
        let mut seen = 0;
        loop {
            let next = self.until(Bell::Work, |state| {
                if state.stop {
                    return Some(None);
                }
                if state.turn == seen {
                    return None;
                }
                let job = state.job.filter(|_| number < state.count);
                Some(Some((state.turn, job)))
            });
            let Some((turn, job)) = next else { return };
            seen = turn;
            if let Some(job) = job {
                // `Band::run` waits for this thread before the job ends.
                unsafe { (*job)(number) };
                let last = self.with(|state| {
                    state.left -= 1;
                    state.left == 0
                });
                if last {
                    self.gate.ring(Bell::Rest);
                }
            }
        }
    }
}

/// A [`Crew`] made of a platform's threads.
pub struct Band<G: Gate> {
    shared: Arc<Shared<G>>,
    threads: Vec<Box<dyn Handle>>,
}

impl<G: Gate + 'static> Band<G> {
    /// Start up to `size` threads. `start` returns `None` when there are no
    /// more, and its handle must wait for the thread when it is dropped.
    pub fn new<H: Handle + 'static>(
        gate: G,
        size: usize,
        start: impl Fn(Box<dyn FnOnce() + Send>) -> Option<H>,
    ) -> Self {
        let state = State {
            turn: 0,
            job: None,
            count: 0,
            left: 0,
            stop: false,
        };
        let shared = Arc::new(Shared {
            gate,
            state: UnsafeCell::new(state),
        });
        let mut threads: Vec<Box<dyn Handle>> = Vec::new();
        for number in 0..size {
            let own = shared.clone();
            match start(Box::new(move || own.serve(number))) {
                Some(handle) => threads.push(Box::new(handle)),
                None => break,
            }
        }
        Self { shared, threads }
    }
}

impl<G: Gate> Crew for Band<G> {
    fn size(&self) -> usize {
        self.threads.len()
    }

    fn run(&self, count: usize, job: &Job<'_>) {
        let count = count.min(self.threads.len());
        if count == 0 {
            return;
        }
        let job: *const Job<'_> = job;
        // This call does not return while a thread can use it.
        let job = unsafe { core::mem::transmute::<*const Job<'_>, *const Job<'static>>(job) };
        self.shared.with(|state| {
            state.turn += 1;
            state.job = Some(job);
            (state.count, state.left) = (count, count);
        });
        self.shared.gate.ring(Bell::Work);
        self.shared.until(Bell::Rest, |state| {
            (state.left == 0).then(|| state.job = None)
        });
    }
}

impl<G: Gate> Drop for Band<G> {
    fn drop(&mut self) {
        self.shared.with(|state| state.stop = true);
        self.shared.gate.ring(Bell::Work);
        // Each handle waits for its thread.
        self.threads.clear();
    }
}
