//! Random bytes of the system: keys, salts, nonces. Game randomness never comes from here (it is
//! seeded and Java-exact, `hybrid_base::random`).

use crate::Current;

/// The random source of a backend.
pub trait Random {
    /// A generator of the system's random bytes for the crates that take one (it implements
    /// `rand_core`'s `TryRng`).
    type Rng: Default;
}

/// The generator of the system's random bytes (it implements `rand_core`'s `TryRng`).
pub type SystemRng = <Current as Random>::Rng;
