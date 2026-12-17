//! Step 1.20.4 ↔ 1.20.5, configuration: the collected `registry_data` become one registry codec
//! with the older version's built-in data, or the data the server sent with an entry.

use super::{State1, legacy, nbt_name, sb_body};
use crate::Result;
use crate::State;
use crate::chain::Ctx;
use crate::generated::{Cb, Sb};
use crate::io;
use crate::table::{Tables, similar};
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint};

/// Step 1.20.4 ↔ 1.20.5, configuration: the client has no data packs, so the step answers the
/// server's `select_known_packs` with the core pack of 1.20.5 (the entries then come by name),
/// collects the `registry_data` and sends their built-in data in one codec before the next
/// other packet. `None`: not one of them.
pub(crate) fn configuration_1_20_4(
    t: &Tables,
    st: &mut State1,
    kind: Cb,
    r: &mut Reader<'_>,
    ctx: &Ctx<'_>,
) -> Result<Option<bool>> {
    match kind {
        Cb::SelectKnownPacks => {
            let mut b = sb_body(t, State::Configuration, Sb::SelectKnownPacks)?;
            io::write_len(&mut b, 1);
            write_str(&mut b, "minecraft");
            write_str(&mut b, "core");
            write_str(
                &mut b,
                crate::names(t.next_protocol).first().copied().unwrap_or(""),
            );
            ctx.reply(b);
            Ok(Some(false))
        }
        Cb::RegistryData => {
            let registry = r.string(io::MAX_STRING)?.to_owned();
            let n = io::len(r, 1 << 16, 2)?;
            let mut names = Vec::with_capacity(n);
            st.sent_data.retain(|d| d.0 != registry);
            for _ in 0..n {
                let name = r.string(io::MAX_STRING)?.to_owned();
                if r.u8()? != 0 {
                    let mut data = Vec::new();
                    io::nbt(r, &mut data)?;
                    // Chat types the server defines itself (a raw type) keep their data: the
                    // format is the same since 1.19, unlike that of other registries.
                    if registry == "minecraft:chat_type" {
                        st.sent_data.push((registry.clone(), name.clone(), data));
                    }
                }
                names.push(name);
            }
            st.registries.retain(|(reg, _)| *reg != registry);
            st.registries.push((registry, names));
            Ok(Some(false))
        }
        _ => Ok(None),
    }
}

/// Step 1.20.4 ↔ 1.20.5: the registry codec of the collected `registry_data` (packet body of
/// the older version) with the older version's built-in data; the shared registry state
/// learns the id mappings. `None` if nothing was collected.
pub(crate) fn registry_codec(
    t: &Tables,
    st: &mut State1,
    regs: &mut crate::common::Registries,
) -> Result<Option<Vec<u8>>> {
    if st.registries.is_empty() {
        return Ok(None);
    }
    let l = legacy(t)?;
    let id = t
        .old_clientbound(State::Configuration, Cb::RegistryData)
        .ok_or(Error::Invalid("registry_data"))?;
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.push(10);
    for (registry, names) in std::mem::take(&mut st.registries) {
        let Some((_, data)) = l.registry_data.iter().find(|(r, _)| *r == registry) else {
            regs.dropped.retain(|d| d.0 != registry);
            regs.dropped.push((registry, names));
            continue;
        };
        let sent = &st.sent_data;
        let known = |n: &str| {
            data.iter()
                .find(|(e, _)| *e == n)
                .map(|(_, d)| *d)
                .or_else(|| {
                    sent.iter()
                        .find(|d| d.0 == registry && d.1 == n)
                        .map(|d| d.2.as_slice())
                })
        };
        let kept: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|n| known(n).is_some())
            .collect();
        let mut to_old = Vec::with_capacity(names.len());
        let fallback = names.iter().map(|n| known(n).is_none()).collect();
        let mut next = 0i32;
        for name in &names {
            if known(name).is_some() {
                to_old.push(next);
                next = next.saturating_add(1);
            } else {
                let fallback = similar(name, kept.iter().copied())
                    .and_then(|s| kept.iter().position(|k| *k == s))
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(0);
                to_old.push(fallback);
            }
        }
        // `{type, value: [{name, id, element}]}` under the registry's name.
        out.push(10);
        nbt_name(&mut out, &registry);
        out.push(8);
        nbt_name(&mut out, "type");
        nbt_name(&mut out, &registry);
        out.push(9);
        nbt_name(&mut out, "value");
        out.push(10);
        out.extend_from_slice(&i32::try_from(kept.len()).unwrap_or(0).to_be_bytes());
        for (i, name) in kept.iter().enumerate() {
            out.push(8);
            nbt_name(&mut out, "name");
            nbt_name(&mut out, name);
            out.push(3);
            nbt_name(&mut out, "id");
            out.extend_from_slice(&i32::try_from(i).unwrap_or(0).to_be_bytes());
            let element = known(name).unwrap_or(&[10, 0]);
            let (ty, payload) = element.split_first().unwrap_or((&10, &[0]));
            out.push(*ty);
            nbt_name(&mut out, "element");
            out.extend_from_slice(payload);
            out.push(0);
        }
        out.push(0);
        let kept_names: Vec<String> = kept.iter().map(|k| (*k).to_owned()).collect();
        let old_len = kept_names.len();
        regs.legacy.kept.retain(|(r, _)| *r != registry);
        regs.legacy
            .kept
            .push((registry.clone(), kept_names.clone()));
        regs.legacy.sent.retain(|(r, _)| *r != registry);
        regs.legacy.sent.push((registry.clone(), names));
        regs.dynamic.retain(|d| d.registry != registry);
        regs.dynamic.push(crate::common::Dynamic {
            registry,
            to_old,
            fallback,
            old_len,
            names: kept_names,
        });
    }
    out.push(0);
    Ok(Some(out))
}
