use alloc_crate::collections::VecDeque;
use alloc_crate::sync::Arc;
use core::fmt;
use core::time::Duration;

use crate::sync::{Condvar, Mutex};
use crate::time::Instant;

#[derive(PartialEq, Eq, Clone, Copy)]
pub struct SendError<T>(pub T);

impl<T> fmt::Debug for SendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SendError").finish_non_exhaustive()
    }
}

impl<T> fmt::Display for SendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sending on a closed channel")
    }
}

impl<T> core::error::Error for SendError<T> {}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum TrySendError<T> {
    Full(T),
    Disconnected(T),
}

impl<T> fmt::Debug for TrySendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            TrySendError::Full(..) => f.write_str("TrySendError::Full(..)"),
            TrySendError::Disconnected(..) => f.write_str("TrySendError::Disconnected(..)"),
        }
    }
}

impl<T> fmt::Display for TrySendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            TrySendError::Full(..) => f.write_str("sending on a full channel"),
            TrySendError::Disconnected(..) => f.write_str("sending on a closed channel"),
        }
    }
}

impl<T> core::error::Error for TrySendError<T> {}

impl<T> From<SendError<T>> for TrySendError<T> {
    #[inline]
    fn from(err: SendError<T>) -> TrySendError<T> {
        TrySendError::Disconnected(err.0)
    }
}

impl From<RecvError> for TryRecvError {
    #[inline]
    fn from(_: RecvError) -> TryRecvError {
        TryRecvError::Disconnected
    }
}

impl From<RecvError> for RecvTimeoutError {
    #[inline]
    fn from(_: RecvError) -> RecvTimeoutError {
        RecvTimeoutError::Disconnected
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub struct RecvError;

impl fmt::Display for RecvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("receiving on a closed channel")
    }
}

impl core::error::Error for RecvError {}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum TryRecvError {
    Empty,
    Disconnected,
}

impl fmt::Display for TryRecvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            TryRecvError::Empty => f.write_str("receiving on an empty channel"),
            TryRecvError::Disconnected => f.write_str("receiving on a closed channel"),
        }
    }
}

impl core::error::Error for TryRecvError {}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum RecvTimeoutError {
    Timeout,
    Disconnected,
}

impl fmt::Display for RecvTimeoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            RecvTimeoutError::Timeout => f.write_str("timed out waiting on channel"),
            RecvTimeoutError::Disconnected => f.write_str("channel is empty and sending half is closed"),
        }
    }
}

impl core::error::Error for RecvTimeoutError {}

struct Inner<T> {
    queue: VecDeque<T>,
    senders: usize,
    rx_alive: bool,
    bound: Option<usize>,
    rendezvous_slot: Option<T>,
}

struct Shared<T> {
    lock: Mutex<Inner<T>>,
    rx_cv: Condvar,
    tx_cv: Condvar,
}

pub struct Sender<T> {
    shared: Arc<Shared<T>>,
}

pub struct SyncSender<T> {
    shared: Arc<Shared<T>>,
}

pub struct Receiver<T> {
    shared: Arc<Shared<T>>,
}

unsafe impl<T: Send> Send for Sender<T> {}
unsafe impl<T: Send> Send for SyncSender<T> {}
unsafe impl<T: Send> Sync for SyncSender<T> {}
impl<T> !Sync for Receiver<T> {}
unsafe impl<T: Send> Send for Receiver<T> {}

pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let shared = Arc::new(Shared {
        lock: Mutex::new(Inner {
            queue: VecDeque::new(),
            senders: 1,
            rx_alive: true,
            bound: None,
            rendezvous_slot: None,
        }),
        rx_cv: Condvar::new(),
        tx_cv: Condvar::new(),
    });
    (
        Sender {
            shared: Arc::clone(&shared),
        },
        Receiver { shared },
    )
}

pub fn sync_channel<T>(bound: usize) -> (SyncSender<T>, Receiver<T>) {
    let shared = Arc::new(Shared {
        lock: Mutex::new(Inner {
            queue: VecDeque::with_capacity(bound.min(1024)),
            senders: 1,
            rx_alive: true,
            bound: Some(bound),
            rendezvous_slot: None,
        }),
        rx_cv: Condvar::new(),
        tx_cv: Condvar::new(),
    });
    (
        SyncSender {
            shared: Arc::clone(&shared),
        },
        Receiver { shared },
    )
}

impl<T> Sender<T> {
    pub fn send(&self, t: T) -> Result<(), SendError<T>> {
        let mut inner = self.shared.lock.lock().unwrap();
        if !inner.rx_alive {
            return Err(SendError(t));
        }
        inner.queue.push_back(t);
        self.shared.rx_cv.notify_one();
        Ok(())
    }
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        let mut inner = self.shared.lock.lock().unwrap();
        inner.senders += 1;
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut inner = self.shared.lock.lock().unwrap();
        inner.senders -= 1;
        if inner.senders == 0 {
            self.shared.rx_cv.notify_all();
        }
    }
}

impl<T> fmt::Debug for Sender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender").finish_non_exhaustive()
    }
}

