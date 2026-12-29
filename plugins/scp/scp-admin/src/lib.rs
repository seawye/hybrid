//! SCP admin permissions (`scp.admin.*`), command execution logic, and structured audit logs.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use hybrid_plugin::{Load, Mode, PermissionDefault, Result, Uuid};
use scp_core::{GameEffect, RoundWinner, ScpGameWorld};
use scp_protocol::{RoleId, ScpPacket, WarheadAction, ZoneId};
use scp_roles::profile_for;

/// Canonical admin permission nodes.
pub mod perms {
    pub const ROUND: &str = "scp.admin.round";
    pub const FORCECLASS: &str = "scp.admin.forceclass";
    pub const SPAWN: &str = "scp.admin.spawn";
    pub const NUKE: &str = "scp.admin.nuke";
    pub const FACILITY: &str = "scp.admin.facility";
    pub const BAN: &str = "scp.admin.ban";
    pub const SPECTATE: &str = "scp.admin.spectate";
    pub const ADMIN_TOOLS: &str = "scp.admin.tools";

    pub const ALL: &[&str] = &[
        ROUND,
        FORCECLASS,
        SPAWN,
        NUKE,
        FACILITY,
        BAN,
        SPECTATE,
        ADMIN_TOOLS,
    ];
}

/// Registers all `scp.admin.*` permission nodes on plugin load.
pub fn register_permissions<P: Send + 'static, M: Mode<P>>(load: &mut Load<P, M>) -> Result<()> {
    for node in perms::ALL {
        load.permission(node, PermissionDefault::Op)?;
    }
    Ok(())
}

/// Structured audit entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub unix_secs: u64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub details: String,
}

impl AuditEntry {
    pub fn format_json_line(&self) -> String {
        format!(
            "{{\"ts\":{},\"actor\":\"{}\",\"action\":\"{}\",\"target\":\"{}\",\"details\":\"{}\"}}",
            self.unix_secs,
            escape_json(&self.actor),
            escape_json(&self.action),
            escape_json(&self.target),
            escape_json(&self.details),
        )
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

/// Bounded in-memory + file-backed structured audit logger (`plugins/scp-admin/audit.log`).
#[derive(Debug)]
pub struct AuditLogger {
    log_path: Option<PathBuf>,
    recent: VecDeque<AuditEntry>,
    max_recent: usize,
}

impl Default for AuditLogger {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AuditLogger {
    pub fn new(log_path: Option<PathBuf>) -> Self {
        Self {
            log_path,
            recent: VecDeque::with_capacity(128),
            max_recent: 256,
        }
    }

    pub fn default_server_path(base_dir: &Path) -> PathBuf {
        base_dir.join("plugins").join("scp-admin").join("audit.log")
    }

    pub fn record(&mut self, actor: &str, action: &str, target: &str, details: &str) {
        let unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let entry = AuditEntry {
            unix_secs,
            actor: actor.to_owned(),
            action: action.to_owned(),
            target: target.to_owned(),
            details: details.to_owned(),
        };
        let line = entry.format_json_line();
        if self.recent.len() >= self.max_recent {
            self.recent.pop_front();
        }
        self.recent.push_back(entry);

        if let Some(path) = &self.log_path {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    pub fn recent(&self) -> &VecDeque<AuditEntry> {
        &self.recent
    }
}

/// Parses a case-insensitive role name for `/forceclass`.
pub fn parse_role_name(raw: &str) -> Option<RoleId> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "spectator" | "spec" => Some(RoleId::Spectator),
        "classd" | "class-d" | "dclass" => Some(RoleId::ClassD),
        "scientist" | "sci" => Some(RoleId::Scientist),
        "guard" | "facilityguard" => Some(RoleId::FacilityGuard),
        "mtfprivate" | "mtf_private" | "mtf" => Some(RoleId::MtfPrivate),
        "mtfsergeant" | "mtf_sergeant" => Some(RoleId::MtfSergeant),
        "mtfcaptain" | "mtf_captain" => Some(RoleId::MtfCaptain),
        "chaos" | "chaosconscript" => Some(RoleId::ChaosConscript),
        "chaosmarauder" | "marauder" => Some(RoleId::ChaosMarauder),
        "scp173" | "173" => Some(RoleId::Scp173),
        "scp096" | "096" => Some(RoleId::Scp096),
        "scp049" | "049" => Some(RoleId::Scp049),
        "scp106" | "106" => Some(RoleId::Scp106),
        "scp939" | "939" => Some(RoleId::Scp939),
        "scp0492" | "049-2" | "zombie" => Some(RoleId::Scp0492),
        _ => None,
    }
}

/// Parses an SCP anomaly kind for `/scp spawn <kind>`.
pub fn parse_scp_kind_role(raw: &str) -> Option<RoleId> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "173" | "scp173" | "scp-173" => Some(RoleId::Scp173),
        "096" | "scp096" | "scp-096" => Some(RoleId::Scp096),
        "049" | "scp049" | "scp-049" => Some(RoleId::Scp049),
        "106" | "scp106" | "scp-106" => Some(RoleId::Scp106),
        "939" | "scp939" | "scp-939" => Some(RoleId::Scp939),
        "0492" | "049-2" | "scp0492" => Some(RoleId::Scp0492),
        _ => None,
    }
}

/// Parses a facility zone for `/facility blackout <zone>`.
pub fn parse_zone_name(raw: &str) -> Option<ZoneId> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "lcz" | "light" | "lightcontainment" => Some(ZoneId::LightContainment),
        "hcz" | "heavy" | "heavycontainment" => Some(ZoneId::HeavyContainment),
        "ez" | "entrance" | "entrancezone" => Some(ZoneId::EntranceZone),
        "surface" | "surfacezone" => Some(ZoneId::SurfaceZone),
        "pocket" | "pd" | "pocketdimension" => Some(ZoneId::PocketDimension),
        _ => None,
    }
}

