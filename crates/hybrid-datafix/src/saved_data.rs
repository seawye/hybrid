//! The fixes of saved data files (`data/**.dat`, Vanilla's `SAVED_DATA_*` types) since 1.20.
//! Vanilla runs them whenever it reads such a file (`SavedDataStorage`) and writes the file
//! again only when its data changes; `hybrid_storage::saved_data::read_saved_data` does the
//! same.

use hybrid_nbt::{Compound, List, Tag};

use super::{fix_block_pos, fix_inline_block_pos, int_or, list_mut, rename, rename_and_fix, text};

/// The text component steps (`UnflattenTextComponentFix` and the two fixes after it).
const TEXT_STEPS: [i32; 3] = [4290_0, 4291_0, 4292_0];

/// Upgrades the `data` compound of the saved data `id` (e.g. `minecraft:raids`,
/// `minecraft:maps/3`) that was written with `data_version`, in place. Ids without fixes since
/// 1.20 are left as they are.
pub fn upgrade_saved_data(id: &str, data: &mut Compound, data_version: i64) {
    let runs = |key: i32| data_version * 10 < i64::from(key);
    let id = id.strip_prefix("minecraft:").unwrap_or("");
    match id {
        "random_sequences" if runs(3565_0) => {
            // `RandomSequenceSettingsFix`: the sequences move into `sequences`.
            let sequences = std::mem::take(data);
            data.insert("sequences", sequences);
        }
        "scoreboard" => scoreboard(data, &runs),
        "custom_boss_events" => {
            for key in TEXT_STEPS.into_iter().filter(|&k| runs(k)) {
                for (_, event) in data.iter_mut() {
                    if let Tag::Compound(event) = event {
                        text::field_step(event, "Name", key);
                    }
                }
            }
        }
        "chunk_tickets" => tickets(data, &runs),
        "raids" if runs(4309_0) => raids(data),
        "world_border" if runs(4657_0) => {
            // `WorldBorderWarningTimeFix`: seconds become ticks.
            let seconds = int_or(data.get("warning_time"), 15);
            data.insert("warning_time", seconds.wrapping_mul(20));
        }
        _ if id.starts_with("maps/") && id != "maps/last_id" => map(data, &runs),
        _ => {}
    }
}

/// `ScoreboardDisplaySlotFix` (3566) and the text components of objectives, teams and scores.
fn scoreboard(data: &mut Compound, runs: &dyn Fn(i32) -> bool) {
    if runs(3566_0)
        && let Some(Tag::Compound(slots)) = data.get_mut("DisplaySlots")
    {
        let old = std::mem::take(slots);
        for (key, value) in old.into_entries() {
            let key = display_slot(&key).map_or(key, str::to_owned);
            slots.insert(key, value);
        }
    }
    for key in TEXT_STEPS.into_iter().filter(|&k| runs(k)) {
        for (list, fields) in [
            ("Objectives", &["DisplayName"][..]),
            (
                "Teams",
                &["DisplayName", "MemberNamePrefix", "MemberNameSuffix"][..],
            ),
            ("PlayerScores", &["display"][..]),
        ] {
            for entry in list_mut(data, list).into_iter().flatten() {
                if let Tag::Compound(entry) = entry {
                    for field in fields {
                        text::field_step(entry, field, key);
                    }
                }
            }
        }
    }
}

/// The name of an old display slot key (`slot_<n>`).
fn display_slot(key: &str) -> Option<&'static str> {
    const SLOTS: [&str; 19] = [
        "list",
        "sidebar",
        "below_name",
        "sidebar.team.black",
        "sidebar.team.dark_blue",
        "sidebar.team.dark_green",
        "sidebar.team.dark_aqua",
        "sidebar.team.dark_red",
        "sidebar.team.dark_purple",
        "sidebar.team.gold",
        "sidebar.team.gray",
        "sidebar.team.dark_gray",
        "sidebar.team.blue",
        "sidebar.team.green",
        "sidebar.team.aqua",
        "sidebar.team.red",
        "sidebar.team.light_purple",
        "sidebar.team.yellow",
        "sidebar.team.white",
    ];
    let n: usize = key.strip_prefix("slot_")?.parse().ok()?;
    SLOTS.get(n).copied()
}

