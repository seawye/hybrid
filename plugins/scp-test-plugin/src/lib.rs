//! Verification plugin exercising all 14 Hybrid Plugin API areas plus the
//! `scp:handshake/v1` Configuration-phase `CustomPayload` & hold/accept/reject seam.

use hybrid_plugin::prelude::*;
use hybrid_plugin::services::{self, ServicePriority};
use hybrid_plugin::{BlockState, abi, info, network};

const CONFIG_DEFAULTS: &str = "\
strict-handshake = true
required-tag = \"scp:v1\"
welcome-message = \"SCP Foundation Site Access Granted\"
";

const HANDSHAKE_CHANNEL: &str = "scp:handshake/v1";
const STATE_CHANNEL: &str = "scp:state/v1";

struct ScpTestPlugin {
    strict_handshake: bool,
    required_tag: String,
    welcome_message: String,
    stone_key: Key,
    glowing_effect: Key,
    handshakes_started: u32,
    handshakes_accepted: u32,
    handshakes_rejected: u32,
    scheduled_runs: u32,
}

impl ScpTestPlugin {
    fn exercise_player_world_entity(
        &mut self,
        ctx: &Ctx<'_>,
        player_uuid: Uuid,
        world_handle: WorldHandle,
    ) -> Result<()> {
        let player = Player::new(player_uuid);
        let _ = player.send(text!("<gold>{}", self.welcome_message));
        let _ = player.action_bar(Text::plain("SCP-Test: Active"));
        let _ = player.title(&Text::plain("SCP"), &Text::plain("Verified"), 5, 20, 5);

        let world = ctx.world(world_handle);
        let origin = Vec3 {
            x: 0.0,
            y: 64.0,
            z: 0.0,
        };
        let target = Vec3 {
            x: 8.0,
            y: 64.0,
            z: 0.0,
        };
        let _ = world.raytrace(
            origin,
            target,
            abi::worlds::raytrace_flag::BLOCKS,
            player_uuid,
        );
        let _ = world.has_line_of_sight(origin, target);

        let block_pos = BlockPos { x: 0, y: 64, z: 0 };
        let _current_block = world.block(block_pos)?;
        let _ = world.set_block(
            block_pos,
            BlockState::parse(hybrid_plugin::keys::block::STONE.as_str())?,
        );

        let _ = player.eye_location();
        let _ = player.looking_at(&world, 16.0, abi::worlds::raytrace_flag::BLOCKS);

        let player_mut = ctx.player(player_uuid);
        let _ = player_mut.set_walk_speed(0.12);
        let _ = player_mut.set_spectator_target(None);
        let _ = player_mut.set_glowing(true);
        let _ = player_mut.set_scale(1.0);
        let _ = player_mut.add_effect(self.glowing_effect, 100, 0, 0);
        let _ = player_mut.remove_effect(self.glowing_effect);

        let stack = ItemStack::new(self.stone_key, 1)?;
        stack.set_count(2)?;
        let _ = player_mut.give(&stack);

        let menu = Menu::chest(1, Text::plain("SCP Loadout"));
        let _ = player_mut.open(&menu);
        Ok(())
    }
}

impl Plugin for ScpTestPlugin {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        info!("scp-test-plugin: loading");
        let cfg = load.config(CONFIG_DEFAULTS)?;
        let strict_handshake = cfg.bool_or("strict-handshake", true);
        let required_tag = cfg.string_or("required-tag", "scp:v1");
        let welcome_message = cfg.string_or("welcome-message", "Welcome");

        let stone_key = load.key(hybrid_plugin::keys::block::STONE.as_str())?;
        let glowing_effect = load.key(hybrid_plugin::keys::mob_effect::GLOWING.as_str())?;

        // Permissions + Commands
        load.permission("scp.test.admin", PermissionDefault::Op)?;
        load.command(
            Command::<Self>::literal("scptest")
                .requires("scp.test.admin")
                .executes(|this, ctx, inv| {
                    if let Ok(sender) = inv.player() {
                        let info = sender.info()?;
                        let _ = this.exercise_player_world_entity(ctx, sender.uuid(), info.world);
                    }
                    inv.reply(&Text::plain("scp-test-plugin OK"))?;
                    Ok(1)
                }),
        )?;

        // Network channels (play + configuration)
        load.channel(STATE_CHANNEL)?;
        load.config_channel(HANDSHAKE_CHANNEL)?;

        // Services contract (pure-Rust native provider, no Open Bukkit Layer)
        services::register_placeholders("scptest", ServicePriority::Normal, |_, params| {
            (params == "status").then(|| "ready".to_owned())
        })?;

        // Configuration-phase handshake events
        load.on::<event::ConfigStart>().handle(|this, _ctx, e| {
            this.handshakes_started = this.handshakes_started.saturating_add(1);
            let _ = network::hold_configuration(e.connection());
            let challenge = format!("CHALLENGE:{}", this.required_tag);
            let _ = network::send_config_plugin_message(
                e.connection(),
                HANDSHAKE_CHANNEL,
                challenge.as_bytes(),
            );
            Ok(())
        })?;

        load.on::<event::ConfigPluginMessage>()
            .handle(|this, _ctx, e| {
                if e.channel() != HANDSHAKE_CHANNEL {
                    return Ok(());
                }
                let accepted =
                    e.data() == this.required_tag.as_bytes() || e.data().starts_with(b"ACCEPT:");
                if accepted || !this.strict_handshake {
                    this.handshakes_accepted = this.handshakes_accepted.saturating_add(1);
                    network::release_configuration(e.connection())
                } else {
                    this.handshakes_rejected = this.handshakes_rejected.saturating_add(1);
                    network::disconnect_connection(
                        e.connection(),
                        Text::plain("Incompatible SCP client handshake"),
                    )
                }
            })?;

        // Play events
        load.on::<event::PlayerJoin>().handle(|this, ctx, e| {
            let _ = this.exercise_player_world_entity(ctx, e.player(), e.world());
            Ok(())
        })?;

        load.on::<event::PlayerPluginMessage>()
            .handle(|_this, _ctx, e| {
                if e.channel() == STATE_CHANNEL {
                    let _ = network::send(e.player(), &[], 0);
                }
                Ok(())
            })?;

        Ok(Self {
            strict_handshake,
            required_tag,
            welcome_message,
            stone_key,
            glowing_effect,
            handshakes_started: 0,
            handshakes_accepted: 0,
            handshakes_rejected: 0,
            scheduled_runs: 0,
        })
    }

    fn enable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        info!("scp-test-plugin: enabled");
        self.scheduled_runs = self.scheduled_runs.saturating_add(1);
        scheduler::run_on(Owner::Global, 0, |_ctx| {
            info!("scp-test-plugin: scheduled global task ran");
            Ok(())
        })?;
        Ok(())
    }

    fn disable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        info!("scp-test-plugin: disabled");
        Ok(())
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.handshakes_accepted.to_le_bytes().to_vec()
    }

    fn restore_state(&mut self, state: &[u8]) {
        if let Ok(bytes) = <[u8; 4]>::try_from(state) {
            self.handshakes_accepted = u32::from_le_bytes(bytes);
        }
    }
}

hybrid_plugin::export_plugin!(ScpTestPlugin);
