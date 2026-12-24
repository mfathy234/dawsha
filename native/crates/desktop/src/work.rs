//! Running work beside the window. The UI library starts a task on the window's own thread and only
//! moves it away once it has to wait, so a task that reads files or starts a program would freeze
//! the window. Everything goes through [`perform`], which hands the work to another thread first.
use iced::Task;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::runtime::{Handle, RuntimeFlavor};
use tokio::task::JoinHandle;

/// Runs `future` away from the window's thread and turns its result into a message. Work that slept
/// or read a file does not hold up other work. A task that is dropped stops at its next wait.
pub fn perform<A, M>(
    future: impl Future<Output = A> + Send + 'static,
    into_message: impl FnOnce(A) -> M + Send + 'static,
) -> Task<M>
where
    A: Send + 'static,
    M: Send + 'static,
{
    let mut into_message = Some(into_message);
    Task::future(run(future)).then(move |result| match (result, into_message.take()) {
        (Some(result), Some(into_message)) => Task::done(into_message(result)),
        _ => Task::none(),
    })
}

/// The result, or nothing when the work panicked; the panic itself is already in the log.
async fn run<A: Send + 'static>(future: impl Future<Output = A> + Send + 'static) -> Option<A> {
    match Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == RuntimeFlavor::MultiThread => {
            Spawned(handle.spawn(MayBlock(Box::pin(future)))).await
        }
        _ => Some(future.await),
    }
}

/// Work that may block its thread: the other tasks of that thread move to another one meanwhile.
struct MayBlock<F>(Pin<Box<F>>);

impl<F: Future> Future for MayBlock<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<F::Output> {
        tokio::task::block_in_place(|| self.0.as_mut().poll(context))
    }
}

struct Spawned<A>(JoinHandle<A>);

impl<A> Future for Spawned<A> {
    type Output = Option<A>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<A>> {
        Pin::new(&mut self.0).poll(context).map(Result::ok)
    }
}

impl<A> Drop for Spawned<A> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs a blocking read and gives up on it after `limit`; a read that panics or never answers is an error
/// like any other. The thread of one given up on ends when its own call does.
pub async fn within<T: Send + 'static>(
    limit: Duration,
    run: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    match tokio::time::timeout(limit, tokio::task::spawn_blocking(run)).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(_)) => Err("The read stopped unexpectedly.".to_string()),
        Err(_) => Err("No answer in time.".to_string()),
    }
}
