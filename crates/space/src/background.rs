//! Work on a thread of its own, for whoever must not wait and must not wait for ever either.

use std::sync::mpsc;

/// What `work` returns comes by the receiver, then `wake` is called. When `work` panics, or there is no thread for it,
/// `wake` is called as well, and the receiver says `Disconnected`.
pub(crate) fn run<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    wake: impl Fn() + Send + 'static,
) -> mpsc::Receiver<T> {
    several(move |tx, _| _ = tx.send(work()), wake)
}

/// The same for work that has several answers and calls `wake` after each. The sender is gone before the last call.
pub(crate) fn several<T: Send + 'static>(
    work: impl FnOnce(mpsc::Sender<T>, &dyn Fn()) + Send + 'static,
    wake: impl Fn() + Send + 'static,
) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let at_end = AtEnd(wake);
    let thread = std::thread::Builder::new().spawn(move || {
        let at_end = at_end;
        work(tx, &at_end.0);
    });
    // without a thread nothing comes, and that is what the receiver says
    drop(thread);
    rx
}

struct AtEnd<F: Fn()>(F);

impl<F: Fn()> Drop for AtEnd<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_end_is_told_whatever_happens() {
        for fails in [false, true] {
            let (tx, woken) = mpsc::channel();
            let rx = run(move || if fails { panic!("on purpose") } else { 7 }, move || _ = tx.send(()));
            woken.recv_timeout(Duration::from_secs(20)).unwrap();
            // whoever looks only now must find the answer, or that there is none
            assert_eq!(rx.try_recv(), if fails { Err(mpsc::TryRecvError::Disconnected) } else { Ok(7) });
        }
    }
}
