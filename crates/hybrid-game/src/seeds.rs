//! Entity seeds, UUIDs, sound seeds and the parity seed streams of a level ([`Seeds`]).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};

/// The seed sources of one level that Vanilla keeps outside the level's random: every new
/// entity gets a fresh random (`RandomSource.create()`), sounds take their seeds from
/// `Level.soundSeedGenerator`, so creating an entity or playing a sound draws nothing from the
/// level's or another entity's random.
///
/// Normally the seeds are unique (a lock-free counter, safe from the parallel tick phases).
/// The parity scenarios replace them with the streams of [`ParitySeeds`], which all levels of
/// one scenario share, in creation order across the levels like Vanilla's recorder.
///
/// A handle: clones share the same sources (so code can hold one while it borrows the level).
#[derive(Clone, Debug, Default)]
pub struct Seeds(Arc<SeedSources>);

#[derive(Debug)]
struct SeedSources {
    /// The state of the unique seeds.
    unique: AtomicU64,
    /// The shared parity streams, once set.
    parity: std::sync::OnceLock<Arc<Mutex<ParitySeeds>>>,
}

/// The seed streams of a parity scenario, shared by its levels ([`Seeds::share_parity`]).
#[derive(Debug, Default)]
pub struct ParitySeeds {
    /// The stream new entities take their seeds from (`None`: unique seeds).
    stream: Option<LegacyRandom>,
    /// The last seed the stream gave a new entity, for its UUID ([`Seeds::parity_uuid`]).
    pending: Option<i64>,
    /// The seed of every shuffled behaviour list's own random (`None`: unique seeds).
    shuffle: Option<i64>,
    /// The random of entities that is not the level random ([`Seeds::with_entity_random`]),
    /// once reseeded.
    entity_random: Option<LegacyRandom>,
    /// The seeds of the next player spawn searches' randoms, in order (then the shuffle seed).
    spawn: std::collections::VecDeque<i64>,
    /// The UUIDs of new entities without a parity seed, while collected
    /// ([`ParitySeeds::collect_unseeded`]).
    unseeded: Option<Vec<u128>>,
}

impl ParitySeeds {
    /// From now on new entities take their seeds from a legacy random seeded with `seed`, in
    /// creation order (`None`: unique seeds again). A stream seed no UUID took yet is dropped:
    /// it belongs to the earlier stream.
    pub fn set_entity_stream(&mut self, seed: Option<i64>) {
        self.stream = seed.map(LegacyRandom::new);
        self.pending = None;
    }

    /// Seed that resumes the deterministic constructor stream at its current draw.
    pub fn resume_seed(&self) -> Option<i64> {
        self.stream.as_ref().map(|r| r.state() ^ 0x5_DEEC_E66D)
    }

    /// From now on every new shuffled behaviour list seeds its random with `seed` (`None`:
    /// unique seeds).
    pub fn set_shuffle_seed(&mut self, seed: Option<i64>) {
        self.shuffle = seed;
    }

    /// The next player spawn searches seed their randoms with `seeds`, in order
    /// ([`Seeds::parity_spawn_seed`]).
    pub fn set_spawn_seeds(&mut self, seeds: &[i64]) {
        self.spawn = seeds.iter().copied().collect();
    }

    /// Reseeds the random of [`Seeds::with_entity_random`].
    pub fn seed_entity_random(&mut self, seed: i64) {
        self.entity_random = Some(LegacyRandom::new(seed));
    }

    /// From now on the UUIDs of new entities that take a unique seed (no stream seed, not
    /// loaded from storage) are collected for [`Self::take_unseeded`].
    pub fn collect_unseeded(&mut self) {
        self.unseeded = Some(Vec::new());
    }

    /// The UUIDs collected since [`Self::collect_unseeded`]; the collection stops.
    pub fn take_unseeded(&mut self) -> Vec<u128> {
        self.unseeded.take().unwrap_or_default()
    }
}

