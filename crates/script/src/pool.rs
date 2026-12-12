//! Fixed set of named std threads taking jobs from one queue.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

type Job = Box<dyn FnOnce() + Send>;

/// Runs jobs on `threads` threads named `sendrook-script-<n>`; at most that many at once.
pub struct Pool {
    queue: Option<Sender<Job>>,
    threads: Vec<JoinHandle<()>>,
}

impl Pool {
    /// A pool of `threads` threads (at least one).
    pub fn new(threads: usize) -> Pool {
        let (queue, jobs) = channel::<Job>();
        let jobs = Arc::new(Mutex::new(jobs));
        let threads = (0..threads.max(1))
            .filter_map(|n| {
                let jobs = Arc::clone(&jobs);
                std::thread::Builder::new()
                    .name(format!("sendrook-script-{n}"))
                    .spawn(move || work(&jobs))
                    .ok()
            })
            .collect();
        Pool {
            queue: Some(queue),
            threads,
        }
    }

    /// Queues `job`; it runs as soon as a thread is free.
    pub fn execute(&self, job: Box<dyn FnOnce() + Send>) {
        if let Some(queue) = &self.queue {
            // Sending fails only when every thread is gone; the job is dropped then.
            let _ = queue.send(job);
        }
    }
}

fn work(jobs: &Mutex<Receiver<Job>>) {
    loop {
        let job = match jobs.lock() {
            Ok(jobs) => jobs.recv(),
            Err(_) => return,
        };
        match job {
            Ok(job) => job(),
            Err(_) => return,
        }
    }
}

impl Drop for Pool {
    /// Lets queued jobs finish, then joins the threads.
    fn drop(&mut self) {
        self.queue = None;
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
