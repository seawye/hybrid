//! `FlowingFluid.shapes`: the shapes fluid clips take, one per fluid state for a whole server.
//!
//! Vanilla's `FlowingFluid.getShape` keeps one shape per `FluidState` in the fluid singleton
//! (`computeIfAbsent`): the box up to the height at the position asked first, a full block below
//! the same fluid, else the state's own height (the `getAmount() == 9` shortcut never applies,
//! no fluid state has 9). Its only caller is `ClipContext.getFluidShape`, so the first fluid clip
//! of a server decides how every later clip sees that state, in every dimension.
//!
//! [`FluidShapes`] is that cache for one server: the server hands the same one to all its
//! levels when they tick one after another (Vanilla's order, so the first clip is the same on
//! every run); with dimensions ticking in parallel each level keeps its own, so the answer
//! never depends on which thread asked first. Entries are written once and never change.

use std::sync::atomic::{AtomicU8, Ordering};

use hybrid_data::fluid::FluidState;

/// No shape yet.
const UNSET: u8 = 0;
/// The state's own height.
const OWN: u8 = 1;
/// A full block.
const FULL: u8 = 2;

/// The fluid shapes of a server ([module docs](self)).
pub struct FluidShapes {
    heights: [AtomicU8; 256],
}

impl Default for FluidShapes {
    fn default() -> Self {
        FluidShapes {
            heights: std::array::from_fn(|_| AtomicU8::new(UNSET)),
        }
    }
}

impl std::fmt::Debug for FluidShapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FluidShapes")
    }
}

impl FluidShapes {
    /// The height of the shape of `fluid` (not empty): the one already kept, else
    /// `full_here()` decides it (`true`: the same fluid is above the position asked) and it is
    /// kept. Of two threads asking at once for a new state, the first to store wins and both
    /// answer with its height.
    #[inline]
    pub fn height(&self, fluid: FluidState, full_here: impl FnOnce() -> bool) -> f64 {
        let slot = &self.heights[usize::from(fluid.0)];
        let kept = match slot.load(Ordering::Relaxed) {
            UNSET => {
                let new = if full_here() { FULL } else { OWN };
                match slot.compare_exchange(UNSET, new, Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => new,
                    Err(other) => other,
                }
            }
            kept => kept,
        };
        if kept == FULL {
            1.0
        } else {
            f64::from(fluid.info().own_height)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FluidShapes;
    use crate::mob::physics::{Blocks, clip_fluids};
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_data::block::{BlockState, ids};

    /// Water two deep (y 0 and 1) from x 0 on over stone, air above and beside it; with or
    /// without the server's shapes.
    struct Pool(Option<FluidShapes>);
    impl Blocks for Pool {
        fn state(&self, pos: BlockPos) -> BlockState {
            match pos.y {
                0 | 1 if pos.x >= 0 => ids::WATER.default_state(),
                ..0 => ids::STONE.default_state(),
                _ => BlockState::AIR,
            }
        }
        fn fluid_shapes(&self) -> Option<&FluidShapes> {
            self.0.as_ref()
        }
    }

    /// Whether a vertical clip down at x/z 0.5 meets the surface of the upper water at `y`.
    fn surface_at(pool: &Pool, y: f64) -> bool {
        clip_fluids(pool, Vec3::new(0.5, 3.0, 0.5), Vec3::new(0.5, 1.2, 0.5))
            .is_some_and(|(_, p)| (p.y - y).abs() < 1.0e-9)
    }

    #[test]
    fn first_fluid_clip_decides_the_shape_of_the_state() {
        let own_height = ids::WATER.default_state().fluid_state().info().own_height;
        let own = 1.0 + f64::from(own_height);
        assert!(surface_at(&Pool(None), own));
        // A source below a source first: every source clips as a full block from then on.
        let pool = Pool(Some(FluidShapes::default()));
        let into_lower = clip_fluids(&pool, Vec3::new(-0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5));
        assert!(into_lower.is_some());
        assert!(surface_at(&pool, 2.0));
        // The upper source first: its own height stays.
        let pool = Pool(Some(FluidShapes::default()));
        assert!(surface_at(&pool, own));
        assert!(surface_at(&pool, own));
    }

    /// `cargo test -p hybrid-game --release --lib fluid_shapes -- --ignored --nocapture`:
    /// fluid clips per second through the pool, with the shapes kept and with the height
    /// read at every position (the way before the cache).
    #[test]
    #[ignore = "micro benchmark"]
    fn bench_fluid_clips() {
        for kept in [false, true] {
            let pool = Pool(kept.then(FluidShapes::default));
            let start = std::time::Instant::now();
            let mut hits = 0u32;
            for i in 0..2_000_000u32 {
                let x = f64::from(i % 97) * 0.13;
                let from = Vec3::new(x, 3.5, 0.3);
                let to = Vec3::new(x + 2.7, 0.4, 1.9);
                hits += u32::from(std::hint::black_box(clip_fluids(&pool, from, to)).is_some());
            }
            let secs = start.elapsed().as_secs_f64();
            println!(
                "kept {kept}: {:.1} ns per clip ({hits} hits)",
                secs * 1e9 / 2e6
            );
        }
    }
}
