use crate::actions::{Game, MenuActions};
use crate::item::ItemStack;
use crate::state::menu::container::{ContainerMenu, MenuRequest};
use crate::state::{Entities, Level};
use hybrid_world::entity::EntityId;

impl MenuActions for Game {
    #[inline(always)]
    fn is_shulker_box(stack: &ItemStack) -> bool {
        crate::menu::container::is_shulker_box(stack)
    }
    #[inline(always)]
    fn open_requests(level: &mut Level, requests: Vec<MenuRequest>) {
        crate::menu::open_requests(level, requests);
    }
    #[inline(always)]
    fn close_for(level: &mut Level, player: EntityId) -> bool {
        crate::menu::container::close_for(level, player)
    }
    #[inline(always)]
    fn offers_replaced(menu: &mut ContainerMenu) {
        crate::menu::merchant::offers_replaced(menu);
    }
    #[inline(always)]
    fn mount_request(ents: &Entities, mount: EntityId, player: EntityId) -> Option<MenuRequest> {
        crate::menu::mount::request(ents, mount, player)
    }
    #[inline(always)]
    fn add_layer(stack: &mut ItemStack, pattern: u32, color: i32) {
        crate::menu::add_layer(stack, pattern, color);
    }
}
