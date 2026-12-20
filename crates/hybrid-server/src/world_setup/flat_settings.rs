//! `generator-settings` of `server.properties`: Vanilla's `DedicatedServerProperties`
//! `WorldDimensionData` parses it as `FlatLevelGeneratorSettings` and puts it into the
//! overworld of a new `minecraft:flat` world.

use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, split_identifier};
use hybrid_datapack::LoadedPacks;
use serde_json::{Map, Value};

/// `DimensionType.Y_SIZE`: the most block rows a layer list may have.
const Y_SIZE: u64 = 4064;

/// Whether the dynamic registry `registry` of `packs` has `id` (`#` ids: the tag).
pub(super) fn registry_has(packs: Option<&LoadedPacks>, registry: &str, id: &str) -> bool {
    let Some(packs) = packs else {
        return false;
    };
    match HolderSetRef::parse(id) {
        HolderSetRef::Tag(tag) => packs.tags(registry).is_some_and(|t| t.contains_key(&*tag)),
        HolderSetRef::Id(id) => packs
            .registry(registry)
            .is_some_and(|r| r.get(&id).is_some()),
    }
}

/// `GsonHelper.parse` of the property (empty: `{}`): Vanilla refuses to start when it is not a
/// JSON object.
pub(super) fn parse(raw: &str) -> Result<Map<String, Value>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(other) => Err(format!(
            "generator-settings must be a JSON object, got {other}"
        )),
        Err(e) => Err(format!("generator-settings is not valid JSON: {e}")),
    }
}

/// The `minecraft:flat` generator `FlatLevelGeneratorSettings.CODEC` makes of `settings`, read
/// like `resultOrPartial`: layers that do not parse are left out, a bad `biome` or
/// `structure_overrides` is dropped (lenient), a bad `lakes` or `features` is `false`; every
/// problem is logged. `None` (the preset's generator stays) without a `layers` list.
/// `exists(registry, id)` says whether a dynamic registry has the entry (`#` ids: the tag).
pub(super) fn flat_generator(
    settings: &Map<String, Value>,
    exists: &dyn Fn(&str, &str) -> bool,
) -> Option<Value> {
    let Some(Value::Array(layers)) = settings.get("layers") else {
        // Vanilla logs this for its own default `{}` too; that one stays silent here.
        if !settings.is_empty() {
            log::error!("generator-settings: no layers list, the preset's flat world is used");
        }
        return None;
    };
    let mut out = Vec::with_capacity(layers.len());
    let mut rows = 0u64;
    for layer in layers {
        match parse_layer(layer) {
            Ok((height, block)) => {
                rows += height;
                out.push(serde_json::json!({"height": height, "block": block}));
            }
            Err(e) => log::error!("generator-settings: {e}"),
        }
    }
    if rows > Y_SIZE {
        // Vanilla keeps such layers and then cannot load the world it saved.
        log::error!(
            "generator-settings: Sum of layer heights is > {Y_SIZE}, the preset's flat world is used"
        );
        return None;
    }
    let mut flat = Map::new();
    if let Some(overrides) = settings
        .get("structure_overrides")
        .and_then(|o| structure_overrides(o, exists))
    {
        flat.insert("structure_overrides".to_owned(), overrides);
    }
    flat.insert("layers".to_owned(), Value::Array(out));
    flat.insert("lakes".to_owned(), Value::from(flag(settings, "lakes")));
    flat.insert(
        "features".to_owned(),
        Value::from(flag(settings, "features")),
    );
    let biome = settings
        .get("biome")
        .and_then(Value::as_str)
        .and_then(identifier)
        .filter(|id| exists(names::registry::WORLDGEN_BIOME, id))
        .unwrap_or_else(|| names::worldgen::biome::PLAINS.to_owned());
    flat.insert("biome".to_owned(), Value::from(biome));
    let mut generator = Map::new();
    generator.insert(
        "type".to_owned(),
        Value::from(names::worldgen::chunk_generator::FLAT),
    );
    generator.insert("settings".to_owned(), Value::Object(flat));
    Some(Value::Object(generator))
}

/// `FlatLayerInfo.CODEC`: `height` 0..=4064 and an existing `block`.
fn parse_layer(layer: &Value) -> Result<(u64, String), String> {
    let height = layer
        .get("height")
        .and_then(number)
        .ok_or_else(|| format!("layer without a height: {layer}"))?;
    if !(0..=Y_SIZE as i64).contains(&height) {
        return Err(format!(
            "Value {height} outside of range [0:{Y_SIZE}]: {layer}"
        ));
    }
    let block = layer
        .get("block")
        .and_then(Value::as_str)
        .and_then(identifier)
        .filter(|id| hybrid_data::block::BlockId::by_name(id).is_some())
        .ok_or_else(|| format!("unknown block in layer {layer}"))?;
    Ok((height as u64, block))
}

