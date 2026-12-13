//! Runs workers in threads.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use retroui_app::{CallId, Topic};

use super::*;
use crate::loader::tests::worker;

/// The window that makes the workers.
const OWNER: u64 = 7;

/// A window.
fn peer(window: u64) -> Peer {
    Peer {
        window,
        module: Some("evil".into()),
    }
}

/// Waits for something that happens in a thread.
fn wait(mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();

    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(60), "too slow");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A worker with this code and something to do.
fn start(code: &Arc<[u8]>, ctx: &Context) -> Worker {
    let fork = Fork {
        owner: peer(OWNER),
        peer: peer(8),
        origin: Origin::User,
        code: code.clone(),
    };
    let mut worker = Worker::start(fork, ctx).expect("there are threads");
    worker.send(Message {
        from: peer(OWNER),
        topic: Topic(0),
        data: Vec::new(),
    });

    worker
}

/// An effect that sends a message.
fn post(to: u64, size: usize) -> Effect {
    Effect::Post {
        to: peer(to),
        topic: Topic(1),
        data: vec![0; size],
    }
}

/// Work may take longer than a slice, and requests get no answer. Only messages for
/// the own window arrive, and they wake the desktop.
#[test]
fn long_work() {
    let work = "(local.set $count (i32.const 3000000))
        (if (call $request (i32.const -1) (i32.const -1)) (then unreachable))
        (loop $again
            (local.set $count (i32.sub (local.get $count) (i32.const 1)))
            (br_if $again (local.get $count)))";
    let answer = Effect::Respond {
        id: CallId(1),
        data: Ok(Vec::new()),
    };
    let effects = vec![
        answer,
        post(OWNER, 3),
        post(9, 1),
        Effect::Minimize,
        post(OWNER, 4),
    ];
    let ctx = Context::default();
    let is_awake = Arc::new(AtomicBool::new(false));
    let wake = is_awake.clone();
    ctx.set_request_repaint_callback(move |_| wake.store(true, Ordering::Relaxed));
    let mut worker = start(&worker(work, effects).into(), &ctx);

    let mut letters = Vec::new();
    wait(|| {
        assert!(worker.receive(|letter| letters.push(letter)));
        !letters.is_empty()
    });

    let [
        Letter::Response(response),
        Letter::Message(first),
        Letter::Message(second),
    ] = &letters[..]
    else {
        panic!("{letters:?}");
    };
    assert_eq!(response.id, CallId(1));
    assert_eq!([first.data.len(), second.data.len()], [3, 4]);
    assert_eq!(first.from, peer(8));
    assert!(!worker.is_busy());
    wait(|| is_awake.load(Ordering::Relaxed));
}

/// A worker that never ends stops when nobody needs it any more.
#[test]
fn endless_work() {
    let code: Arc<[u8]> = worker("(loop $again (br $again))", Vec::new()).into();
    let mut worker = start(&code, &Context::default());
    for _ in 0..2 * MAX_WAITING {
        worker.call(&Call::Start(None));
    }
    assert_eq!(worker.waiting, MAX_WAITING);
    let call = Invocation {
        from: peer(OWNER),
        id: CallId(1),
        method: String::new(),
        data: Vec::new(),
    };
    assert!(!worker.invoke(call), "the caller has to know that");

    thread::sleep(Duration::from_millis(50));
    assert!(worker.receive(|_| {}));
    assert!(worker.is_busy());
    assert!(Arc::strong_count(&code) > 1);

    drop(worker);
    wait(|| Arc::strong_count(&code) == 1);
}

/// Crashes, closing and files that are no module end the worker.
#[test]
fn workers_end() {
    for code in [
        worker("unreachable", Vec::new()),
        worker("", vec![Effect::Close]),
        b"MZ".to_vec(),
    ] {
        let mut worker = start(&code.into(), &Context::default());
        wait(|| !worker.receive(|_| {}));
    }
}