impl<T> SyncSender<T> {
    pub fn send(&self, mut t: T) -> Result<(), SendError<T>> {
        let mut inner = self.shared.lock.lock().unwrap();
        let bound = inner.bound.unwrap_or(usize::MAX);
        if bound == 0 {
            // Rendezvous channel: wait until slot is free, put item, wait until receiver takes it
            while inner.rx_alive && inner.rendezvous_slot.is_some() {
                inner = self.shared.tx_cv.wait(inner).unwrap();
            }
            if !inner.rx_alive {
                return Err(SendError(t));
            }
            inner.rendezvous_slot = Some(t);
            self.shared.rx_cv.notify_one();
            while inner.rx_alive && inner.rendezvous_slot.is_some() {
                inner = self.shared.tx_cv.wait(inner).unwrap();
            }
            if let Some(leftover) = inner.rendezvous_slot.take() {
                return Err(SendError(leftover));
            }
            return Ok(());
        }

        while inner.rx_alive && inner.queue.len() >= bound {
            inner = self.shared.tx_cv.wait(inner).unwrap();
        }
        if !inner.rx_alive {
            return Err(SendError(t));
        }
        let _ = &mut t;
        inner.queue.push_back(t);
        self.shared.rx_cv.notify_one();
        Ok(())
    }

    pub fn try_send(&self, t: T) -> Result<(), TrySendError<T>> {
        let mut inner = self.shared.lock.lock().unwrap();
        if !inner.rx_alive {
            return Err(TrySendError::Disconnected(t));
        }
        let bound = inner.bound.unwrap_or(usize::MAX);
        if bound == 0 || inner.queue.len() >= bound {
            return Err(TrySendError::Full(t));
        }
        inner.queue.push_back(t);
        self.shared.rx_cv.notify_one();
        Ok(())
    }
}

impl<T> Clone for SyncSender<T> {
    fn clone(&self) -> Self {
        let mut inner = self.shared.lock.lock().unwrap();
        inner.senders += 1;
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T> Drop for SyncSender<T> {
    fn drop(&mut self) {
        let mut inner = self.shared.lock.lock().unwrap();
        inner.senders -= 1;
        if inner.senders == 0 {
            self.shared.rx_cv.notify_all();
        }
    }
}

impl<T> fmt::Debug for SyncSender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SyncSender").finish_non_exhaustive()
    }
}

impl<T> Receiver<T> {
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        let mut inner = self.shared.lock.lock().unwrap();
        if let Some(v) = inner.queue.pop_front() {
            self.shared.tx_cv.notify_one();
            return Ok(v);
        }
        if let Some(v) = inner.rendezvous_slot.take() {
            self.shared.tx_cv.notify_all();
            return Ok(v);
        }
        if inner.senders == 0 {
            Err(TryRecvError::Disconnected)
        } else {
            Err(TryRecvError::Empty)
        }
    }

    pub fn recv(&self) -> Result<T, RecvError> {
        let mut inner = self.shared.lock.lock().unwrap();
        loop {
            if let Some(v) = inner.queue.pop_front() {
                self.shared.tx_cv.notify_one();
                return Ok(v);
            }
            if let Some(v) = inner.rendezvous_slot.take() {
                self.shared.tx_cv.notify_all();
                return Ok(v);
            }
            if inner.senders == 0 {
                return Err(RecvError);
            }
            inner = self.shared.rx_cv.wait(inner).unwrap();
        }
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<T, RecvTimeoutError> {
        let deadline = Instant::now().checked_add(timeout);
        let mut inner = self.shared.lock.lock().unwrap();
        loop {
            if let Some(v) = inner.queue.pop_front() {
                self.shared.tx_cv.notify_one();
                return Ok(v);
            }
            if let Some(v) = inner.rendezvous_slot.take() {
                self.shared.tx_cv.notify_all();
                return Ok(v);
            }
            if inner.senders == 0 {
                return Err(RecvTimeoutError::Disconnected);
            }
            let rem = match deadline {
                Some(d) => d.saturating_duration_since(Instant::now()),
                None => timeout,
            };
            if rem.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }
            let (g, res) = self.shared.rx_cv.wait_timeout(inner, rem).unwrap();
            inner = g;
            if res.timed_out()
                && inner.queue.is_empty()
                && inner.rendezvous_slot.is_none()
            {
                if inner.senders == 0 {
                    return Err(RecvTimeoutError::Disconnected);
                }
                return Err(RecvTimeoutError::Timeout);
            }
        }
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { rx: self }
    }

    #[inline]
    pub fn try_iter(&self) -> TryIter<'_, T> {
        TryIter { rx: self }
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        let mut inner = self.shared.lock.lock().unwrap();
        inner.rx_alive = false;
        inner.queue.clear();
        self.shared.tx_cv.notify_all();
    }
}

impl<T> fmt::Debug for Receiver<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Receiver").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct Iter<'a, T: 'a> {
    rx: &'a Receiver<T>,
}

impl<T> Iterator for Iter<'_, T> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        self.rx.recv().ok()
    }
}
#[derive(Debug)]
pub struct TryIter<'a, T: 'a> {
    rx: &'a Receiver<T>,
}

impl<T> Iterator for TryIter<'_, T> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        self.rx.try_recv().ok()
    }
}

#[derive(Debug)]
pub struct IntoIter<T> {
    rx: Receiver<T>,
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        self.rx.recv().ok()
    }
}

impl<'a, T> IntoIterator for &'a Receiver<T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;
    #[inline]
    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<T> IntoIterator for Receiver<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;
    #[inline]
    fn into_iter(self) -> IntoIter<T> {
        IntoIter { rx: self }
    }
}
