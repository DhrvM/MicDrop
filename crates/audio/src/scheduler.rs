use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};

/// The two classes of work understood by [`WorkQueue`]. Finals are always
/// returned before a preview, regardless of insertion order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueKind {
    Final,
    Preview,
}

/// A queued item and its explicit sample/byte cost. The queue does not know
/// what `T` contains; callers provide the cost when enqueueing it.
#[derive(Debug)]
pub struct QueueItem<T> {
    pub generation: u64,
    pub kind: QueueKind,
    pub weight: usize,
    pub payload: T,
}

/// Bounded ASR work queue. Final work is FIFO. Preview work is a single slot
/// replaced by the newest preview. `weight` can represent samples, bytes, or
/// any other caller-defined memory unit.
#[derive(Debug)]
pub struct WorkQueue<T> {
    budget: usize,
    used: usize,
    finals: VecDeque<QueueItem<T>>,
    preview: Option<QueueItem<T>>,
    stopped_through: Option<u64>,
}

/// Thread-safe queue used when the producer and recognizer worker are on
/// separate threads. The worker blocks without polling and always pops finals
/// before the latest preview.
#[derive(Debug)]
pub struct SharedWorkQueue<T> {
    state: Mutex<SharedState<T>>,
    wake: Condvar,
}

#[derive(Debug)]
struct SharedState<T> {
    queue: WorkQueue<T>,
    closed: bool,
}

impl<T> SharedWorkQueue<T> {
    pub fn new(budget: usize) -> Self {
        Self {
            state: Mutex::new(SharedState {
                queue: WorkQueue::new(budget),
                closed: false,
            }),
            wake: Condvar::new(),
        }
    }
    pub fn push_final(&self, generation: u64, payload: T, weight: usize) -> bool {
        let mut state = self.state.lock().expect("queue state lock");
        if state.closed {
            return false;
        }
        let accepted = state.queue.push_final(generation, payload, weight);
        if accepted {
            self.wake.notify_one();
        }
        accepted
    }
    pub fn replace_preview(&self, generation: u64, payload: T, weight: usize) -> bool {
        let mut state = self.state.lock().expect("queue state lock");
        if state.closed {
            return false;
        }
        let accepted = state.queue.replace_preview(generation, payload, weight);
        if accepted {
            self.wake.notify_one();
        }
        accepted
    }
    pub fn drop_preview(&self) {
        self.state
            .lock()
            .expect("queue state lock")
            .queue
            .drop_preview();
    }
    pub fn stop(&self, generation: u64) {
        self.state
            .lock()
            .expect("queue state lock")
            .queue
            .stop(generation);
        self.wake.notify_all();
    }
    pub fn close(&self) {
        let mut state = self.state.lock().expect("queue state lock");
        state.closed = true;
        state.queue.clear();
        self.wake.notify_all();
    }
    pub fn pop_blocking(&self) -> Option<QueueItem<T>> {
        let mut state = self.state.lock().expect("queue state lock");
        loop {
            if let Some(item) = state.queue.pop() {
                return Some(item);
            }
            if state.closed {
                return None;
            }
            state = self.wake.wait(state).expect("queue wait");
        }
    }
}

