//! Workers share requests and answers. Each owns its document and drawing cache.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use super::{CACHE_DRAWS, Done, Job, Pdf, RenderCache, Wanted, answers, round, run};

const MOST_WORKERS: usize = 8;
const RESERVED_CORES: usize = 2;

pub(super) fn workers() -> usize {
    thread::available_parallelism()
        .map_or(1, usize::from)
        .saturating_sub(RESERVED_CORES)
        .clamp(1, MOST_WORKERS)
}

#[derive(Default)]
struct Queue {
    render: VecDeque<Job>,
    text: VecDeque<usize>,
    index: VecDeque<usize>,
    started: bool,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    #[cfg(test)]
    live: Arc<std::sync::atomic::AtomicUsize>,
}

impl Shared {
    fn next(&self, worker: usize, workers: usize) -> Option<Job> {
        let mut queue = self.queue.lock().unwrap();
        while !queue.closed {
            // Give the first request to the worker with the already open document.
            if worker == 0 || queue.started {
                let job = queue
                    .render
                    .pop_front()
                    .or_else(|| queue.text.pop_front().map(Job::Text))
                    .or_else(|| {
                        // Leave one worker available for interactive requests.
                        if workers == 1 || worker + 1 < workers {
                            queue.index.pop_front().map(Job::Index)
                        } else {
                            None
                        }
                    });
                if let Some(job) = job {
                    if !queue.started {
                        queue.started = true;
                        self.ready.notify_all();
                    }
                    return Some(job);
                }
            }
            queue = self.ready.wait(queue).unwrap();
        }
        None
    }
}

pub(super) struct Pool {
    shared: Arc<Shared>,
    pages: usize,
}

impl Pool {
    pub(super) fn new(
        pdf: Pdf,
        bytes: Arc<Vec<u8>>,
        wanted: Arc<Wanted>,
        answer: answers::UnboundedSender<Done>,
        workers: usize,
    ) -> Result<Self, String> {
        let pool = Self {
            shared: Arc::default(),
            pages: pdf.pages().len(),
        };
        let mut opened = Some(pdf);
        for worker in 0..workers {
            let shared = pool.shared.clone();
            let bytes = bytes.clone();
            let wanted = wanted.clone();
            let answer = answer.clone();
            let opened = opened.take();
            thread::Builder::new()
                .name(format!("pdf-render-{worker}"))
                .spawn(move || {
                    #[cfg(test)]
                    let _live = Live::enter(shared.live.clone());
                    let Some(first) = shared.next(worker, workers) else {
                        return;
                    };
                    let pdf = match opened {
                        Some(pdf) => pdf,
                        None => match std::panic::catch_unwind(|| Pdf::new(bytes)) {
                            Ok(Ok(pdf)) => pdf,
                            _ => {
                                // Return the claimed job to a worker with an open document.
                                let mut queue = shared.queue.lock().unwrap();
                                match first {
                                    Job::Render(_) | Job::Tile(_) => queue.render.push_front(first),
                                    Job::Text(page) => queue.text.push_front(page),
                                    Job::Index(page) => queue.index.push_front(page),
                                }
                                shared.ready.notify_all();
                                return;
                            }
                        },
                    };
                    let pages = pdf.pages();
                    let mut cache = RenderCache::new();
                    let mut age = CacheAge::default();
                    let jobs = std::iter::once(first).chain(std::iter::from_fn(|| shared.next(worker, workers)));
                    for job in jobs {
                        if matches!(job, Job::Render(_) | Job::Tile(_)) && age.renew(workers) {
                            cache = RenderCache::new();
                        }
                        if answer.unbounded_send(run(pages, &cache, job, &wanted)).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|error| error.to_string())?;
        }
        Ok(pool)
    }

    pub(super) fn send(&self, job: Job) {
        let mut queue = self.shared.queue.lock().unwrap();
        let indexing = matches!(job, Job::Index(_));
        match job {
            Job::Render(_) | Job::Tile(_) => queue.render.push_back(job),
            Job::Text(page) => queue.text.push_back(page),
            Job::Index(from) => queue.index.extend(round(from, self.pages)),
        }
        if queue.started && !indexing {
            self.shared.ready.notify_one();
        } else {
            self.shared.ready.notify_all();
        }
    }

    #[cfg(test)]
    pub(super) fn live(&self) -> Arc<std::sync::atomic::AtomicUsize> {
        self.shared.live.clone()
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.queue.lock().unwrap().closed = true;
        self.shared.ready.notify_all();
    }
}

#[derive(Default)]
pub(super) struct CacheAge(usize);

impl CacheAge {
    pub(super) fn renew(&mut self, workers: usize) -> bool {
        let renew = self.0 >= CACHE_DRAWS / workers;
        self.0 = if renew { 1 } else { self.0 + 1 };
        renew
    }
}

#[cfg(test)]
struct Live(Arc<std::sync::atomic::AtomicUsize>);

#[cfg(test)]
impl Live {
    fn enter(count: Arc<std::sync::atomic::AtomicUsize>) -> Self {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Self(count)
    }
}

#[cfg(test)]
impl Drop for Live {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}
