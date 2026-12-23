//! Requests from the server's threads to the window thread. Every one carries the moment the phone
//! stops waiting; after it, the request must have no effect.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// The answer to a request the window did not answer in time.
pub const NO_ANSWER: &str = "The Dawsha window did not answer the remote request.";
const GONE: &str = "The Dawsha window is unavailable.";

/// One request and its one-shot reply channel.
#[derive(Debug)]
pub struct Envelope<Q, A> {
    /// The operation to perform on the window thread.
    pub request: Q,
    /// After this moment the phone has given up.
    pub deadline: Instant,
    /// The result channel for this operation.
    pub reply: Sender<Result<A, String>>,
}

impl<Q, A> Envelope<Q, A> {
    /// The envelope while somebody still waits for it; an expired one is answered and dropped.
    pub fn live(self, now: Instant) -> Option<Self> {
        if now < self.deadline {
            return Some(self);
        }
        let _ = self.reply.send(Err(NO_ANSWER.to_owned()));
        None
    }
}

/// The sending side held by the server.
#[derive(Debug)]
pub struct Mailbox<Q, A> {
    sender: Sender<Envelope<Q, A>>,
    timeout: Duration,
}

impl<Q, A> Clone for Mailbox<Q, A> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            timeout: self.timeout,
        }
    }
}

impl<Q, A> Mailbox<Q, A> {
    /// Creates a mailbox and the receiver its owner answers from.
    pub fn new(timeout: Duration) -> (Self, Receiver<Envelope<Q, A>>) {
        let (sender, receiver) = mpsc::channel();
        (Self { sender, timeout }, receiver)
    }

    /// When a request made now runs out.
    pub fn deadline(&self) -> Instant {
        Instant::now() + self.timeout
    }

    /// Sends one request and waits for the bounded answer.
    pub fn request(&self, request: Q) -> Result<A, String> {
        let (reply, response) = mpsc::channel();
        self.post(request, reply, self.deadline())?;
        match response.recv_timeout(self.timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(NO_ANSWER.to_owned()),
            Err(RecvTimeoutError::Disconnected) => Err(GONE.to_owned()),
        }
    }

    /// Queues a request without waiting for its answer.
    pub fn post(
        &self,
        request: Q,
        reply: Sender<Result<A, String>>,
        deadline: Instant,
    ) -> Result<(), String> {
        let envelope = Envelope {
            request,
            deadline,
            reply,
        };
        self.sender.send(envelope).map_err(|_| GONE.to_owned())
    }
}
