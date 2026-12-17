//! The lowest sky light source of each column of a chunk (`ChunkSkyLightSources`), kept with
//! the chunk by the light engine while the chunk is generated: every light step of the chunks
//! around it reads them, and finding them walks down every column.
//!
//! A value is a count of cells above the bottom of the world: the cells at and above it are
//! sky light sources. It follows from the column's blocks alone, and only from those at and
//! above the cell below it: a block changed lower down keeps it (`ChunkSkyLightSources.update`),
//! a change at or above that cell makes the column unknown until it is found again. Every block
//! write of the chunk goes through [`SkySources::changed`] (or forgets them all), so a known value
//! always matches the blocks.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, Ordering};

/// Columns of a chunk.
const COLUMNS: usize = 256;

/// A column whose lowest source is not known.
pub const UNKNOWN: u16 = u16::MAX;

/// The lowest sky light sources of the columns of a chunk (`x + z * 16`), each known or
/// [`UNKNOWN`]: none until the light engine first stores them. Light steps on other threads
/// share the chunk; each stores the values the same blocks give.
#[derive(Default)]
pub struct SkySources(OnceLock<Box<[AtomicU16; COLUMNS]>>);

impl SkySources {
    /// The values, if the light engine stored any.
    #[inline]
    pub fn get(&self) -> Option<&[AtomicU16; COLUMNS]> {
        self.0.get().map(|values| &**values)
    }

    /// The values, all unknown when first asked for.
    pub fn get_or_init(&self) -> &[AtomicU16; COLUMNS] {
        self.0
            .get_or_init(|| Box::new(std::array::from_fn(|_| AtomicU16::new(UNKNOWN))))
    }

    /// A block of column `column` changed at `cell` cells above the bottom of the world.
    #[inline]
    pub fn changed(&mut self, column: usize, cell: usize) {
        if let Some(values) = self.0.get_mut()
            && let Some(value) = values.get_mut(column)
        {
            let value = value.get_mut();
            if cell + 1 >= usize::from(*value) {
                *value = UNKNOWN;
            }
        }
    }

    /// Forgets all values (blocks written without telling which, or memory given back).
    #[inline]
    pub fn forget(&mut self) {
        self.0 = OnceLock::new();
    }

    /// Heap bytes of the values.
    pub fn heap_bytes(&self) -> usize {
        self.0
            .get()
            .map_or(0, |_| size_of::<[AtomicU16; COLUMNS]>())
    }
}

impl Clone for SkySources {
    fn clone(&self) -> Self {
        let copy = OnceLock::new();
        if let Some(values) = self.get() {
            let _ = copy.set(Box::new(std::array::from_fn(|column| {
                AtomicU16::new(values[column].load(Ordering::Relaxed))
            })));
        }
        SkySources(copy)
    }
}

impl std::fmt::Debug for SkySources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SkySources")
            .field(&self.get().is_some())
            .finish()
    }
}
