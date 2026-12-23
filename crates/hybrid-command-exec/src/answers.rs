//! The answers of the remote commands that run now, for the plugins that write to them
//! (`hybrid.commands` 1.9).
//!
//! Every RCON connection and every command of the control socket has an id of its own, never
//! used again by the same process, and at most one running command. As on Paper, where a
//! connection has one buffer, output that comes after the command goes nowhere, or into the
//! answer of the next command of the same connection when that one runs already: never to
//! another client.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use crate::source::{AnswerError, RconOutput};

/// Holds of one plugin on one answer at most.
const MAX_HOLDS: usize = 16;

/// The running remote commands by the id of their connection.
#[derive(Debug, Default)]
pub struct Answers {
    ids: AtomicU64,
    running: Mutex<HashMap<u64, Running>>,
}

#[derive(Debug)]
struct Running {
    out: Weak<RconOutput>,
    holds: Vec<Hold>,
}

/// A plugin still writes: the answer waits as long as something holds its output.
#[derive(Debug)]
struct Hold {
    id: u64,
    plugin: Box<str>,
    _out: Arc<RconOutput>,
}

impl Answers {
    /// A new id for a connection (or a hold); never 0.
    pub fn new_id(&self) -> u64 {
        self.ids.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The command that answers into `out` starts.
    pub fn start(&self, out: &Arc<RconOutput>) {
        if out.id() != 0 {
            let running = Running {
                out: Arc::downgrade(out),
                holds: Vec::new(),
            };
            self.lock().insert(out.id(), running);
        }
    }

    /// The answer `out` goes out; what holds it ends.
    pub fn finish(&self, out: &Arc<RconOutput>) {
        let mut running = self.lock();
        if let Some(r) = running.get(&out.id())
            && std::ptr::eq(r.out.as_ptr(), Arc::as_ptr(out))
        {
            running.remove(&out.id());
        }
    }

    /// The output of the command that runs on connection `id`.
    pub fn running(&self, id: u64) -> Option<Arc<RconOutput>> {
        self.lock().get(&id)?.out.upgrade()
    }

    /// Appends `text` to the answer of the command that runs on connection `id`.
    pub fn append(&self, id: u64, text: &str) -> Result<(), AnswerError> {
        self.running(id).ok_or(AnswerError::Gone)?.append(text)
    }

    /// Lets the answer of the command that runs on connection `id` wait for `plugin`; the
    /// hold's id.
    pub fn hold(&self, id: u64, plugin: &str) -> Result<u64, AnswerError> {
        let mut running = self.lock();
        let r = running.get_mut(&id).ok_or(AnswerError::Gone)?;
        let out = r.out.upgrade().ok_or(AnswerError::Gone)?;
        if r.holds.iter().filter(|h| *h.plugin == *plugin).count() >= MAX_HOLDS {
            return Err(AnswerError::Limit);
        }
        let hold = self.new_id();
        r.holds.push(Hold {
            id: hold,
            plugin: plugin.into(),
            _out: out,
        });
        Ok(hold)
    }

    /// Ends a hold of `plugin`; false when it ended already or is another plugin's.
    pub fn release(&self, hold: u64, plugin: &str) -> bool {
        let mut running = self.lock();
        running.values_mut().any(|r| {
            let at = r
                .holds
                .iter()
                .position(|h| h.id == hold && *h.plugin == *plugin);
            at.map(|at| r.holds.swap_remove(at)).is_some()
        })
    }

    /// A disabled plugin's holds end.
    pub fn plugin_disabled(&self, plugin: &str) {
        for r in self.lock().values_mut() {
            r.holds.retain(|h| *h.plugin != *plugin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(answers: &Answers) -> Arc<RconOutput> {
        let out = Arc::new(RconOutput::new("127.0.0.1:1".to_owned(), answers.new_id()));
        answers.start(&out);
        out
    }

    #[test]
    fn answers_reach_their_own_client_only() {
        let answers = Answers::default();
        let (a, b) = (output(&answers), output(&answers));
        assert_eq!(answers.append(a.id(), "one\n"), Ok(()));
        assert_eq!(answers.append(b.id(), "two\n"), Ok(()));
        answers.finish(&a);
        assert_eq!(a.answer(), "one\n");
        // Late output is lost, and the other client never sees it.
        assert_eq!(answers.append(a.id(), "late\n"), Err(AnswerError::Gone));
        assert_eq!(answers.hold(a.id(), "layer"), Err(AnswerError::Gone));
        assert_eq!(b.answer(), "two\n");
        assert_eq!(answers.append(b.id(), "late\n"), Err(AnswerError::Gone));
    }

    #[test]
    fn holds_belong_to_their_plugin_and_end() {
        let answers = Answers::default();
        let out = output(&answers);
        let hold = answers.hold(out.id(), "layer").expect("a hold");
        assert!(!answers.release(hold, "other"));
        assert_eq!(Arc::strong_count(&out), 2);
        assert!(answers.release(hold, "layer") && !answers.release(hold, "layer"));
        assert_eq!(Arc::strong_count(&out), 1);
        while answers.hold(out.id(), "layer").is_ok() {}
        assert_eq!(Arc::strong_count(&out), MAX_HOLDS + 1);
        assert_eq!(answers.hold(out.id(), "layer"), Err(AnswerError::Limit));
        answers.plugin_disabled("layer");
        assert_eq!(Arc::strong_count(&out), 1);
        assert!(answers.hold(out.id(), "layer").is_ok());
        answers.finish(&out);
        assert_eq!(Arc::strong_count(&out), 1);
    }

    #[test]
    fn plugin_text_is_bounded_and_fits_the_control_socket() {
        let answers = Answers::default();
        let out = output(&answers);
        let line = "x".repeat(1 << 16);
        while answers.append(out.id(), &line).is_ok() {}
        assert_eq!(answers.append(out.id(), &line), Err(AnswerError::Limit));

        let control = Arc::new(RconOutput::control(4, false, answers.new_id()));
        answers.start(&control);
        for line in ["§aone§r\n", "two\n"] {
            assert_eq!(answers.append(control.id(), line), Ok(()));
        }
        assert_eq!(control.answer(), "one\ntwo");
    }
}
