//! Play sessions of a connection: the world's handle of a connection ends with the session,
//! so a player sent back to configuration gets no play packet after `start_configuration`.

use super::{Out, Outbound, Queued};
use hybrid_protocol::State;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// One play session of a connection: from handing the player to the world until the world
/// takes it out again. The world's handle of the connection belongs to the session
/// ([`Outbound::session`]); once the session ends, nothing sent through that handle reaches
/// the client, also what another thread queues after the end.
#[derive(Debug)]
pub(crate) struct Session {
    pub(super) id: u32,
    /// A plugin asked to send the player back to configuration.
    reconfigure: AtomicBool,
    ended: AtomicBool,
    /// The connection's configuration holds, taken by the plugin that asks to reconfigure.
    holds: Arc<crate::connections::Holds>,
}

impl Session {
    /// The world took the player out and sent it back to configuration.
    pub(crate) fn has_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }
}

impl Outbound {
    /// A handle of a new play session `id` (counting up from 1 per connection), for the world.
    pub(crate) fn session(
        &self,
        id: u32,
        holds: Arc<crate::connections::Holds>,
    ) -> (Outbound, Arc<Session>) {
        let session = Arc::new(Session {
            id,
            reconfigure: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            holds,
        });
        let handle = Outbound {
            session: Some(Arc::clone(&session)),
            ..self.clone()
        };
        (handle, session)
    }

    /// Asks the world to send the player back to configuration (`switchToConfig`); `plugin`
    /// holds the connection there until it releases it. False unless this is the handle of a
    /// play session that has not ended.
    pub fn request_reconfigure(&self, plugin: u32) -> bool {
        match &self.session {
            Some(s) if !self.gone() => {
                s.holds.reopen(plugin);
                s.reconfigure.store(true, Ordering::Release);
                true
            }
            _ => false,
        }
    }

    /// Whether the player is to go back to configuration ([`Outbound::request_reconfigure`]).
    pub fn reconfigure_requested(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.reconfigure.load(Ordering::Acquire) && !s.has_ended())
    }

    /// Ends the handle's play session and sends `start_configuration` (Vanilla's
    /// `switchToConfig`, once the world took the player out): what is sent through the
    /// session's handles from here on is dropped, also what other threads queue after this
    /// call, so no play packet follows `start_configuration`. Nothing for the connection's own
    /// handle or a session that ended.
    pub fn start_configuration(&self) {
        let Some(s) = &self.session else {
            return;
        };
        if s.ended.swap(true, Ordering::AcqRel) || self.closed.load(Ordering::Relaxed) {
            return;
        }
        let _ = self.tx.send(Queued::End(s.id));
        let own = Outbound {
            session: None,
            ..self.clone()
        };
        own.send(&hybrid_protocol::packets::play::clientbound::StartConfiguration);
        own.control(Out::State(State::Configuration));
        own.flush();
    }
}