/// Golden-ratio step of the unique seeds (SplitMix64).
const UNIQUE_STEP: u64 = 0x9E37_79B9_7F4A_7C15;

/// `RandomSupport.generateUniqueSeed` (what `RandomSource.create()` seeds with): a
/// process-wide uniquifier mixed with the time, so two levels never share a sequence.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the low bits of the time suffice"
)]
pub fn generate_unique_seed() -> u64 {
    static UNIQUIFIER: AtomicU64 = AtomicU64::new(8_682_522_807_148_012);
    let unique = UNIQUIFIER
        .update(Ordering::Relaxed, Ordering::Relaxed, |u| {
            u.wrapping_mul(1_181_783_497_276_652_981)
        })
        .wrapping_mul(1_181_783_497_276_652_981);
    let nanos = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    unique ^ nanos
}

impl Default for SeedSources {
    fn default() -> Self {
        SeedSources {
            unique: AtomicU64::new(generate_unique_seed()),
            parity: std::sync::OnceLock::new(),
        }
    }
}

/// Mixed into a stream seed for the entity's UUID, so the UUID's random is not the entity's.
const UUID_SALT: i64 = 0x5555_5555_5555_5555;

impl Seeds {
    /// Shares the parity streams `parity` with this level (all levels of a parity scenario
    /// share one); `false` if the level has its own already.
    pub fn share_parity(&self, parity: Arc<Mutex<ParitySeeds>>) -> bool {
        self.0.parity.set(parity).is_ok()
    }

