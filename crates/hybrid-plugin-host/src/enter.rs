//! A call into a plugin ([`Plugin::enter`]): its crash slot, its serialized lock or the
//! hand-over of the call to the lock's holder, and its timing.

use std::sync::atomic::Ordering;

use hybrid_abi::{Status, status};

use crate::serial_lock::{self, SerialLock};
use crate::{Plugin, context, crash, events, lockcheck};

impl Plugin {
    pub(crate) fn enter<H: context::Held>(
        &self,
        what: &str,
        event: Option<(u32, bool)>,
        locked: bool,
        held: H,
        f: impl FnOnce(H) -> Status,
    ) -> Status {
        lockcheck::assert_free(self.id(), what);
        let nested = event.is_some_and(|(_, n)| n);
        let _entered = match crash::enter(self.tag, nested) {
            Ok(entered) => entered,
            Err(refused) => return self.refuse(refused, what, event),
        };
        let mut call = Some((held, f));
        let _lock = match self.serialized.as_ref().filter(|_| locked) {
            Some(serial) => match self.lock_or_help(serial, what, event, &mut call) {
                Ok(guard) => Some(guard),
                Err(status) => return status,
            },
            None => None,
        };
        let Some((held, f)) = call.take() else {
            return status::PANICKED;
        };
        let result = self.run(held, f);
        self.panicked(result, what, event)
    }

    /// Takes the lock of a serialized plugin for `call`, or hands `call` to the thread holding
    /// it when that thread waits for this one, which cannot serve it: the holder runs it nested
    /// in its own call ([`serial_lock::Lock::Help`]). `Err` with the call's status when it ran
    /// there or was refused.
    fn lock_or_help<'s, H: context::Held, F: FnOnce(H) -> Status>(
        &self,
        serial: &'s SerialLock,
        what: &str,
        event: Option<(u32, bool)>,
        call: &mut Option<(H, F)>,
    ) -> Result<serial_lock::SerialGuard<'s>, Status> {
        loop {
            let Some((held, _)) = call.as_mut() else {
                return Err(status::PANICKED);
            };
            let holder = match serial.lock(held) {
                serial_lock::Lock::Held(guard) => return Ok(guard),
                serial_lock::Lock::Refused => {
                    return Err(self.refuse(crash::Refused::Deadlock, what, event));
                }
                serial_lock::Lock::Help(holder) => holder,
            };
            let state = events::bus::CallState::current();
            let mut ran = None;
            let helped = serial.help(&holder, &mut || {
                if !serial.held_here() {
                    return false;
                }
                let Some((held, f)) = call.take() else {
                    return false;
                };
                ran = Some(self.run_helped(what, event, held, f, state));
                true
            });
            match helped {
                serial_lock::Helped::Held(guard) => return Ok(guard),
                serial_lock::Helped::Again => {}
                serial_lock::Helped::Ran => {
                    let (result, state) = ran.unwrap_or((status::PANICKED, state));
                    state.resume();
                    return Err(self.panicked(result, what, event));
                }
            }
        }
    }

    /// Runs a call a waiting thread handed to this one, which holds the plugin's lock: nested
    /// in this thread's call, with the waiting handler's event state, which it gives back.
    fn run_helped<H: context::Held>(
        &self,
        what: &str,
        event: Option<(u32, bool)>,
        held: H,
        f: impl FnOnce(H) -> Status,
        state: events::bus::CallState,
    ) -> (Status, events::bus::CallState) {
        lockcheck::assert_free(self.id(), what);
        let _entered = match crash::enter(self.tag, true) {
            Ok(entered) => entered,
            Err(refused) => return (self.refuse(refused, what, event), state),
        };
        let live = held.live();
        let out = events::bus::with_call_state(state, || self.run(held, f));
        context::forget_live(live);
        out
    }

    fn run<H>(&self, held: H, f: impl FnOnce(H) -> Status) -> Status {
        if self.timing.is_on() {
            self.timing.time(|| f(held))
        } else {
            f(held)
        }
    }

    /// Disables the plugin when the call that gave `result` panicked, unless it was the handler
    /// of an `event` ([`Plugin::handler_panicked`]).
    fn panicked(&self, result: Status, what: &str, event: Option<(u32, bool)>) -> Status {
        if result != status::PANICKED {
            return result;
        }
        if let Some((kind, _)) = event.filter(|(k, _)| *k != u32::MAX && self.survives_events()) {
            self.handler_panicked(kind);
        } else if self.enabled.swap(false, Ordering::AcqRel) {
            self.set_stopped(Some(format!("it panicked in {what}")));
            log::error!(
                "Plugin {} panicked in {what} and is disabled; the server keeps running",
                self.id()
            );
        }
        result
    }
}
