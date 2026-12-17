//! FR-35 to FR-38: lanes, cancellation, progress order and the repaint hook,
//! with closures standing in for the backend.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use wl_backend_api::OperationStage;

use super::{
    CancelOutcome, Event, Executor, JobContext, JobId, Outcome, ProgressHandle, Repaint,
    SubmitError, Target,
};

const WAIT: Duration = Duration::from_secs(5);

/// Blocks a job until the test opens it.
#[derive(Default)]
struct Latch {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Latch {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }
}

fn counting_repaint() -> (Repaint, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let hook: Repaint = Arc::new(move || {
        let _ = tx.lock().unwrap().send(());
    });
    (hook, rx)
}

fn executor() -> Executor<u32> {
    Executor::new(Arc::new(|| {}))
}

/// The next event, or a panic when none comes within `WAIT`.
fn next(executor: &mut Executor<u32>) -> Event<u32> {
    executor
        .next_timeout(WAIT)
        .expect("an event within the wait")
}

/// Waits until the job has started.
fn started() -> (mpsc::Sender<()>, Receiver<()>) {
    mpsc::channel()
}

#[test]
fn fr_ux_05_executor_write_does_not_block_reads() {
    let mut exec = executor();
    let latch = Arc::new(Latch::default());
    let (began, began_rx) = started();
    let write = exec
        .submit_write({
            let latch = latch.clone();
            move |_| {
                began.send(()).unwrap();
                latch.wait();
                0
            }
        })
        .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();

    let t0 = Instant::now();
    let a = exec.submit_read(None, |_| 1).unwrap();
    let b = exec.submit_read(None, |_| 2).unwrap();
    let mut done = Vec::new();
    while done.len() < 2 {
        match next(&mut exec) {
            Event::Completed {
                job,
                outcome: Outcome::Done(v),
            } => done.push((job, v)),
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(
        t0.elapsed() < Duration::from_millis(500),
        "{:?}",
        t0.elapsed()
    );
    done.sort_by_key(|(_, v)| *v);
    assert_eq!(done, vec![(a, 1), (b, 2)]);

    latch.open();
    match next(&mut exec) {
        Event::Completed {
            job,
            outcome: Outcome::Done(0),
        } => assert_eq!(job, write),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn fr_ux_05_executor_two_reads_run_together() {
    let mut exec = executor();
    let gate = Arc::new(std::sync::Barrier::new(2));
    for _ in 0..2 {
        let gate = gate.clone();
        exec.submit_read(None, move |_| {
            gate.wait();
            7
        })
        .unwrap();
    }
    for _ in 0..2 {
        assert!(matches!(next(&mut exec), Event::Completed { .. }));
    }
}

#[test]
fn fr_ux_05_executor_writes_are_serialised() {
    let mut exec = executor();
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    for _ in 0..4 {
        let (live, peak) = (live.clone(), peak.clone());
        exec.submit_write(move |_| {
            let now = live.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(10));
            live.fetch_sub(1, Ordering::SeqCst);
            0
        })
        .unwrap();
    }
    for _ in 0..4 {
        assert!(matches!(next(&mut exec), Event::Completed { .. }));
    }
    assert_eq!(peak.load(Ordering::SeqCst), 1);
}

#[test]
fn fr_ux_05_executor_cancel_of_a_queued_write_never_starts_it() {
    let mut exec = executor();
    let latch = Arc::new(Latch::default());
    let (began, began_rx) = started();
    exec.submit_write({
        let latch = latch.clone();
        move |_| {
            began.send(()).unwrap();
            latch.wait();
            0
        }
    })
    .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();

    let ran = Arc::new(AtomicBool::new(false));
    let queued = exec
        .submit_write({
            let ran = ran.clone();
            move |_| {
                ran.store(true, Ordering::SeqCst);
                9
            }
        })
        .unwrap();

    let t0 = Instant::now();
    assert_eq!(exec.cancel(queued), CancelOutcome::Dequeued);
    match next(&mut exec) {
        Event::Cancelled { job } => assert_eq!(job, queued),
        other => panic!("unexpected {other:?}"),
    }
    assert!(t0.elapsed() < Duration::from_secs(1), "{:?}", t0.elapsed());

    latch.open();
    assert!(matches!(
        next(&mut exec),
        Event::Completed {
            outcome: Outcome::Done(0),
            ..
        }
    ));
    // The lane is serial: a later job finishing proves the cancelled one was passed over.
    exec.submit_write(|_| 5).unwrap();
    assert!(matches!(
        next(&mut exec),
        Event::Completed {
            outcome: Outcome::Done(5),
            ..
        }
    ));
    assert!(!ran.load(Ordering::SeqCst));
    assert_eq!(exec.cancel(queued), CancelOutcome::Unknown);
}

#[test]
fn fr_ux_05_executor_cancel_of_a_running_job_reaches_its_token() {
    let mut exec = executor();
    let (began, began_rx) = started();
    let job = exec
        .submit_read(None, move |ctx| {
            began.send(()).unwrap();
            while !ctx.cancel().is_cancelled() {
                std::thread::sleep(Duration::from_millis(2));
            }
            3
        })
        .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();
    assert_eq!(exec.cancel(job), CancelOutcome::Requested);
    assert!(matches!(
        next(&mut exec),
        Event::Completed {
            outcome: Outcome::Done(3),
            ..
        }
    ));
}

#[test]
fn fr_ux_05_executor_progress_arrives_in_stage_order() {
    let mut exec = executor();
    let stages = [
        OperationStage::WaitingForLock,
        OperationStage::Snapshotting,
        OperationStage::Packaging,
    ];
    let job = exec
        .submit_write({
            let stages = stages.clone();
            move |ctx| {
                for stage in stages {
                    ctx.progress().stage(stage);
                }
                1
            }
        })
        .unwrap();
    let mut seen = Vec::new();
    loop {
        match next(&mut exec) {
            Event::Progress { job: id, stage } => {
                assert_eq!(id, job);
                seen.push(stage);
            }
            Event::Completed { job: id, .. } => {
                assert_eq!(id, job);
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(seen, stages);
}

#[test]
fn fr_ux_05_executor_stale_progress_of_a_finished_job_is_dropped() {
    let mut exec = executor();
    let kept: Arc<Mutex<Option<ProgressHandle>>> = Arc::default();
    exec.submit_read(None, {
        let kept = kept.clone();
        move |ctx: &JobContext| {
            *kept.lock().unwrap() = Some(ctx.progress_handle());
            1
        }
    })
    .unwrap();
    assert!(matches!(next(&mut exec), Event::Completed { .. }));

    let late = kept.lock().unwrap().take().unwrap();
    late.stage_now(OperationStage::Activating);
    assert!(exec.try_next().is_none());
}

#[test]
fn fr_ux_05_executor_completion_calls_the_repaint_hook_once() {
    let (hook, repaints) = counting_repaint();
    let mut exec: Executor<u32> = Executor::new(hook);
    exec.submit_read(None, |_| 1).unwrap();
    assert!(matches!(next(&mut exec), Event::Completed { .. }));
    repaints.recv_timeout(WAIT).expect("one repaint");
    assert!(repaints.recv_timeout(Duration::from_millis(150)).is_err());
}

#[test]
fn fr_ux_05_executor_repaint_follows_a_queued_cancel() {
    let (hook, repaints) = counting_repaint();
    let exec: Executor<u32> = Executor::new(hook);
    let latch = Arc::new(Latch::default());
    let (began, began_rx) = started();
    exec.submit_write({
        let latch = latch.clone();
        move |_| {
            began.send(()).unwrap();
            latch.wait();
            0
        }
    })
    .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();
    let queued = exec.submit_write(|_| 1).unwrap();
    exec.cancel(queued);
    repaints
        .recv_timeout(WAIT)
        .expect("a repaint for the acknowledgement");
    latch.open();
}

#[test]
fn fr_ux_05_executor_latest_wins_per_target() {
    let mut exec = executor();
    let target = Target("jobs.list");
    let latch = Arc::new(Latch::default());
    let (began, began_rx) = started();
    let first = exec
        .submit_read(Some(target), {
            let latch = latch.clone();
            move |_| {
                began.send(()).unwrap();
                latch.wait();
                1
            }
        })
        .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();
    let second = exec.submit_read(Some(target), |_| 2).unwrap();
    assert_ne!(first, second);

    match next(&mut exec) {
        Event::Completed {
            job,
            outcome: Outcome::Done(2),
        } => assert_eq!(job, second),
        other => panic!("unexpected {other:?}"),
    }
    latch.open();
    // The superseded job's result never reaches the window.
    std::thread::sleep(Duration::from_millis(100));
    assert!(exec.try_next().is_none());
}

#[test]
fn fr_ux_05_executor_a_superseded_queued_read_never_starts() {
    let mut exec = executor();
    let latch = Arc::new(Latch::default());
    let (began, began_rx) = started();
    for _ in 0..2 {
        let (latch, began) = (latch.clone(), began.clone());
        exec.submit_read(None, move |_| {
            began.send(()).unwrap();
            latch.wait();
            0
        })
        .unwrap();
    }
    for _ in 0..2 {
        began_rx.recv_timeout(WAIT).unwrap();
    }
    let ran = Arc::new(AtomicBool::new(false));
    let target = Target("invoices.list");
    exec.submit_read(Some(target), {
        let ran = ran.clone();
        move |_| {
            ran.store(true, Ordering::SeqCst);
            1
        }
    })
    .unwrap();
    let newest = exec.submit_read(Some(target), |_| 2).unwrap();
    latch.open();
    let mut completed = Vec::new();
    while completed.len() < 3 {
        if let Event::Completed { job, .. } = next(&mut exec) {
            completed.push(job);
        }
    }
    assert!(completed.contains(&newest));
    assert!(!ran.load(Ordering::SeqCst));
}

#[test]
fn fr_ux_05_executor_a_panicking_job_is_reported_and_the_lane_survives() {
    let mut exec = executor();
    let bad = exec.submit_write(|_| panic!("boom")).unwrap();
    match next(&mut exec) {
        Event::Completed {
            job,
            outcome: Outcome::Panicked,
        } => assert_eq!(job, bad),
        other => panic!("unexpected {other:?}"),
    }
    exec.submit_write(|_| 4).unwrap();
    assert!(matches!(
        next(&mut exec),
        Event::Completed {
            outcome: Outcome::Done(4),
            ..
        }
    ));
}

#[test]
fn fr_ux_05_executor_a_full_queue_is_refused_not_awaited() {
    let exec = executor();
    let latch = Arc::new(Latch::default());
    let (began, began_rx) = started();
    exec.submit_write({
        let latch = latch.clone();
        move |_| {
            began.send(()).unwrap();
            latch.wait();
            0
        }
    })
    .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();
    let mut refused = None;
    for n in 0..1000 {
        if let Err(error) = exec.submit_write(|_| 0) {
            refused = Some((n, error));
            break;
        }
    }
    let (n, error) = refused.expect("the queue is bounded");
    assert_eq!(error, SubmitError::QueueFull);
    assert!(n < 200, "{n}");
    latch.open();
}

#[test]
fn fr_ux_05_executor_dropping_cancels_and_joins() {
    let exec = executor();
    let (began, began_rx) = started();
    exec.submit_read(None, move |ctx| {
        began.send(()).unwrap();
        while !ctx.cancel().is_cancelled() {
            std::thread::sleep(Duration::from_millis(2));
        }
        0
    })
    .unwrap();
    began_rx.recv_timeout(WAIT).unwrap();
    let t0 = Instant::now();
    drop(exec);
    assert!(t0.elapsed() < Duration::from_secs(1));
}

#[test]
fn fr_ux_05_executor_job_ids_are_unique() {
    let mut exec = executor();
    let ids: Vec<JobId> = (0..5)
        .map(|_| exec.submit_read(None, |_| 0).unwrap())
        .collect();
    for _ in 0..5 {
        next(&mut exec);
    }
    let mut sorted = ids.clone();
    sorted.sort_by_key(|id| id.0);
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
}
