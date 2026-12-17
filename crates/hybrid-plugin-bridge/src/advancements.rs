//! `hybrid.advancements` for plugins: the advancements of the data packs and the
//! progress of players.

use hybrid_abi::advancements::{
    AdvancementDisplay, AdvancementInfo, AdvancementRequirement, CriterionProgress, ToastSpec,
    advancement_frame,
};
use hybrid_abi::{Items, Str, Uuid as AbiUuid, item_stack};
use hybrid_game::advancements::Frame;
use hybrid_game::item::ItemStack;
use hybrid_plugin_host::api::{AdvancementsGlobal, AdvancementsRead, Caller, Error, Result};
use hybrid_protocol::packets::play::clientbound::{
    AdvancementDisplay as WireDisplay, AdvancementEntry, AdvancementProgress, UpdateAdvancements,
};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Identifier;

use super::{LevelView, PluginWorld, ReadWorld, Services};
use hybrid_data::registry::qualify;

impl AdvancementsGlobal for Services {
    fn list(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let set = self.live()?.parts().systems.game.advancements();
        for (_, a) in set.iter() {
            out(&Str::new(&a.id));
        }
        Ok(())
    }

    fn info(
        &self,
        _caller: &Caller<'_>,
        key: &str,
        out: &mut dyn FnMut(&AdvancementInfo),
    ) -> Result<()> {
        let set = self.live()?.parts().systems.game.advancements();
        let index = set
            .index(&qualify(key))
            .ok_or_else(|| Error::not_found("no such advancement"))?;
        let a = set
            .get(index)
            .ok_or_else(|| Error::not_found("no such advancement"))?;
        let id_of = |i: u32| set.get(i).map_or(String::new(), |p| p.id.clone());
        let parent = a.parent.map_or(String::new(), id_of);
        let root = id_of(set.root(index));
        let children: Vec<String> = a.children.iter().map(|&c| id_of(c)).collect();
        let children: Vec<Str> = children.iter().map(|c| Str::new(c)).collect();
        let criteria: Vec<Str> = a.criteria.iter().map(|c| Str::new(&c.name)).collect();
        let lists: Vec<Vec<Str>> = a
            .requirements
            .iter()
            .map(|list| {
                list.iter()
                    .filter_map(|&c| a.criteria.get(usize::from(c)))
                    .map(|c| Str::new(&c.name))
                    .collect()
            })
            .collect();
        let requirements: Vec<AdvancementRequirement> = lists
            .iter()
            .map(|l| AdvancementRequirement {
                criteria: Items::new(l),
            })
            .collect();
        let name = a.name().to_json_string();
        let entry = a.entry();
        let (title, description) = a
            .display
            .as_ref()
            .map_or((String::new(), String::new()), |d| {
                (d.title.to_json_string(), d.description.to_json_string())
            });
        let background = a
            .display
            .as_ref()
            .and_then(|d| d.background.clone())
            .unwrap_or_default();
        let display = match &a.display {
            Some(d) => AdvancementDisplay {
                title: Str::new(&title),
                description: Str::new(&description),
                icon: self.stacks.insert(ItemStack::new(d.icon.0, d.icon.1))?,
                background: Str::new(&background),
                frame: match d.frame {
                    Frame::Task => advancement_frame::TASK,
                    Frame::Challenge => advancement_frame::CHALLENGE,
                    Frame::Goal => advancement_frame::GOAL,
                },
                show_toast: u32::from(d.show_toast),
                announce_to_chat: u32::from(d.announce_to_chat),
                hidden: u32::from(d.hidden),
                x: entry.x,
                y: entry.y,
            },
            None => AdvancementDisplay {
                title: Str::new(""),
                description: Str::new(""),
                icon: item_stack::EMPTY,
                background: Str::new(""),
                frame: advancement_frame::TASK,
                show_toast: 0,
                announce_to_chat: 0,
                hidden: 0,
                x: 0.0,
                y: 0.0,
            },
        };
        out(&AdvancementInfo {
            size: hybrid_abi::size_of::<AdvancementInfo>(),
            key: Str::new(&a.id),
            parent: Str::new(&parent),
            root: Str::new(&root),
            children: Items::new(&children),
            criteria: Items::new(&criteria),
            requirements: Items::new(&requirements),
            name: Str::new(&name),
            has_display: u32::from(a.display.is_some()),
            display,
            reward_experience: a.rewards.experience,
        });
        Ok(())
    }

