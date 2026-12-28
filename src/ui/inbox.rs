use async_channel::Receiver;
use futures_core::Stream;
use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
};

pub struct WindowWake(pub rune::Waker);

impl Wake for WindowWake {
    fn wake(self: Arc<Self>) {
        (self.0)();
    }
}

// Polling the stream registers Rune's wake callback when the inbox is empty.
pub struct Inbox<T>(Pin<Box<Receiver<T>>>);

impl<T> From<Receiver<T>> for Inbox<T> {
    fn from(rx: Receiver<T>) -> Self {
        Self(Box::pin(rx))
    }
}

impl<T> Inbox<T> {
    pub fn next(&mut self, waker: &Waker) -> Option<T> {
        match self.0.as_mut().poll_next(&mut Context::from_waker(waker)) {
            Poll::Ready(item) => item,
            Poll::Pending => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn an_empty_inbox_rearms_the_window_wake() {
        let count = Arc::new(AtomicUsize::new(0));
        let calls = count.clone();
        let waker = Waker::from(Arc::new(WindowWake(Arc::new(move || {
            calls.fetch_add(1, Ordering::Relaxed);
        }))));
        let (tx, rx) = async_channel::bounded(1);
        let mut inbox = Inbox::from(rx);
        for n in 1..=2 {
            assert_eq!(inbox.next(&waker), None);
            tx.try_send(n).unwrap();
            assert_eq!(count.load(Ordering::Relaxed), n);
            assert_eq!(inbox.next(&waker), Some(n));
        }
    }
}
