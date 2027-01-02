use loom_render::wgpu;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

/// Tells when the GPU has done all that an encoder holds.
#[derive(Clone, Debug)]
pub struct Ticket {
    done: Arc<AtomicBool>,
    waits: Weak<()>,
}

impl Ticket {
    pub fn of(encoder: &wgpu::CommandEncoder) -> Self {
        let (made, tell) = Self::new();
        encoder.on_submitted_work_done(tell);
        made
    }

    pub fn new() -> (Self, impl FnOnce() + Send + 'static) {
        let done = Arc::new(AtomicBool::new(false));
        let (told, own) = (Arc::clone(&done), Arc::new(()));
        let waits = Arc::downgrade(&own);
        let tell = move || {
            told.store(true, Ordering::Release);
            drop(own);
        };
        (Self { done, waits }, tell)
    }

    /// Whether the GPU has done it.
    pub fn done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    /// Whether the GPU will never do it: its frame was dropped and not submitted.
    pub fn dropped(&self) -> bool {
        self.waits.strong_count() == 0 && !self.done()
    }

    /// Whether the GPU still has it to do.
    pub fn waits(&self) -> bool {
        self.waits.strong_count() > 0 && !self.done()
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests {
    use super::Ticket;

    #[test]
    fn a_ticket_waits_until_the_work_is_done() {
        let (ticket, tell) = Ticket::new();
        assert!(ticket.waits() && !ticket.done() && !ticket.dropped());
        tell();
        assert!(ticket.done() && !ticket.waits() && !ticket.dropped());
    }

    #[test]
    fn a_frame_that_was_dropped_is_neither_waited_for_nor_done() {
        let (ticket, tell) = Ticket::new();
        drop(tell);
        assert!(ticket.dropped() && !ticket.waits() && !ticket.done());
    }
}
