//! Chat renderers (Paper's `ChatRenderer`): set by a `PLAYER_CHAT` handler, called once per
//! viewer of the message.

use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};

use hybrid_abi::events as ev;
use hybrid_abi::{self as abi, status};

use super::{NewText, TextSlot};
use crate::context::CallCtx;
use crate::{PluginHost, Shared};

/// The renderer of a chat message: a function of the plugin whose handler set it.
#[derive(Clone, Copy, Debug)]
pub struct ChatRenderer {
    plugin: u32,
    render: ev::ChatRenderFn,
    user: Shared<*mut c_void>,
}

impl PartialEq for ChatRenderer {
    fn eq(&self, other: &Self) -> bool {
        self.plugin == other.plugin
            && std::ptr::fn_addr_eq(self.render, other.render)
            && self.user.0 == other.user.0
    }
}

impl Eq for ChatRenderer {}

/// What a chat message's renderer is rendered for.
#[derive(Clone, Copy, Debug)]
pub struct ChatLine<'a> {
    /// The player who sees the line; `None` for the console.
    pub viewer: Option<u128>,
    /// The player who sent the message.
    pub player: u128,
    /// Its name.
    pub name: &'a str,
    /// Its name as chat shows it, a JSON text component.
    pub display_name: &'a str,
    /// The message, a JSON text component.
    pub message: &'a str,
}

/// The renderer set during one dispatch.
pub(super) struct RendererSlot {
    record: ev::ChatRendererOut,
    renderer: Box<Option<ChatRenderer>>,
}

impl RendererSlot {
    pub(super) fn new() -> Self {
        let mut renderer = Box::new(None);
        let state = std::ptr::from_mut::<Option<ChatRenderer>>(&mut *renderer).cast();
        RendererSlot {
            record: ev::ChatRendererOut {
                size: abi::size_of::<ev::ChatRendererOut>(),
                state,
                set: set_renderer,
            },
            renderer,
        }
    }

    /// The record handlers set the renderer through.
    pub(super) fn out(&self) -> *const ev::ChatRendererOut {
        &raw const self.record
    }

    pub(super) fn take(self) -> Option<ChatRenderer> {
        *self.renderer
    }
}

/// The set function of a [`RendererSlot`].
unsafe extern "C" fn set_renderer(
    state: *mut c_void,
    ctx: abi::Ctx,
    render: Option<ev::ChatRenderFn>,
    user: *mut c_void,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the host passes its own slot as state for the dispatch.
        let Some(slot) = (unsafe { state.cast::<Option<ChatRenderer>>().as_mut() }) else {
            return;
        };
        // SAFETY: a handler passes its own context, live during its call; anything else is
        // refused.
        let Some(ctx) = (unsafe { crate::context::ctx(ctx) }) else {
            return;
        };
        *slot = render.map(|render| ChatRenderer {
            plugin: ctx.plugin.local,
            render,
            user: Shared(user),
        });
    }));
}

impl PluginHost {
    /// One line of a chat message rendered by its renderer: the line `line.viewer` sees,
    /// `None` when the renderer set none, failed or its plugin is disabled.
    pub fn render_chat(&self, renderer: &ChatRenderer, line: &ChatLine<'_>) -> Option<NewText> {
        let plugin = self.inner.plugin(renderer.plugin)?;
        let request = ev::ChatRenderRequest {
            size: abi::size_of::<ev::ChatRenderRequest>(),
            viewer: abi::Uuid::from_u128(line.viewer.unwrap_or(0)),
            player: abi::Uuid::from_u128(line.player),
            name: abi::Str::new(line.name),
            display_name: abi::Str::new(line.display_name),
            message: abi::Str::new(line.message),
        };
        let slot = TextSlot::display();
        let mut ctx = CallCtx::new(None, &plugin);
        let done = plugin.call("a chat renderer", || {
            // SAFETY: the plugin set the function and its user data for this (the user data
            // stays valid while it is enabled); the records are valid for the call.
            unsafe {
                (renderer.render)(
                    renderer.user.0,
                    ctx.as_raw(),
                    &raw const request,
                    slot.out(),
                )
            }
        });
        if done != status::OK {
            return None;
        }
        slot.take()
    }
}