    /// The parity streams of this level; made (unshared) if it has none yet.
    pub fn parity_mut(&self) -> std::sync::MutexGuard<'_, ParitySeeds> {
        self.0
            .parity
            .get_or_init(Arc::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The shared parity streams, if set.
    pub fn parity(&self) -> Option<&Arc<Mutex<ParitySeeds>>> {
        self.0.parity.get()
    }

    fn with_parity<R>(&self, f: impl FnOnce(&mut ParitySeeds) -> Option<R>) -> Option<R> {
        let parity = self.0.parity.get()?;
        f(&mut parity.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// A unique seed (SplitMix64 over a lock-free counter).
    pub fn unique(&self) -> i64 {
        let mut z = self
            .0
            .unique
            .fetch_add(UNIQUE_STEP, Ordering::Relaxed)
            .wrapping_add(UNIQUE_STEP);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)).cast_signed()
    }

    /// The seed of a newly created entity's own random (the `Entity` constructor's
    /// `RandomSource.create()`).
    pub fn entity_seed(&self) -> i64 {
        self.with_parity(|p| {
            let seed = p.stream.as_mut()?.next_long();
            p.pending = Some(seed);
            Some(seed)
        })
        .unwrap_or_else(|| self.unique())
    }

    /// The seeds of `count` entities that an entity's constructor creates right after it took
    /// its own (the dragon's parts): drawn like [`Self::entity_seed`], but the entity's seed
    /// stays the one its UUID comes from ([`Self::parity_uuid`]).
    pub fn inner_entity_seeds(&self, count: usize) {
        let streamed = self.with_parity(|p| {
            let s = p.stream.as_mut()?;
            for _ in 0..count {
                s.next_long();
            }
            Some(())
        });
        if streamed.is_none() {
            for _ in 0..count {
                self.unique();
            }
        }
    }

    /// In parity scenarios the UUID of the entity that just took a seed from the stream:
    /// `createInsecureUUID` of a random seeded with that seed and [`UUID_SALT`]. Vanilla's
    /// UUIDs come from a unique seed, and since 26.4 they seed what orbs and fishing hooks draw
    /// (`setSynchronizedRandomSeed`); the recorder pins them the same way.
    pub fn parity_uuid(&self) -> Option<u128> {
        self.with_parity(|p| p.pending.take())
            .map(|seed| random_uuid(&mut LegacyRandom::new(seed ^ UUID_SALT)))
    }

    /// A seed for what Vanilla draws from a new entity's random before the entity gets its
    /// seed (`defineSynchedData` in the `Entity` constructor): unique, never from the stream.
    pub fn unique_seed(&self) -> i64 {
        self.unique()
    }

    /// The seed of a new shuffled behaviour list's own random (`ShufflingList.random`, a
    /// `RandomSource.create()` of its own): unique, or the parity seed.
    pub fn shuffle_seed(&self) -> i64 {
        self.parity_shuffle_seed().unwrap_or_else(|| self.unique())
    }

    /// The parity shuffle seed, if set: the wandering trader spawner's random takes it too,
    /// like in Vanilla's recorder.
    pub fn parity_shuffle_seed(&self) -> Option<i64> {
        self.with_parity(|p| p.shuffle)
    }

    /// The seed of a player spawn search's random (`PlayerSpawnFinder`), if parity seeds are
    /// set: the next of [`ParitySeeds::set_spawn_seeds`], then the shuffle seed.
    pub fn parity_spawn_seed(&self) -> Option<i64> {
        self.with_parity(|p| p.spawn.pop_front().or(p.shuffle))
    }

    /// `Mth.createInsecureUUID(entity.random)` of a new entity: the parity UUID of the entity
    /// that just took a stream seed, otherwise unique; draws from no game random.
    pub fn uuid(&self) -> u128 {
        if let Some(uuid) = self.parity_uuid() {
            return uuid;
        }
        let most = self.unique().cast_unsigned() & !0xF000 | 0x4000;
        let least = self.unique().cast_unsigned() & 0x3FFF_FFFF_FFFF_FFFF | 0x8000_0000_0000_0000;
        let uuid = (u128::from(most) << 64) | u128::from(least);
        self.with_parity(|p| {
            p.unseeded.as_mut()?.push(uuid);
            Some(())
        });
        uuid
    }

    /// The seed of a sound (`Level.soundSeedGenerator`, a random of its own that Vanilla
    /// never seeds).
    pub fn sound_seed(&self) -> i64 {
        self.unique()
    }

    /// Runs `f` with the random of entities that is not the level random (`Entity.random` of
    /// orbs and players: pickup choice and Mending): a fresh unique random, or the reseeded
    /// parity random.
    pub fn with_entity_random<R>(&self, f: impl FnOnce(&mut LegacyRandom) -> R) -> R {
        if let Some(parity) = self.0.parity.get() {
            let mut p = parity.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(random) = &mut p.entity_random {
                return f(random);
            }
        }
        f(&mut LegacyRandom::new(self.unique()))
    }
}

/// The seed of a newly created entity's own random ([`Seeds::entity_seed`]).
pub fn new_entity_seed(seeds: &Seeds) -> i64 {
    seeds.entity_seed()
}

/// A unique seed of a new entity's own random ([`Seeds::unique_seed`]).
pub fn new_unique_seed(seeds: &Seeds) -> i64 {
    seeds.unique_seed()
}

/// The seed of a new shuffled behaviour list's random ([`Seeds::shuffle_seed`]).
pub fn new_shuffle_seed(seeds: &Seeds) -> i64 {
    seeds.shuffle_seed()
}

/// The UUID of a new entity ([`Seeds::uuid`]): draws from no game random.
pub fn new_uuid(seeds: &Seeds) -> u128 {
    seeds.uuid()
}

/// The UUID, yaw, motion and random state ([`crate::item_entity::ItemData::random`]) of a new
/// item entity (`new ItemEntity(level, x, y, z, stack)`): the constructor draws `bobOffs`, the
/// yaw and the motion from the item's own random, which takes its seed from the entity seed
/// stream. Throws replace the motion afterwards.
pub fn new_item_entity(seeds: &Seeds) -> (u128, f32, Vec3, i64) {
    let mut own = LegacyRandom::new(seeds.entity_seed());
    // `bobOffs`, then the yaw.
    let _bob = own.next_float();
    let y_rot = own.next_float() * 360.0;
    let x = own.next_double() * 0.2 - 0.1;
    let z = own.next_double() * 0.2 - 0.1;
    (seeds.uuid(), y_rot, Vec3::new(x, 0.2, z), own.state())
}

/// The UUID, yaw and random state of a new item entity made with its motion
/// (`new ItemEntity(level, x, y, z, stack, dx, dy, dz)`): the constructor draws only `bobOffs`
/// and the yaw from the item's own random.
pub fn new_item_entity_with_motion(seeds: &Seeds) -> (u128, f32, i64) {
    let mut own = LegacyRandom::new(seeds.entity_seed());
    let _bob = own.next_float();
    let y_rot = own.next_float() * 360.0;
    (seeds.uuid(), y_rot, own.state())
}

/// The UUID of a new entity that keeps no random of its own here (items): it still takes its
/// seed from the entity seed stream, so the entities created after it get Vanilla's seeds.
pub fn new_entity_uuid(seeds: &Seeds) -> u128 {
    seeds.entity_seed();
    seeds.uuid()
}

/// A random UUID (`Mth.createInsecureUUID`).
pub fn random_uuid(random: &mut impl RandomSource) -> u128 {
    let most = random.next_long().cast_unsigned() & !0xF000 | 0x4000;
    let least = random.next_long().cast_unsigned() & 0x3FFF_FFFF_FFFF_FFFF | 0x8000_0000_0000_0000;
    (u128::from(most) << 64) | u128::from(least)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new stream starts without the seed the earlier stream's last entity left for its
    /// UUID: otherwise the next UUID would depend on what ran before.
    #[test]
    fn new_stream_drops_the_pending_uuid_seed() {
        let seeds = Seeds::default();
        seeds.parity_mut().set_entity_stream(Some(1));
        let _ = seeds.entity_seed();
        seeds.parity_mut().set_entity_stream(Some(1));
        assert_eq!(seeds.parity_uuid(), None);
        let _ = seeds.entity_seed();
        assert!(seeds.parity_uuid().is_some());
        seeds.parity_mut().set_entity_stream(None);
        assert_eq!(seeds.parity_uuid(), None);
    }

    #[test]
    fn cloud_takes_a_constructor_seed_before_the_next_projectile() {
        let seeds = Seeds::default();
        seeds.parity_mut().set_entity_stream(Some(5));
        crate::effect::cloud::spawn_cloud(
            &seeds,
            &mut crate::state::Entities::new(),
            None,
            &hybrid_world::entity::NetworkIds::new(),
            Vec3::default(),
            crate::effect::cloud::CloudData::default(),
        );
        let mut expected = LegacyRandom::new(5);
        let _cloud = expected.next_long();
        assert_eq!(seeds.entity_seed(), expected.next_long());
    }

    /// Only entities without a stream seed are collected, and only until they are taken.
    #[test]
    fn collects_only_unseeded_uuids() {
        let seeds = Seeds::default();
        seeds.parity_mut().collect_unseeded();
        let (unique, ..) = new_item_entity(&seeds);
        seeds.parity_mut().set_entity_stream(Some(5));
        let _streamed = new_item_entity(&seeds);
        assert_eq!(seeds.parity_mut().take_unseeded(), vec![unique]);
        seeds.parity_mut().set_entity_stream(None);
        let _later = new_item_entity(&seeds);
        assert_eq!(seeds.parity_mut().take_unseeded(), Vec::<u128>::new());
    }

    /// Levels sharing the parity streams draw from one stream in creation order.
    #[test]
    fn shared_parity_is_one_stream() {
        let shared: Arc<Mutex<ParitySeeds>> = Arc::default();
        let (a, b) = (Seeds::default(), Seeds::default());
        a.share_parity(Arc::clone(&shared));
        b.share_parity(Arc::clone(&shared));
        a.parity_mut().set_entity_stream(Some(5));
        let mut expected = LegacyRandom::new(5);
        assert_eq!(a.entity_seed(), expected.next_long());
        assert_eq!(b.entity_seed(), expected.next_long());
    }
}
