use hybrid_protocol::chat::{ChatSessionData, MessageSignature};
use hybrid_protocol::packets::common::ChatVisibility;
use rsa::PublicKey;
use std::collections::VecDeque;

/// A chat session with a validated profile key (`RemoteChatSession`).
#[derive(Clone)]
pub struct ChatSession {
    /// The data the client sent, forwarded to other players in the tab list.
    pub data: ChatSessionData,
    pub(crate) key: PublicKey,
}

/// The sender side of a player's chat: its session and message chain
/// (`SignedMessageChain.Decoder`).
#[derive(Debug, Default)]
pub struct MessageChain {
    pub(crate) session: Option<ChatSession>,
    /// Index of the next message; `None` once the chain broke.
    pub(crate) next_index: Option<i32>,
    pub(crate) last_timestamp: i64,
}

/// One tracked message of the last-seen window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tracked {
    pub(crate) signature: MessageSignature,
    pub(crate) pending: bool,
}

/// `LastSeenMessagesValidator`: the signed messages sent to a player that its client may
/// acknowledge.
#[derive(Debug)]
pub struct LastSeenValidator {
    pub(crate) tracked: VecDeque<Option<Tracked>>,
    pub(crate) last_pending: Option<MessageSignature>,
}

/// `MessageSignatureCache`: signatures the client knows, so they can be sent as ids.
#[derive(Debug)]
pub struct SignatureCache {
    pub(crate) entries: Vec<Option<MessageSignature>>,
}

/// The receiver side of a player's chat, shared by all threads that send chat to it.
#[derive(Debug)]
pub struct ChatInbox {
    /// Chat visibility from the client settings.
    pub visibility: ChatVisibility,
    /// Messages the client may acknowledge.
    pub last_seen: LastSeenValidator,
    pub(crate) cache: SignatureCache,
    pub(crate) next_index: i32,
}

/// `TickThrottler`: counts up by `step` per action and down by one per tick.
#[derive(Debug, Clone, Copy)]
pub struct TickThrottler {
    pub(crate) step: i32,
    pub(crate) threshold: i32,
    pub(crate) count: i32,
}
