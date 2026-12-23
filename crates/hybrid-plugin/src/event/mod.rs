//! Events: one marker type per event kind ([`EventKind`], e.g. [`PlayerJoin`]) and one typed
//! view per event record ([`Event`], e.g. [`PlayerJoinEvent`]), both generated from the ABI's
//! definition. Subscribe in `load` with [`Load::on`](crate::Load::on):
//!
//! ```no_run
//! # use hybrid_plugin::prelude::*;
//! # struct P;
//! # impl Plugin for P { fn load(load: &mut Load<Self>) -> Result<Self> {
//! load.on::<event::BlockBreak>()
//!     .priority(Priority::HIGH)
//!     .ignore_cancelled()
//!     .handle(|_, _ctx, e| {
//!         if e.pos().y < 0 {
//!             e.cancel();
//!         }
//!         Ok(())
//!     })?;
//! # Ok(P) } }
//! ```
//!
//! A handler runs on the owner of the event's subject; its context owns that subject
//! (read-only for events fired while the world ticks, which the kind's documentation says).
//! Fields a handler may change have setters; the host applies a change only where the field's
//! documentation says it is changeable.

use std::marker::PhantomData;

use hybrid_abi::{self as abi, EventHeader};

mod chat;
mod packs;
#[rustfmt::skip]
pub mod action;
#[rustfmt::skip]
mod kinds;
#[rustfmt::skip]
mod kinds_world;
#[rustfmt::skip]
mod records;

pub use chat::{ChatRender, ChatRenderFn};
pub use kinds::*;
pub use kinds_world::*;
pub use packs::ResourcePack;
pub use records::*;

/// An event kind: its number and the view of its record.
pub trait EventKind: 'static {
    /// The kind ([`abi::events::event`]).
    const KIND: u32;
    /// The view handlers get.
    type Event<'a>: Event<'a>;

    /// Whether a handler of this kind gets an event of [`Self::KIND`]: the kinds of
    /// [`action`] take only the events of their action.
    fn accepts(_event: &Self::Event<'_>) -> bool {
        true
    }
}

/// The typed view of an event record during its handler.
pub trait Event<'a>: Sized {
    /// The record of the ABI.
    type Raw: 'static;

    /// The view of a record the host passed; only the SDK has the [`Lent`] for it.
    #[doc(hidden)]
    fn wrap(raw: &'a mut Self::Raw, lent: Lent) -> Self;

    /// The record's header.
    fn header(&self) -> &EventHeader;

    /// The record's header, writable.
    fn header_mut(&mut self) -> &mut EventHeader;

    /// The event's kind (records shared by several kinds tell them apart by it).
    fn event_kind(&self) -> u32 {
        self.header().kind
    }

    /// Whether a handler (or the server) cancelled it.
    fn is_cancelled(&self) -> bool {
        self.header().cancelled != 0
    }

    /// Cancels it (where its kind is cancellable).
    fn cancel(&mut self) {
        self.set_cancelled(true);
    }

    /// Cancels it or lets it happen again.
    fn set_cancelled(&mut self, cancelled: bool) {
        self.header_mut().cancelled = u32::from(cancelled);
    }
}

/// Proof that a record comes from the host: only the SDK makes one, where the host passes a
/// record to a handler. A view exists only with it, so its accessors trust the pointers of the
/// record for the view's lifetime.
#[doc(hidden)]
#[derive(Debug)]
pub struct Lent(());

#[allow(
    clippy::unused_self,
    reason = "the token is the proof that the record its view reads is lent"
)]
impl Lent {
    /// # Safety
    /// The record to wrap is one the host passed to the running handler: its strings, lists
    /// and out records are valid while the handler runs.
    pub(crate) unsafe fn new() -> Lent {
        Lent(())
    }

    /// A string of the lent record, valid for the view's lifetime `'a`.
    pub(crate) fn str<'a>(&self, s: abi::Str) -> &'a str {
        // SAFETY: the record is lent (`Lent::new`): its strings are valid while the view is.
        unsafe { crate::text::str(s) }
    }

