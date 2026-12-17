//! Frozen data shared by all dimensions. Standalone builds use the original single
//! installation. A library may retire a snapshot between server runs. Outstanding
//! readers own their snapshot, so retirement never invalidates a borrow.

pub mod fixed {
    pub use std::sync::OnceLock as Table;
    pub type Snapshot<T> = &'static T;
}

#[cfg(feature = "embedding")]
pub type Snapshot<T> = std::sync::Arc<T>;

#[cfg(feature = "embedding")]
#[derive(Debug)]
pub struct Table<T>(arc_swap::ArcSwapOption<T>);

#[cfg(feature = "embedding")]
impl<T> Table<T> {
    pub const fn new() -> Self {
        Self(arc_swap::ArcSwapOption::const_empty())
    }
    #[inline]
    pub fn get(&self) -> Option<Snapshot<T>> {
        self.0.load_full()
    }
    pub fn set(&self, value: T) -> Result<(), AlreadySet> {
        let old = self
            .0
            .compare_and_swap(&None::<Snapshot<T>>, Some(Snapshot::new(value)));
        if old.is_none() {
            Ok(())
        } else {
            Err(AlreadySet)
        }
    }
    pub fn clear(&self) {
        self.0.store(None);
    }
}
#[cfg(feature = "embedding")]
impl<T> Default for Table<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub struct AlreadySet;
