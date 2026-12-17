//! A player's chat state and the chat and command requests its packets make.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use crate::player::admin::AdminRequest;
use crate::player::chat::{ChatInbox, ChatSettings, MessageChain, TickThrottler};

pub use crate::state::player::connection::chat_state::{
    ChatRequest, PlayerChatState, SignedCommand,
};

impl PlayerChatState {
    /// The state of a joining player with its receiver side.
    pub fn new(settings: &ChatSettings, inbox: Arc<Mutex<ChatInbox>>) -> PlayerChatState {
        PlayerChatState {
            chain: MessageChain::default(),
            inbox,
            chat_spam: TickThrottler::new(20, settings.chat_spam_threshold),
            command_spam: TickThrottler::new(20, settings.command_spam_threshold),
            suggestion: None,
            requests: Vec::new(),
        }
    }

    /// Locks the receiver side.
    pub fn inbox(&self) -> MutexGuard<'_, ChatInbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the chat handlers need from the server.
#[derive(Clone, Copy, Debug)]
pub struct ChatContext<'a> {
    /// The player's UUID.
    pub uuid: u128,
    /// The player's name, for logs.
    pub name: &'a str,
    /// Server chat settings.
    pub settings: &'a ChatSettings,
}
