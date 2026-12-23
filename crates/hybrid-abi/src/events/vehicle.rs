//! Event records of boats and minecarts.

use crate::prelude::*;

decl! {
    types {}
    consts {
        /// Flags of [`VehicleCollisionEvent::flags`].
        pub mod vehicle_collision: u32 {
            /// The vehicle does not pick the entity up; changeable.
            NO_PICKUP = 1,
            /// The vehicle and the entity do not push each other; changeable.
            NO_COLLISION = 2,
        }
    }
    structs {
        /// Since 1.5. `VEHICLE_DAMAGE` and `VEHICLE_DESTROY`.
        pub struct VehicleDamageEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The vehicle.
            pub vehicle: Uuid,
            /// The entity responsible ([`Uuid::NIL`] for none).
            pub attacker: Uuid,
            /// The damage type, e.g. `minecraft:player_attack`.
            pub damage_type: Key,
            /// The damage; changeable for `VEHICLE_DAMAGE`. Before 1.48 always 0 for
            /// `VEHICLE_DESTROY`.
            pub damage: f64,
            /// Since 1.49. The entity that hit it: the arrow of a shot, the attacker itself of a
            /// blow ([`Uuid::NIL`] for none).
            pub direct: Uuid,
        }
        /// Since 1.5. `VEHICLE_MOVE`.
        pub struct VehicleMoveEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The vehicle.
            pub vehicle: Uuid,
            /// Where it was at the start of the tick.
            pub from: Location,
            /// Where it is now.
            pub to: Location,
        }
        /// Since 1.5. `VEHICLE_BLOCK_COLLISION`.
        pub struct VehicleBlockEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The vehicle.
            pub vehicle: Uuid,
            /// The block it ran into.
            pub pos: BlockPos,
            /// Its velocity before the collision, in blocks per tick.
            pub velocity: Vec3,
        }
        /// Since 1.5. `VEHICLE_ENTITY_COLLISION`.
        pub struct VehicleCollisionEvent {
            /// Header; cancellable: neither push nor pick-up.
            pub header: EventHeader,
            /// The vehicle.
            pub vehicle: Uuid,
            /// The entity.
            pub entity: Uuid,
            /// Bits of [`vehicle_collision`].
            pub flags: u32,
        }
    }
}