    /// Bytes of the lent record.
    pub(crate) fn bytes<'a>(&self, bytes: abi::Bytes) -> &'a [u8] {
        // SAFETY: as `str`.
        unsafe { bytes.as_slice() }
    }

    /// A list of the lent record.
    pub(crate) fn items<'a, T>(&self, items: abi::Items<T>) -> &'a [T] {
        // SAFETY: as `str`.
        unsafe { items.as_slice() }
    }

    /// A changeable list of the lent record; only the view of the record uses it.
    pub(crate) fn items_mut<'a, T>(&self, items: abi::ItemsMut<T>) -> &'a mut [T] {
        // SAFETY: as `str`; the view hands it out for its own `&mut self` only.
        unsafe { items.as_mut_slice() }
    }

    /// A list of strings of the lent record.
    pub(crate) fn strs<'a>(&self, items: abi::Items<abi::Str>) -> Vec<&'a str> {
        // SAFETY: as `str`.
        unsafe { strs(items) }
    }

    /// Replaces a text through an [`abi::TextOut`] of the lent record.
    pub(crate) fn set_text(&self, out: *const abi::TextOut, text: &crate::Text) {
        // SAFETY: the record is lent: `out` is null or its out record, valid for the call.
        if let Some(out) = unsafe { out.as_ref() } {
            let raw = text.raw();
            // SAFETY: the function takes its own state and the text for the call.
            unsafe { (out.set)(out.state, raw.text, raw.format) };
        }
    }

    /// Replaces a list of stacks through an [`abi::ItemsOut`] of the lent record.
    pub(crate) fn set_items(&self, out: *const abi::ItemsOut, items: &[abi::ItemStack]) {
        // SAFETY: as `set_text`.
        if let Some(out) = unsafe { out.as_ref() } {
            // SAFETY: the function takes its own state and the handles for the call.
            unsafe { (out.set)(out.state, abi::Items::new(items)) };
        }
    }
}

/// Events plugins define and fire themselves ([`Load::on_custom`](crate::Load::on_custom)).
#[derive(Debug)]
pub enum Custom {}

impl EventKind for Custom {
    const KIND: u32 = abi::events::event::FIRST_CUSTOM;
    type Event<'a> = CustomEvent<'a>;
}

/// An item stack an event lends its handlers: valid during the handler. Copy it with
/// [`ItemRef::to_owned`] to keep it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct ItemRef<'a> {
    handle: abi::ItemStack,
    _event: PhantomData<&'a ()>,
}

impl ItemRef<'_> {
    /// A borrowed handle.
    pub(crate) fn new(handle: abi::ItemStack) -> Self {
        ItemRef {
            handle,
            _event: PhantomData,
        }
    }

    /// Its handle ([`abi::item_stack::EMPTY`] for no item).
    pub fn handle(&self) -> abi::ItemStack {
        self.handle
    }

    /// Whether there is no item.
    pub fn is_empty(&self) -> bool {
        self.handle == abi::item_stack::EMPTY
    }

    /// An owned copy to keep.
    pub fn to_owned(&self) -> crate::Result<crate::ItemStack> {
        crate::ItemStack::copy_of(self.handle)
    }

    /// Its item type.
    pub fn kind(&self) -> crate::Result<crate::Key> {
        crate::raw::items::kind(self.handle).map(crate::Key::from_raw)
    }

    /// Its count.
    pub fn count(&self) -> crate::Result<u32> {
        crate::raw::items::count(self.handle)
    }
}

/// Strings of a list a record lends.
///
/// # Safety
/// The list and its strings are valid for `'a`.
pub(crate) unsafe fn strs<'a>(items: abi::Items<abi::Str>) -> Vec<&'a str> {
    // SAFETY: guaranteed by the caller.
    let items = unsafe { items.as_slice() };
    items
        .iter()
        // SAFETY: as above.
        .map(|s| unsafe { crate::text::str(*s) })
        .collect()
}
