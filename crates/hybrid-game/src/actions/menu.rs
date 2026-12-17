use crate::item::ItemStack;
use crate::state::menu::container::{ContainerMenu, MenuRequest};
use crate::state::{Entities, Level};
use hybrid_world::entity::EntityId;

pub(crate) trait MenuActions {
    fn is_shulker_box(stack: &ItemStack) -> bool;
    fn open_requests(level: &mut Level, requests: Vec<MenuRequest>);
    fn close_for(level: &mut Level, player: EntityId) -> bool;
    fn offers_replaced(menu: &mut ContainerMenu);
    fn mount_request(ents: &Entities, mount: EntityId, player: EntityId) -> Option<MenuRequest>;
    fn add_layer(stack: &mut ItemStack, pattern: u32, color: i32);
}
