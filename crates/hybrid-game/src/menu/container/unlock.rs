//! What happens before a block's menu opens: its lock (`LockCode.canUnlock`, Bukkit's
//! `BlockLockCheckEvent`) and a crafter's first results, at the opening itself or ahead of it
//! for a plugin ([`prepare_with`]).

use hybrid_base::{BlockPos, Vec3};
use hybrid_protocol::text::Component;

use super::{MenuKind, MenuRequest, Opener, PreparedMenu, Storage, built_menu, with_view};
use crate::inventory::PlayerInventory;
use crate::level::Level;
use crate::sink::PacketSink;

/// `ServerPlayer.openMenu` without a menu for a spectator: `container.spectatorCantOpen`.
pub(super) fn spectator_cant_open(sink: &dyn PacketSink) {
    use hybrid_protocol::text::{Color, NamedColor};
    sink.send(&hybrid_protocol::packets::play::clientbound::SystemChat {
        content: Component::translatable("container.spectatorCantOpen", Vec::new())
            .color(Color::Named(NamedColor::Red)),
        overlay: true,
    });
}

/// `BaseContainerBlockEntity.sendChestLockedNotifications`: the `container.isLocked` overlay
/// and `block.chest.locked` at the block's centre (between the halves of a double chest).
fn send_chest_locked(
    level: &mut Level,
    positions: [Option<BlockPos>; 2],
    title: &Component,
    sink: &dyn PacketSink,
) {
    sink.send(&hybrid_protocol::packets::play::clientbound::SystemChat {
        content: Component::translatable("container.isLocked", vec![title.clone()]),
        overlay: true,
    });
    let center = |p: BlockPos| {
        (
            f64::from(p.x) + 0.5,
            f64::from(p.y) + 0.5,
            f64::from(p.z) + 0.5,
        )
    };
    let Some(first) = positions[0] else {
        return;
    };
    let (mut x, y, mut z) = center(first);
    if let Some(second) = positions[1] {
        let (x2, _, z2) = center(second);
        x += (x2 - x) / 2.0;
        z += (z2 - z) / 2.0;
    }
    let sound = crate::block::sound_id("block.chest.locked");
    level.play_sound(None, x, y, z, sound, crate::output::SOUND_BLOCKS, 1.0, 1.0);
}

/// The blocks whose block entities hold a menu's slots, a double chest's first half first.
pub(super) fn blocks_of(storage: Storage) -> [Option<BlockPos>; 2] {
    match storage {
        Storage::Block(p) => [Some(p), None],
        Storage::Double(a, b) => [Some(a), Some(b)],
        _ => [None, None],
    }
}

/// `LockCode.canUnlock` of the menu in `inv`, in slot order of a double chest's halves
/// (`BaseContainerBlockEntity.createMenu`, the double chest's menu provider): a locked block
/// opens only with a matching main-hand item, or as plugins decide (Bukkit's
/// `BlockLockCheckEvent`). One that stays shut tells the player.
pub(super) fn unlock(
    inv: &mut PlayerInventory,
    level: &mut Level,
    title: &Component,
    spectator: bool,
    sink: &dyn PacketSink,
) -> bool {
    // The bits of `MenuLock`'s flags; the plugin host hands them out as two booleans.
    const ALLOWED: u32 = 1;
    const NOTIFY: u32 = 2;
    let Some(menu) = inv.container.as_deref() else {
        return true;
    };
    let (player, storage) = (menu.player, menu.storage);
    let blocks = blocks_of(storage);
    for pos in blocks.into_iter().flatten() {
        if level
            .block_entity(pos)
            .and_then(crate::block::lock::slot)
            .is_none()
        {
            continue;
        }
        let mut allowed =
            spectator || crate::block::lock::can_open(level, pos, inv.selected_item());
        let mut notify = true;
        if player != 0
            && let Some(hooks) = level.hooks_for(crate::hooks::EventKind::MenuLock)
        {
            let mut ev = crate::hooks::Event {
                entity: player,
                pos,
                flags: (u32::from(allowed) * ALLOWED) | NOTIFY,
                ..crate::hooks::Event::new(crate::hooks::EventKind::MenuLock)
            };
            with_view(inv, level, Vec3::default(), None, None, |view| {
                hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, view);
            });
            allowed = ev.flags & ALLOWED != 0;
            notify = ev.flags & NOTIFY != 0;
        }
        if !allowed {
            if notify {
                send_chest_locked(level, blocks, title, sink);
            }
            return false;
        }
    }
    true
}

/// What [`open_with`] does before the player sees a block's menu, for a plugin that opens it
/// with the same `session` next: the lock and a crafter's first results. The menu open now
/// stays the player's. Whether the block may open.
pub(super) fn prepare_with(
    inv: &mut PlayerInventory,
    level: &mut Level,
    request: &MenuRequest,
    who: Opener,
    session: u64,
    sink: &dyn PacketSink,
) -> bool {
    let (title, storage) = (request.title.clone(), request.storage);
    // No window id: it never shows.
    let menu = built_menu(level, request, 0, None);
    let open = inv.container.replace(Box::new(menu));
    let unlocked = unlock(inv, level, &title, who.spectator, sink);
    if unlocked {
        crafter_built(inv, level);
    }
    let crafter = inv
        .container
        .take_if(|m| m.state.container_id == 0 && m.kind == MenuKind::Crafter)
        .filter(|m| !m.crafter_seen.is_empty())
        .and_then(|mut m| Some((m.local.pop()?, m.crafter_seen)));
    inv.container = open;
    inv.prepared = unlocked.then(|| {
        Box::new(PreparedMenu {
            session,
            storage,
            crafter,
        })
    });
    unlocked
}

/// The results of a crafter's menu that was just built ([`ContainerView::crafter_built`]).
pub(super) fn crafter_built(inv: &mut PlayerInventory, level: &mut Level) {
    if inv
        .container
        .as_ref()
        .is_some_and(|m| m.kind == MenuKind::Crafter)
    {
        with_view(inv, level, Vec3::default(), None, None, |view| {
            view.crafter_built();
        });
    }
}
