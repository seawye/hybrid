//! How an explosion of the data packs looks and acts (`Level.ExplosionInteraction`,
//! `ExplosionDamageCalculator` settings, particles and sounds).

use hybrid_base::BlockPos;
use hybrid_protocol::packets::play::clientbound::Particle;

/// What an explosion does to blocks (`Explosion.BlockInteraction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockInteraction {
    /// `KEEP`: blocks stay.
    Keep,
    /// `DESTROY`: blocks break and drop everything.
    Destroy,
    /// `DESTROY_WITH_DECAY`: blocks break and drops decay with the radius.
    DestroyWithDecay,
    /// `TRIGGER_BLOCK`: blocks react (buttons, doors) instead of breaking.
    TriggerBlock,
}

/// The exploding entity's `getBlockExplosionResistance` override.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlockResistance {
    /// The block's and fluid's own resistance.
    #[default]
    Default,
    /// `WitherSkull` (dangerous): at most 0.8 for blocks the wither can destroy.
    DangerousWitherSkull,
    /// `MinecartTNT`: rails and the blocks under them have no resistance and do not break.
    TntMinecart,
    /// `AbstractWindCharge.EXPLOSION_DAMAGE_CALCULATOR`: `#blocks_wind_charge_explosions` are
    /// immune.
    WindCharge,
    /// `RespawnAnchorBlock.explode` in water: the anchor's position resists like water.
    WaterAt(BlockPos),
    /// `SimpleExplosionDamageCalculator` with `immune_blocks` (an enchantment's `explode`):
    /// only the blocks of [`CustomExplosion::immune`] resist.
    Immune,
    /// `PrimedTnt.USED_PORTAL_DAMAGE_CALCULATOR`: nether portal blocks do not break.
    UsedPortal,
}

/// The parts of an enchantment's `explode` effect beyond [`ExplosionStyle`]: the immune
/// blocks and what the clients show.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomExplosion {
    /// `immune_blocks` as sorted block ids (with [`BlockResistance::Immune`]).
    pub immune: Vec<u16>,
    pub look: std::sync::Arc<ExplosionLook>,
}

/// The particles and sound of `ClientboundExplodePacket`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionLook {
    /// `smallParticle` (small explosions) and `largeParticle`.
    pub small: Particle,
    pub large: Particle,
    /// `blockParticles`: particle, scaling, speed and weight.
    pub block_particles: Vec<(Particle, f32, f32, i32)>,
    pub sound: String,
}

/// How an explosion treats entities (`ExplosionDamageCalculator`) and how clients show it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionStyle {
    /// `shouldDamageEntity`.
    pub damages_entities: bool,
    /// `getKnockbackMultiplier`.
    pub knockback: f64,
    /// The wind charge burst sound, see [`ExplosionEvent::wind_sound`].
    pub wind_sound: Option<&'static str>,
    /// The source's block resistance override.
    pub resistance: BlockResistance,
    /// `fire`: sets fire to some of the blown up positions (`createFire`).
    pub fire: bool,
    /// The damage is `badRespawnPointExplosion` (beds and respawn anchors).
    pub bad_respawn_point: bool,
    /// The damage type of an enchantment's explosion and whether the damage is caused by the
    /// exploding entity (`attribute_to_user`) instead of coming from the centre.
    pub damage: Option<(hybrid_item::damage::DamageKind, bool)>,
}

impl Default for ExplosionStyle {
    fn default() -> Self {
        ExplosionStyle {
            damages_entities: true,
            knockback: 1.0,
            wind_sound: None,
            resistance: BlockResistance::Default,
            fire: false,
            bad_respawn_point: false,
            damage: None,
        }
    }
}
