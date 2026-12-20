pub(crate) mod command_block {
    use crate::state::callback::{World, WorldTypes};

    use hybrid_base::Vec3;
    use hybrid_protocol::text::Component;
    use hybrid_world::entity::EntityId;

    /// `BaseCommandBlock`: the command, its last result and output.
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct BaseCommandBlock {
        /// `command`.
        pub command: String,
        /// `successCount`.
        pub success_count: i32,
        /// `customName`.
        pub custom_name: Option<Component>,
        /// `trackOutput`.
        pub track_output: bool,
        /// `lastOutput`.
        pub last_output: Option<Component>,
        /// `updateLastExecution`.
        pub update_last_execution: bool,
        /// `lastExecution` (-1: none).
        pub last_execution: i64,
    }

    /// `CommandBlockEntity`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CommandBlock {
        /// The command and its results.
        pub base: BaseCommandBlock,
        /// `powered`.
        pub powered: bool,
        /// `auto`.
        pub auto: bool,
        /// `conditionMet`.
        pub condition_met: bool,
    }

    /// What a command block or command block minecart runs (`createCommandSourceStack` of
    /// `BaseCommandBlock.performCommand`): permission level 2 (`GAMEMASTER`).
    #[derive(Clone, Debug)]
    pub struct CommandRun<'a> {
        /// The command, with its optional `/`.
        pub command: &'a str,
        /// The position of the source.
        pub pos: Vec3,
        /// `y_rot`, `x_rot` of the source.
        pub rot: (f32, f32),
        /// The block's name (`getName`); a minecart's source is the minecart itself.
        pub name: Component,
        /// The command block minecart the command runs as.
        pub entity: Option<EntityId>,
        /// `trackOutput`: the source takes messages; else it is `CommandSource.NULL`.
        pub track_output: bool,
    }

    /// What a command run left (`withCallback` and `CloseableCommandBlockSource`).
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CommandOutcome {
        /// The successful results.
        pub successes: i32,
        /// The last message the source took, if any.
        pub last_message: Option<Component>,
    }

    /// The server's command dispatcher, for command blocks and command block minecarts
    /// (`Commands.performPrefixedCommand`).
    pub trait CommandRunner<C: WorldTypes = World>: Send + Sync {
        /// Runs `run` on `level` (a new execution) and reports its results.
        fn run(&self, level: &mut C::Level, run: &CommandRun<'_>) -> CommandOutcome;

        /// `ComponentUtils.resolve` of `component` with a block's command source (a sign's
        /// `createCommandSourceStack(null, level, pos)`: "Sign" at `pos`, game master
        /// permissions, no entity); `None` when it fails.
        fn resolve(
            &self,
            level: &mut C::Level,
            component: &hybrid_protocol::text::Component,
            pos: Vec3,
        ) -> Option<hybrid_protocol::text::Component> {
            let _ = (level, component, pos);
            None
        }

        /// [`resolve`](Self::resolve) twice in a row, as a sign line and its filtered copy.
        fn resolve_twice(
            &self,
            level: &mut C::Level,
            component: &hybrid_protocol::text::Component,
            pos: Vec3,
        ) -> (
            Option<hybrid_protocol::text::Component>,
            Option<hybrid_protocol::text::Component>,
        ) {
            let first = self.resolve(level, component, pos);
            (first, self.resolve(level, component, pos))
        }

        /// `ServerFunctionManager.execute` of the function `id` as the enchantment effect
        /// `run_function` runs it: the server at game master level with suppressed output, as
        /// `entity` at `pos` with the rotation `rot` (yaw, pitch). Returns `false` for an unknown
        /// function.
        fn run_function(
            &self,
            level: &mut C::Level,
            id: &str,
            entity: hybrid_world::entity::EntityId,
            pos: Vec3,
            rot: (f32, f32),
        ) -> bool {
            let _ = (level, id, entity, pos, rot);
            false
        }
    }
}

