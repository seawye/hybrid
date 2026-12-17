//! The server frame's own state next to [`Global`](crate::global::Global): what needs the
//! running server itself and therefore cannot live in the shared parts. Owner: [`Server`]
//! (it creates the frame and sets the handle once it runs); worlds and the plugin services hold
//! it as an `Arc` next to their `Arc<Global>`.
//!
//! [`Server`]: crate::server::Server

use std::sync::{Arc, OnceLock, Weak};

use crate::global::Global;
use crate::server::ServerHandle;
use crate::world::{ServerWorld, WorldId};

mod commands;
mod plugins;

/// The server's handle and its operator tools; command execution reaches the server through
/// it ([`hybrid_command_exec::CommandFrame`]).
#[derive(Debug)]
pub struct Frame {
    /// A handle to the server for work on other worlds and `/stop`; set once the server runs.
    pub handle: OnceLock<ServerHandle>,
    /// The operator tools of `/hybrid`: restarts, backups, pregeneration.
    pub(crate) operator: crate::operator::OperatorState,
    /// The shared state the commands run against.
    pub(crate) global: Arc<Global>,
    /// This frame itself, for work handed to other worlds and threads.
    this: Weak<Frame>,
}

impl Frame {
    /// A frame of `global` with the operator tools' state and no handle yet.
    pub(crate) fn new(global: &Arc<Global>, operator: crate::operator::OperatorState) -> Arc<Self> {
        Arc::new_cyclic(|this| Self {
            handle: OnceLock::new(),
            operator,
            global: Arc::clone(global),
            this: this.clone(),
        })
    }

    /// This frame, shared. A frame lives in an `Arc` from its start ([`Frame::new`]), so
    /// whoever holds a reference holds the `Arc` too.
    pub(crate) fn shared(&self) -> Arc<Frame> {
        match self.this.upgrade() {
            Some(frame) => frame,
            None => unreachable!("a frame in use is shared"),
        }
    }

    /// Runs `task` on another world between its ticks (cross-world effects). Dropped before the
    /// server runs; `false` when it was dropped (also for an unknown world or a stopped
    /// server).
    pub fn run_in_world(
        &self,
        world: WorldId,
        task: impl FnOnce(&mut ServerWorld) + Send + 'static,
    ) -> bool {
        self.handle
            .get()
            .is_some_and(|handle| handle.run_in_world(world, task))
    }

    /// Asks the server to stop after the current tick (`/stop`).
    pub fn stop(&self) {
        if let Some(handle) = self.handle.get() {
            handle.stop();
        }
    }
}