    fn load(&self, _caller: &Caller<'_>, key: &str, json: &str) -> Result<bool> {
        let global = self.live()?;
        let id = qualify(key);
        let added = global
            .parts()
            .systems
            .game
            .add_plugin_advancement(&id, json)
            .map_err(|e| Error::invalid(format!("the advancement is invalid: {e}")))?;
        if added {
            global.reload_advancements();
        }
        Ok(added)
    }

    fn remove(&self, _caller: &Caller<'_>, key: &str) -> Result<bool> {
        let global = self.live()?;
        let removed = global
            .parts()
            .systems
            .game
            .remove_plugin_advancement(&qualify(key));
        if removed {
            global.reload_advancements();
        }
        Ok(removed)
    }

    fn toast(&self, _caller: &Caller<'_>, player: AbiUuid, spec: &ToastSpec) -> Result<()> {
        if (spec.size as usize) < size_of::<ToastSpec>() {
            return Err(Error::invalid("the toast record is too small"));
        }
        if spec.frame > advancement_frame::GOAL {
            return Err(Error::invalid("unknown advancement frame"));
        }
        let icon = self.stacks.get(spec.icon)?;
        let title = super::component(super::field_text(spec, spec.title)?);
        let sink = self.sink_of(player.to_u128())?;
        // A hidden advancement only this client knows: done at once it shows its toast,
        // then it is gone again (nothing is saved, the screen never lists it).
        let id = Identifier::new("hybrid:toast").map_err(|_| Error::invalid("toast id"))?;
        let now = hybrid_platform::time::wall()
            .duration_since(hybrid_platform::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        sink.send(&UpdateAdvancements {
            reset: false,
            added: vec![AdvancementEntry {
                id: id.clone(),
                parent: None,
                display: Some(WireDisplay {
                    title,
                    description: Component::empty(),
                    icon_item: i32::from(icon.item),
                    icon_count: icon.count.max(1),
                    frame: i32::try_from(spec.frame).unwrap_or(0),
                    background: None,
                    show_toast: true,
                    hidden: true,
                }),
                requirements: vec![vec!["toast".to_owned()]],
                sends_telemetry_event: false,
                x: 0.0,
                y: 0.0,
            }],
            removed: Vec::new(),
            progress: vec![AdvancementProgress {
                id: id.clone(),
                criteria: vec![("toast".to_owned(), Some(now))],
            }],
            show_advancements: false,
        });
        sink.send(&UpdateAdvancements {
            reset: false,
            added: Vec::new(),
            removed: vec![id],
            progress: Vec::new(),
            show_advancements: false,
        });
        Ok(())
    }
}

/// A player's progress of an advancement: every criterion with when it was obtained.
fn progress(
    w: &impl ReadWorld,
    player: u128,
    key: &str,
    out: &mut dyn FnMut(&CriterionProgress),
) -> Result<()> {
    let entities = w.entities()?;
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let set = p.advancements.advancements();
    let index = set
        .index(&qualify(key))
        .ok_or_else(|| Error::not_found("no such advancement"))?;
    let a = set
        .get(index)
        .ok_or_else(|| Error::not_found("no such advancement"))?;
    for (i, c) in a.criteria.iter().enumerate() {
        let time = u16::try_from(i)
            .ok()
            .and_then(|i| p.advancements.criterion_time(index, i));
        out(&CriterionProgress {
            criterion: Str::new(&c.name),
            done: u32::from(time.is_some()),
            obtained: time.unwrap_or(0),
        });
    }
    Ok(())
}

impl AdvancementsRead for PluginWorld<'_> {
    fn progress(
        &self,
        player: AbiUuid,
        key: &str,
        out: &mut dyn FnMut(&CriterionProgress),
    ) -> Result<()> {
        progress(self, player.to_u128(), key, out)
    }
}

impl AdvancementsRead for LevelView<'_> {
    fn progress(
        &self,
        player: AbiUuid,
        key: &str,
        out: &mut dyn FnMut(&CriterionProgress),
    ) -> Result<()> {
        progress(self, player.to_u128(), key, out)
    }
}