pub(crate) mod jigsaw {
    /// `JigsawBlockEntity.JointType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Joint {
        Rollable,
        Aligned,
    }

    /// `JigsawBlockEntity`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Jigsaw {
        /// `name`.
        pub name: String,
        /// `target`.
        pub target: String,
        /// `pool`.
        pub pool: String,
        /// `finalState`.
        pub final_state: String,
        /// `joint`.
        pub joint: Joint,
        /// `placementPriority`.
        pub placement_priority: i32,
        /// `selectionPriority`.
        pub selection_priority: i32,
        /// The joint of the block's orientation, what loading data without a joint gives.
        pub(crate) state_joint: Joint,
    }
}

pub(crate) mod structure_block {
    use hybrid_base::BlockPos;
    use hybrid_worldgen::template::transform::{Mirror, Rotation};

    /// `StructureMode`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Mode {
        Save,
        #[default]
        Load,
        Corner,
        Data,
    }

    /// `StructureBlockEntity`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct StructureBlock {
        /// `structureName`.
        pub name: Option<String>,
        /// `author`.
        pub author: String,
        /// `metaData`.
        pub metadata: String,
        /// `structurePos`: the offset of the area from the block.
        pub offset: BlockPos,
        /// `structureSize`.
        pub size: BlockPos,
        /// `mirror`.
        pub mirror: Mirror,
        /// `rotation`.
        pub rotation: Rotation,
        /// `mode`.
        pub mode: Mode,
        /// `ignoreEntities`.
        pub ignore_entities: bool,
        /// `strict`.
        pub strict: bool,
        /// `powered`.
        pub powered: bool,
        /// `showAir`.
        pub show_air: bool,
        /// `showBoundingBox`.
        pub show_bounding_box: bool,
        /// `integrity`.
        pub integrity: f32,
        /// `seed`.
        pub seed: i64,
    }
}

pub(crate) mod test_block {
    /// `TestBlockMode`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum Mode {
        /// `start`: powered by the test when it starts.
        #[default]
        Start,
        /// `log`: logs its message when powered.
        Log,
        /// `fail`: fails the test when powered.
        Fail,
        /// `accept`: passes the test when powered.
        Accept,
    }

    /// `TestBlockEntity`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TestBlock {
        /// `mode` (the constructor takes the block state's).
        pub mode: Mode,
        /// `message`.
        pub message: String,
        /// `powered`.
        pub powered: bool,
        /// `triggered`: not saved.
        pub triggered: bool,
    }
}

pub(crate) mod test_instance {
    use hybrid_base::BlockPos;
    use hybrid_protocol::text::Component;
    use hybrid_worldgen::template::transform::Rotation;

    /// `TestInstanceBlockEntity.Status`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Status {
        /// `cleared`.
        #[default]
        Cleared,
        /// `running`.
        Running,
        /// `finished`.
        Finished,
    }

    /// `TestInstanceBlockEntity.Data`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Data {
        /// `test`: the id of a `minecraft:test_instance` entry.
        pub test: Option<String>,
        /// `size`: the untransformed structure size.
        pub size: [i32; 3],
        /// `rotation`: on top of the test's own.
        pub rotation: Rotation,
        /// `ignore_entities`.
        pub ignore_entities: bool,
        /// `status`.
        pub status: Status,
        /// `error_message`.
        pub error_message: Option<Component>,
    }

    /// `TestInstanceBlockEntity`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TestInstance {
        /// `data`.
        pub data: Data,
        /// `errorMarkers`: positions and texts of failed assertions.
        pub errors: Vec<(BlockPos, Component)>,
    }

    /// A `test_instance_block_action` of a player, handled by the server's game tests.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Action {
        /// The player's UUID.
        pub player: u128,
        /// The test instance block.
        pub pos: BlockPos,
        /// Init, query, set, reset, save, export, run.
        pub action: u8,
        /// The block's data as the player edited it.
        pub data: Data,
    }
}
