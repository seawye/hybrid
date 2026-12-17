use crate::actions::{Game, ItemEntityActions};
use crate::item::ItemStack;
use crate::physics::Blocks;
use crate::state::Level;
use hybrid_base::{Aabb, BlockPos, Vec3};

impl ItemEntityActions for Game {
    #[inline(always)]
    fn are_mergable(a: &ItemStack, b: &ItemStack) -> bool {
        crate::item_entity::are_mergable(a, b)
    }
    #[inline(always)]
    fn block_speed_factor(
        block: &dyn Blocks,
        pos: Vec3,
        supporting: Option<BlockPos>,
        below_offset: f32,
    ) -> f32 {
        crate::item_entity::block_speed_factor(block, pos, supporting, below_offset)
    }
    #[inline(always)]
    fn collides(b: &Aabb, block: &dyn Blocks, scratch: &mut Vec<Aabb>) -> bool {
        crate::item_entity::collides(b, block, scratch)
    }
    #[inline(always)]
    fn collides_in_context(
        b: &Aabb,
        bottom: Option<f64>,
        block: &dyn Blocks,
        scratch: &mut Vec<Aabb>,
    ) -> bool {
        crate::item_entity::collides_in_context(b, bottom, block, scratch)
    }
    #[inline(always)]
    fn loaded_random(seed: i64) -> i64 {
        crate::item_entity::loaded_random(seed)
    }
    #[inline(always)]
    fn merge_stacks_max(to: &ItemStack, from: &mut ItemStack, max: i32) -> ItemStack {
        crate::item_entity::merge_stacks_max(to, from, max)
    }
    #[inline(always)]
    fn move_towards_closest_space(
        pos: Vec3,
        y: f64,
        velocity: Vec3,
        block: &dyn Blocks,
        random_float: &mut dyn FnMut() -> f32,
    ) -> Vec3 {
        crate::item_entity::move_towards_closest_space(pos, y, velocity, block, random_float)
    }
    #[inline(always)]
    fn snow_particles(level: &mut Level, pos: Vec3, snowflakes: &[i32]) {
        crate::item_entity::snow_particles(level, pos, snowflakes);
    }
    #[inline(always)]
    fn take_destroyed_contents(stack: &mut ItemStack) -> Vec<ItemStack> {
        crate::item_entity::take_destroyed_contents(stack)
    }
}
