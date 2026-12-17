use crate::item::ItemStack;
use crate::physics::Blocks;
use crate::state::Level;
use hybrid_base::{Aabb, BlockPos, Vec3};

pub(crate) trait ItemEntityActions {
    fn are_mergable(a: &ItemStack, b: &ItemStack) -> bool;
    fn block_speed_factor(
        block: &dyn Blocks,
        pos: Vec3,
        supporting: Option<BlockPos>,
        below_offset: f32,
    ) -> f32;
    fn collides(b: &Aabb, block: &dyn Blocks, scratch: &mut Vec<Aabb>) -> bool;
    fn collides_in_context(
        b: &Aabb,
        bottom: Option<f64>,
        block: &dyn Blocks,
        scratch: &mut Vec<Aabb>,
    ) -> bool;
    fn loaded_random(seed: i64) -> i64;
    fn merge_stacks_max(to: &ItemStack, from: &mut ItemStack, max: i32) -> ItemStack;
    fn move_towards_closest_space(
        pos: Vec3,
        y: f64,
        velocity: Vec3,
        block: &dyn Blocks,
        random_float: &mut dyn FnMut() -> f32,
    ) -> Vec3;
    fn snow_particles(level: &mut Level, pos: Vec3, snowflakes: &[i32]);
    fn take_destroyed_contents(stack: &mut ItemStack) -> Vec<ItemStack>;
}