/// `ForcedChunkToTicketFix` (4297) and `ChunkTicketUnpackPosFix` (4309).
fn tickets(data: &mut Compound, runs: &dyn Fn(i32) -> bool) {
    if runs(4297_0)
        && let Some(forced) = data.remove("Forced")
    {
        let packed: Vec<i64> = match forced {
            Tag::LongArray(packed) => packed,
            Tag::List(List(items)) => items.iter().filter_map(Tag::as_i64).collect(),
            _ => Vec::new(),
        };
        let tickets = packed
            .into_iter()
            .map(|pos| {
                Tag::Compound(
                    Compound::with_capacity(4)
                        .with("type", "minecraft:forced")
                        .with("level", 31)
                        .with("ticks_left", 0i64)
                        .with("chunk_pos", pos),
                )
            })
            .collect();
        data.insert("tickets", List(tickets));
    }
    if runs(4309_0) {
        for ticket in list_mut(data, "tickets").into_iter().flatten() {
            if let Tag::Compound(ticket) = ticket
                && let Some(pos) = ticket.get_mut("chunk_pos")
            {
                let key = pos.as_i64().unwrap_or(0);
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "`ChunkPos.getX`/`getZ` of the packed long"
                )]
                let (x, z) = (key as i32, (key >> 32) as i32);
                *pos = Tag::IntArray(vec![x, z]);
            }
        }
    }
}

/// `RaidRenamesDataFix` (4309).
fn raids(data: &mut Compound) {
    rename_and_fix(data, "Raids", "raids", |raids| {
        let Tag::List(List(mut raids)) = raids else {
            return raids;
        };
        for raid in &mut raids {
            if let Tag::Compound(raid) = raid {
                fix_inline_block_pos(raid, "CX", "CY", "CZ", "center");
                for (old, new) in [
                    ("Id", "id"),
                    ("Started", "started"),
                    ("Active", "active"),
                    ("TicksActive", "ticks_active"),
                    ("BadOmenLevel", "raid_omen_level"),
                    ("GroupsSpawned", "groups_spawned"),
                    ("PreRaidTicks", "cooldown_ticks"),
                    ("PostRaidTicks", "post_raid_ticks"),
                    ("TotalHealth", "total_health"),
                    ("NumGroups", "group_count"),
                    ("Status", "status"),
                    ("HeroesOfTheVillage", "heroes_of_the_village"),
                ] {
                    rename(raid, old, new);
                }
            }
        }
        Tag::List(List(raids))
    });
    rename(data, "Tick", "tick");
    rename(data, "NextAvailableID", "next_id");
}

/// Map data: `MapBannerBlockPosFormatFix` (3807.1), `BlockPosFormatAndRenamesFix` (3813) and
/// the banner names' text components.
fn map(data: &mut Compound, runs: &dyn Fn(i32) -> bool) {
    if runs(3807_1) {
        for banner in list_mut(data, "banners").into_iter().flatten() {
            if let Tag::Compound(banner) = banner
                && let Some(pos) = banner.remove("Pos")
            {
                banner.insert("Pos", fix_block_pos(pos));
            }
        }
    }
    if runs(3813_0) {
        for frame in list_mut(data, "frames").into_iter().flatten() {
            if let Tag::Compound(frame) = frame {
                rename_and_fix(frame, "Pos", "pos", fix_block_pos);
                rename(frame, "Rotation", "rotation");
                rename(frame, "EntityId", "entity_id");
            }
        }
    }
    for banner in list_mut(data, "banners").into_iter().flatten() {
        if let Tag::Compound(banner) = banner {
            if runs(3813_0) {
                rename(banner, "Pos", "pos");
                rename(banner, "Color", "color");
                rename(banner, "Name", "name");
            }
            for key in TEXT_STEPS.into_iter().filter(|&k| runs(k)) {
                text::field_step(banner, "name", key);
            }
        }
    }
}
