use std::sync::mpsc::{self, Receiver, TryRecvError};

/// A value worked out on a background thread so slow system commands never freeze the window.
pub struct Pending<T> {
    receiver: Option<Receiver<T>>,
    value: Option<T>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self {
            receiver: None,
            value: None,
        }
    }
}

impl<T: Send + 'static> Pending<T> {
    /// Starts the work unless it is already running.
    pub fn start(&mut self, work: impl FnOnce() -> T + Send + 'static) {
        if self.receiver.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(work());
        });
        self.receiver = Some(receiver);
    }

    /// Picks up a finished result. Returns true on the frame it arrives.
    pub fn poll(&mut self) -> bool {
        let Some(receiver) = &self.receiver else {
            return false;
        };
        match receiver.try_recv() {
            Ok(value) => {
                self.value = Some(value);
                self.receiver = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                false
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }

    pub fn take(&mut self) -> Option<T> {
        self.value.take()
    }

    pub fn wait(&mut self) -> Option<T> {
        self.receiver
            .take()
            .and_then(|receiver| receiver.recv().ok())
            .or_else(|| self.take())
    }

    pub fn started(&self) -> bool {
        self.receiver.is_some() || self.value.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivers_the_result_once() {
        let mut pending = Pending::default();
        pending.start(|| 7);
        let started = std::time::Instant::now();
        while !pending.poll() {
            assert!(started.elapsed().as_secs() < 5);
            std::thread::yield_now();
        }
        assert_eq!(pending.value(), Some(&7));
        assert!(!pending.busy());
        assert!(!pending.poll());
    }
}
