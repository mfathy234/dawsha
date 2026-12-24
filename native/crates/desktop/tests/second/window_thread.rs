//! Slow work never runs on the window's own thread: the first poll of a task happens there.
use iced_runtime::futures::futures::StreamExt;
use std::time::{Duration, Instant};

#[test]
fn starting_slow_work_returns_at_once_and_still_delivers() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let slow = |name: &'static str, ms| {
        dawsha_desktop::work::perform(
            async move { std::thread::sleep(Duration::from_millis(ms)) },
            move |()| name,
        )
    };
    let started = Instant::now();
    let mut stream =
        iced_runtime::task::into_stream(iced::Task::batch([slow("slow", 1500), slow("fast", 1)]))
            .unwrap();
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(stream.poll_next_unpin(&mut context).is_pending());
    assert!(started.elapsed() < Duration::from_millis(1000));
    let first = runtime.block_on(stream.next());
    assert!(
        matches!(first, Some(iced_runtime::Action::Output("fast"))),
        "quick work does not wait for slow work beside it"
    );
}