/// Executes `/round start|restart|end`.
pub fn exec_round_cmd(
    world: &mut ScpGameWorld,
    audit: &mut AuditLogger,
    actor: &str,
    sub: &str,
) -> std::result::Result<(String, Vec<GameEffect>), &'static str> {
    let effects = match sub {
        "start" => world.start_round(),
        "restart" => world.reset_to_lobby(),
        "end" => world.end_round(RoundWinner::Stalemate),
        _ => return Err("usage: /round <start|restart|end>"),
    };
    audit.record(actor, "round", sub, "executed");
    Ok((format!("Round action `{sub}` executed."), effects))
}

/// Executes `/forceclass <player> <role>`.
pub fn exec_forceclass_cmd(
    world: &mut ScpGameWorld,
    audit: &mut AuditLogger,
    actor: &str,
    target: Uuid,
    role: RoleId,
) -> std::result::Result<(String, Vec<GameEffect>), &'static str> {
    if !world.players.contains_key(&target.to_u128()) {
        return Err("target player is not online");
    }
    let effects = world.apply_role(target, role);
    let label = profile_for(role).display_name;
    audit.record(actor, "forceclass", &format!("{target:?}"), label);
    Ok((format!("Assigned role {label}."), effects))
}

/// Executes `/warhead arm|detonate|cancel`.
pub fn exec_warhead_cmd(
    world: &mut ScpGameWorld,
    audit: &mut AuditLogger,
    actor: &str,
    sub: &str,
) -> std::result::Result<(String, Vec<GameEffect>), &'static str> {
    let action = match sub {
        "arm" => WarheadAction::Arm,
        "disarm" => WarheadAction::Disarm,
        "detonate" => WarheadAction::StartDetonation,
        "cancel" => WarheadAction::CancelDetonation,
        _ => return Err("usage: /warhead <arm|disarm|detonate|cancel>"),
    };
    world.facility.warhead.handle_action(action)?;
    audit.record(actor, "warhead", sub, "status updated");
    let msg = world.facility.warhead.to_wire();
    Ok((
        format!("Alpha Warhead `{sub}` applied."),
        vec![GameEffect::BroadcastPacket(ScpPacket::Facility(msg))],
    ))
}

/// Executes `/facility blackout <zone>`.
pub fn exec_facility_blackout(
    world: &mut ScpGameWorld,
    audit: &mut AuditLogger,
    actor: &str,
    zone: ZoneId,
) -> (String, Vec<GameEffect>) {
    let idx = zone as usize;
    let current = world
        .facility
        .zone_flags
        .get(idx)
        .is_some_and(|f| f.blackout);
    let next = !current;
    let msg = world.facility.set_zone_blackout(zone, next);
    audit.record(
        actor,
        "facility_blackout",
        &format!("{zone:?}"),
        if next { "on" } else { "off" },
    );
    (
        format!(
            "Zone {zone:?} blackout {}.",
            if next { "enabled" } else { "disabled" }
        ),
        vec![GameEffect::BroadcastPacket(ScpPacket::Facility(msg))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_plugin::Vec3;
    use scp_protocol::{RoundPhase, WarheadStatus};

    #[test]
    fn admin_commands_mutate_state_and_write_audit_log() {
        let mut world = ScpGameWorld::default();
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        let pos = Vec3 {
            x: 0.0,
            y: 16.0,
            z: 0.0,
        };
        world.register_player(p1, "Admin".to_owned(), pos);
        world.register_player(p2, "Subject".to_owned(), pos);

        let temp_log =
            std::env::temp_dir().join(format!("scp_admin_audit_{}.log", std::process::id()));
        let _ = fs::remove_file(&temp_log);
        let mut audit = AuditLogger::new(Some(temp_log.clone()));

        let (_, _) = exec_round_cmd(&mut world, &mut audit, "Admin", "start").expect("start");
        assert_eq!(world.phase, RoundPhase::ActiveRound);

        let role = parse_role_name("mtfcaptain").expect("role parse");
        let (_, _) =
            exec_forceclass_cmd(&mut world, &mut audit, "Admin", p2, role).expect("forceclass");
        assert_eq!(
            world
                .players
                .get(&p2.to_u128())
                .expect("p2")
                .role_state
                .role,
            RoleId::MtfCaptain
        );

        let (_, _) = exec_warhead_cmd(&mut world, &mut audit, "Admin", "arm").expect("arm");
        let (_, _) =
            exec_warhead_cmd(&mut world, &mut audit, "Admin", "detonate").expect("detonate");
        assert_eq!(world.facility.warhead.status, WarheadStatus::Detonating);

        let zone = parse_zone_name("hcz").expect("zone");
        let (_, _) = exec_facility_blackout(&mut world, &mut audit, "Admin", zone);
        assert!(world.facility.zone_flags[ZoneId::HeavyContainment as usize].blackout);

        assert_eq!(audit.recent().len(), 5);
        let file_text = fs::read_to_string(&temp_log).expect("audit log written");
        assert!(file_text.contains("\"action\":\"warhead\""));
        let _ = fs::remove_file(&temp_log);
    }
}