impl<T> WorkQueue<T> {
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            used: 0,
            finals: VecDeque::new(),
            preview: None,
            stopped_through: None,
        }
    }

    pub fn budget(&self) -> usize {
        self.budget
    }
    pub fn used(&self) -> usize {
        self.used
    }
    pub fn is_empty(&self) -> bool {
        self.finals.is_empty() && self.preview.is_none()
    }
    pub fn len(&self) -> usize {
        self.finals.len() + usize::from(self.preview.is_some())
    }

    fn accepted_generation(&self, generation: u64) -> bool {
        self.stopped_through
            .is_none_or(|stopped| generation > stopped)
    }

    /// Enqueue a final in FIFO order. It is rejected when its explicit cost
    /// would exceed the total budget; existing work is never evicted.
    pub fn push_final(&mut self, generation: u64, payload: T, weight: usize) -> bool {
        if !self.accepted_generation(generation) {
            return false;
        }
        if weight > self.budget.saturating_sub(self.used)
            && self.finals.is_empty()
            && self.preview.is_some()
        {
            self.drop_preview();
        }
        if weight > self.budget.saturating_sub(self.used) {
            return false;
        }
        self.used += weight;
        self.finals.push_back(QueueItem {
            generation,
            kind: QueueKind::Final,
            weight,
            payload,
        });
        true
    }

    pub fn drop_preview(&mut self) {
        if let Some(item) = self.preview.take() {
            self.used = self.used.saturating_sub(item.weight);
        }
    }

    /// Replace the pending preview. The old preview is released atomically;
    /// if the new one cannot fit, it is dropped and the old one is retained.
    pub fn replace_preview(&mut self, generation: u64, payload: T, weight: usize) -> bool {
        if !self.accepted_generation(generation) {
            return false;
        }
        let old_weight = self.preview.as_ref().map_or(0, |item| item.weight);
        if weight
            > self
                .budget
                .saturating_sub(self.used.saturating_sub(old_weight))
        {
            return false;
        }
        self.used = self.used - old_weight + weight;
        self.preview = Some(QueueItem {
            generation,
            kind: QueueKind::Preview,
            weight,
            payload,
        });
        true
    }

    /// Finals have priority; the latest preview is returned only when no
    /// final remains. Items from generations invalidated by `stop` are also
    /// discarded defensively when popped.
    pub fn pop(&mut self) -> Option<QueueItem<T>> {
        loop {
            let item = self.finals.pop_front().or_else(|| self.preview.take());
            let item = item?;
            self.used = self.used.saturating_sub(item.weight);
            if self.accepted_generation(item.generation) {
                return Some(item);
            }
        }
    }

    /// Stop a session and discard all queued work. Future generations may be
    /// queued; stale work at or below this generation is rejected.
    pub fn stop(&mut self, generation: u64) {
        self.finals.clear();
        self.preview = None;
        self.used = 0;
        self.stopped_through = Some(
            self.stopped_through
                .map_or(generation, |old| old.max(generation)),
        );
    }

    pub fn clear(&mut self) {
        self.finals.clear();
        self.preview = None;
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finals_are_fifo_and_beat_preview() {
        let mut q = WorkQueue::new(10);
        assert!(q.replace_preview(1, "preview", 2));
        assert!(q.push_final(1, "first", 3));
        assert!(q.push_final(1, "second", 3));
        assert_eq!(q.pop().unwrap().payload, "first");
        assert_eq!(q.pop().unwrap().payload, "second");
        assert_eq!(q.pop().unwrap().payload, "preview");
    }

    #[test]
    fn preview_replacement_and_budget_are_bounded() {
        let mut q = WorkQueue::new(5);
        assert!(q.replace_preview(1, 1, 2));
        assert!(q.replace_preview(1, 2, 3));
        assert!(q.push_final(1, 3, 3));
        assert_eq!(q.used(), 3);
        assert_eq!(q.pop().unwrap().payload, 3);
    }

    #[test]
    fn stop_discards_stale_work_but_allows_new_generation() {
        let mut q = WorkQueue::new(8);
        assert!(q.push_final(2, "old", 2));
        q.stop(2);
        assert!(!q.push_final(2, "stale", 2));
        assert!(q.push_final(3, "new", 2));
        assert_eq!(q.pop().unwrap().payload, "new");
    }

    #[test]
    fn shared_queue_keeps_final_priority_when_preview_was_waiting() {
        let q = SharedWorkQueue::new(10);
        assert!(q.replace_preview(1, "preview", 2));
        assert!(q.push_final(1, "first", 3));
        assert!(q.push_final(1, "second", 3));
        assert_eq!(q.pop_blocking().unwrap().payload, "first");
        assert_eq!(q.pop_blocking().unwrap().payload, "second");
        assert_eq!(q.pop_blocking().unwrap().payload, "preview");
        q.close();
        assert!(q.pop_blocking().is_none());
    }

    #[test]
    fn final_can_reclaim_preview_only_budget() {
        let mut q = WorkQueue::new(5);
        assert!(q.replace_preview(1, "preview", 5));
        assert!(q.push_final(1, "final", 5));
        assert_eq!(q.pop().unwrap().payload, "final");
        assert!(q.is_empty());
    }

    #[test]
    fn blocked_shared_pop_wakes_on_close_and_rejects_later_pushes() {
        use std::sync::Arc;
        use std::thread;
        let q = Arc::new(SharedWorkQueue::new(4));
        let worker_queue = q.clone();
        let worker = thread::spawn(move || worker_queue.pop_blocking());
        thread::yield_now();
        q.close();
        assert!(worker.join().unwrap().is_none());
        assert!(!q.push_final(1, "late", 1));
        assert!(!q.replace_preview(1, "late", 1));
    }
}