/// `JsonOps.getNumberValue` as `Codec.INT`: numbers (truncated) and booleans (1, 0).
fn number(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

/// `optionalAlwaysPresentFieldOf(Codec.BOOL, name, false)`: booleans and numbers (non-zero
/// byte); anything else is logged and `false`.
fn flag(settings: &Map<String, Value>, name: &str) -> bool {
    match settings.get(name) {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().map_or_else(
            || n.as_f64().is_some_and(|f| f as i64 as i8 != 0),
            |i| i as i8 != 0,
        ),
        Some(other) => {
            log::error!("generator-settings: {name} is not a boolean: {other}");
            false
        }
    }
}

/// `RegistryCodecs.holderSet(STRUCTURE_SET)` read leniently: a `#tag`, one id or a list of
/// ids, all of them known; anything else is dropped (every structure set).
fn structure_overrides(value: &Value, exists: &dyn Fn(&str, &str) -> bool) -> Option<Value> {
    const REGISTRY: &str = names::registry::WORLDGEN_STRUCTURE_SET;
    let known = |id: &str| -> Option<String> {
        let entry = HolderSetRef::parse(id);
        let id = identifier(entry.name())?;
        let id = if entry.is_tag() { format!("#{id}") } else { id };
        exists(REGISTRY, &id).then_some(id)
    };
    match value {
        Value::String(id) => known(id).map(Value::from),
        Value::Array(ids) => ids
            .iter()
            .map(|id| {
                id.as_str()
                    .filter(|id| !id.starts_with('#'))
                    .and_then(known)
            })
            .collect::<Option<Vec<_>>>()
            .map(Value::from),
        _ => None,
    }
}

/// `Identifier.read`: `minecraft:` added to a bare path; `None` for invalid characters.
fn identifier(id: &str) -> Option<String> {
    let (namespace, path) = split_identifier(id);
    let namespace_ok = namespace
        .bytes()
        .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.'));
    let path_ok = !path.is_empty()
        && path
            .bytes()
            .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b'/'));
    (namespace_ok && path_ok).then(|| format!("{namespace}:{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn exists(registry: &str, id: &str) -> bool {
        match registry {
            "minecraft:worldgen/biome" => {
                ["minecraft:the_void", "minecraft:plains", "minecraft:desert"].contains(&id)
            }
            _ => ["minecraft:villages", "#minecraft:test"].contains(&id),
        }
    }

    fn generator(raw: &str) -> Option<Value> {
        flat_generator(&parse(raw).unwrap(), &exists)
    }

    #[test]
    fn void_world_has_no_layers() {
        let generated = generator(r#"{"layers":[],"biome":"minecraft:the_void"}"#);
        assert_eq!(
            generated,
            Some(json!({"type": "minecraft:flat", "settings": {
                "layers": [], "lakes": false, "features": false, "biome": "minecraft:the_void"
            }}))
        );
    }

    #[test]
    fn custom_layers_keep_their_order_and_drop_bad_ones() {
        let generated = generator(
            r#"{"layers":[{"block":"bedrock","height":1},{"block":"minecraft:stone","height":3},
               {"block":"no_such_block","height":2},{"block":"sand","height":-1},
               {"block":"minecraft:sandstone","height":2.9}],
               "biome":"desert","features":1,"lakes":"yes","structure_overrides":["villages"]}"#,
        );
        assert_eq!(
            generated,
            Some(json!({"type": "minecraft:flat", "settings": {
                "structure_overrides": ["minecraft:villages"],
                "layers": [
                    {"height": 1, "block": "minecraft:bedrock"},
                    {"height": 3, "block": "minecraft:stone"},
                    {"height": 2, "block": "minecraft:sandstone"}
                ],
                "lakes": false, "features": true, "biome": "minecraft:desert"
            }}))
        );
    }

    #[test]
    fn lenient_fields_fall_back() {
        let generated = generator(
            r##"{"layers":[{"block":"stone","height":1}],"biome":"minecraft:nowhere",
                "structure_overrides":"#minecraft:missing"}"##,
        )
        .unwrap();
        assert_eq!(generated["settings"]["biome"], "minecraft:plains");
        assert!(generated["settings"].get("structure_overrides").is_none());
        let tagged = generator(r##"{"layers":[],"structure_overrides":"#test"}"##).unwrap();
        assert_eq!(tagged["settings"]["structure_overrides"], "#minecraft:test");
    }

    #[test]
    fn without_layers_the_preset_stays() {
        assert_eq!(generator("{}"), None);
        assert_eq!(generator(""), None);
        assert_eq!(generator(r#"{"biome":"minecraft:the_void"}"#), None);
        assert_eq!(
            generator(
                r#"{"layers":[{"block":"stone","height":4064},{"block":"stone","height":1}]}"#
            ),
            None
        );
    }

    #[test]
    fn not_an_object_is_an_error() {
        assert!(parse("[]").is_err());
        assert!(parse("{layers").is_err());
    }
}
