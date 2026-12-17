//! A fixed set of threads taking tasks from one bounded queue.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

pub(super) type Task = Box<dyn FnOnce() + Send>;

/// The queue holds as many tasks as the lane was given room for.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Full;

struct Queue {
    tasks: VecDeque<Task>,
    closed: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    capacity: usize,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Blocks a lane thread until a task is due; `None` once the lane closed.
    fn take(&self) -> Option<Task> {
        let mut queue = self.lock();
        loop {
            if queue.closed {
                return None;
            }
            if let Some(task) = queue.tasks.pop_front() {
                return Some(task);
            }
            queue = self
                .ready
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

pub(super) struct Lane {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Lane {
    pub(super) fn spawn(name: &str, threads: usize, capacity: usize) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                tasks: VecDeque::new(),
                closed: false,
            }),
            ready: Condvar::new(),
            capacity,
        });
        let threads = (0..threads)
            .filter_map(|n| {
                let shared = Arc::clone(&shared);
                thread::Builder::new()
                    .name(format!("{name}-{n}"))
                    .spawn(move || {
                        while let Some(task) = shared.take() {
                            task();
                        }
                    })
                    .ok()
            })
            .collect();
        Self { shared, threads }
    }

    /// Never waits: a full queue is the caller's answer to give.
    pub(super) fn push(&self, task: Task) -> Result<(), Full> {
        let mut queue = self.shared.lock();
        if queue.closed || queue.tasks.len() >= self.shared.capacity {
            return Err(Full);
        }
        queue.tasks.push_back(task);
        drop(queue);
        self.shared.ready.notify_one();
        Ok(())
    }

    /// Stops taking tasks, drops those still queued and waits for the ones
    /// running.
    pub(super) fn close(&mut self) {
        {
            let mut queue = self.shared.lock();
            queue.closed = true;
            queue.tasks.clear();
        }
        self.shared.ready.notify_all();
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}
