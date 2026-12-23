//! Player skins on the Bedrock side.
//!
//! Bedrock players keep the skin their client sent (shown to other Bedrock players). Java players
//! show the skin named in their `textures` property or, without one, the default skin the Java
//! client picks for their UUID. Both are loaded from Mojang's texture server; the plain built-in
//! skin stands in until then and when that fails.
//!
//! Java players see Bedrock players with the default skin: Java clients only show skins signed by
//! Mojang, and a Bedrock skin has no such signature (uploading it to a signing service would send
//! player data to a third party), so the Java side keeps the default Steve/Alex look.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use crate::io;
use crate::login::field;

/// A skin as `player_list` carries it.
#[derive(Debug, Clone)]
pub struct Skin {
    pub id: String,
    pub resource_patch: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub geometry: Vec<u8>,
    pub geometry_version: Vec<u8>,
    pub slim: bool,
}

/// The classic humanoid model.
const DEFAULT_PATCH: &str = r#"{"geometry":{"default":"geometry.humanoid.custom"}}"#;
/// The slim model.
const SLIM_PATCH: &str = r#"{"geometry":{"default":"geometry.humanoid.customSlim"}}"#;

/// The player models the patches above name (`geometry.humanoid.custom` and `...customSlim`).
/// Clients need them in the skin's geometry field: since Bedrock 1.21.90 an empty field shows
/// the default skin, and since 1.26.60 the client rejects the whole `player_list` packet because
/// the field must hold valid JSON.
const HUMANOID_GEOMETRY: &str = include_str!("humanoid_geometry.json");

/// Deepest JSON nesting a skin field may have (the client rejects deeper ones; `serde_json`'s own
/// recursion limit is 128).
const MAX_JSON_DEPTH: usize = 64;
/// Largest geometry, resource patch and geometry version taken from a client: every viewer
/// receives them.
const MAX_GEOMETRY: usize = 256 << 10;
const MAX_PATCH: usize = 8 << 10;
const MAX_GEOMETRY_VERSION: usize = 64;

/// `bytes` if it is a JSON object no deeper than [`MAX_JSON_DEPTH`].
fn json_object(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    (v.is_object() && depth(&v) <= MAX_JSON_DEPTH).then_some(bytes)
}

/// Nesting depth of a JSON value (scalars 0).
fn depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.iter().map(depth).max().unwrap_or(0).saturating_add(1),
        Value::Object(o) => o.values().map(depth).max().unwrap_or(0).saturating_add(1),
        _ => 0,
    }
}

/// The model of player heads: the head cube and the hat layer around the origin.
const SKULL_PATCH: &str = r#"{"geometry":{"default":"geometry.hybrid.skull"}}"#;
const SKULL_GEOMETRY: &str = r#"{"format_version":"1.10.0","geometry.hybrid.skull":{"texturewidth":64,"textureheight":64,"visible_bounds_width":2,"visible_bounds_height":1,"visible_bounds_offset":[0,0,0],"bones":[{"name":"head","pivot":[0,24,0],"cubes":[{"origin":[-4,0,-4],"size":[8,8,8],"uv":[0,0]}]},{"name":"hat","parent":"head","pivot":[0,24,0],"cubes":[{"origin":[-4,0,-4],"size":[8,8,8],"uv":[32,0],"inflate":0.5}]}]}}"#;

/// Where Java skins may be loaded from.
const TEXTURE_HOST: &str = "https://textures.minecraft.net/texture/";

/// The Java client's default skins (`DefaultPlayerSkin.DEFAULT_SKINS`, in its order) as Mojang's
/// texture server has them: nine for the slim model, then the same for the wide one.
#[rustfmt::skip]
const DEFAULT_SKINS: [&str; 18] = [
    "46acd06e8483b176e8ea39fc12fe105eb3a2a4970f5100057e9d84d4b60bdfa7", // slim/alex
    "6ac6ca262d67bcfb3dbc924ba8215a18195497c780058a5749de674217721892", // slim/ari
    "fece7017b1bb13926d1158864b283b8b930271f80a90482f174cca6a17e88236", // slim/efe
    "226c617fde5b1ba569aa08bd2cb6fd84c93337532a872b3eb7bf66bdd5b395f8", // slim/kai
    "7cb3ba52ddd5cc82c0b050c3f920f87da36add80165846f479079663805433db", // slim/makena
    "6c160fbd16adbc4bff2409e70180d911002aebcfa811eb6ec3d1040761aea6dd", // slim/noor
    "d5c4ee5ce20aed9e33e866c66caa37178606234b3721084bf01d13320fb2eb3f", // slim/steve
    "b66bc80f002b10371e2fa23de6f230dd5e2f3affc2e15786f65bc9be4c6eb71a", // slim/sunny
    "eee522611005acf256dbd152e992c60c0bb7978cb0f3127807700e478ad97664", // slim/zuri
    "1abc803022d8300ab7578b189294cce39622d9a404cdc00d3feacfdf45be6981", // wide/alex
    "4c05ab9e07b3505dc3ec11370c3bdce5570ad2fb2b562e9b9dd9cf271f81aa44", // wide/ari
    "daf3d88ccb38f11f74814e92053d92f7728ddb1a7955652a60e30cb27ae6659f", // wide/efe
    "e5cdc3243b2153ab28a159861be643a4fc1e3c17d291cdd3e57a7f370ad676f3", // wide/kai
    "dc0fcfaf2aa040a83dc0de4e56058d1bbb2ea40157501f3e7d15dc245e493095", // wide/makena
    "90e75cd429ba6331cd210b9bd19399527ee3bab467b5a9f61cb8a27b177f6789", // wide/noor
    "31f477eb1a7beee631c2ca64d06f8f68fa93a3386d04452ab27f43acdf1b60cb", // wide/steve
    "a3bd16079f764cd541e072e888fe43885e711f98658323db0f9a6045da91ee7a", // wide/sunny
    "f5dddb41dcafef616e959c2817808e0be741c89ffbfed39134a13e75b811863d", // wide/zuri
];

/// A Java skin: the name of its image on the texture server and its model.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Texture {
    hash: Arc<str>,
    slim: bool,
}

impl Texture {
    /// The default skin of a player without one (`DefaultPlayerSkin.get`).
    pub fn default_of(uuid: u128) -> Self {
        // `UUID.hashCode`: the four 32-bit words combined; `Math.floorMod` of the signed value.
        let word = |shift: u32| u32::try_from(uuid.wrapping_shr(shift) & 0xffff_ffff).unwrap_or(0);
        let hash = (word(96) ^ word(64) ^ word(32) ^ word(0)).cast_signed();
        let index = usize::try_from(hash.rem_euclid(18)).unwrap_or(0);
        Self {
            hash: DEFAULT_SKINS.get(index).copied().unwrap_or_default().into(),
            slim: index < 9,
        }
    }

    pub(crate) fn is_default(&self) -> bool {
        DEFAULT_SKINS.contains(&&*self.hash)
    }
}

/// The skin of a Java profile's `textures` property.
pub fn java_texture(properties: &[hybrid_protocol::types::Property]) -> Option<Texture> {
    let p = properties.iter().find(|p| p.name == "textures")?;
    texture_of(&p.value)
}

/// The skin of a `textures` property value.
pub fn texture_of(value: &str) -> Option<Texture> {
    let json = STANDARD.decode(value.as_bytes()).ok()?;
    let v: Value = serde_json::from_slice(&json).ok()?;
    let skin = field(field(&v, "textures"), "SKIN");
    let url = skin.get("url")?.as_str()?;
    let hash = url
        .strip_prefix(TEXTURE_HOST)
        .or_else(|| url.strip_prefix("http://textures.minecraft.net/texture/"))?;
    if hash.is_empty() || hash.len() > 128 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let slim = field(field(skin, "metadata"), "model").as_str() == Some("slim");
    Some(Texture {
        hash: hash.into(),
        slim,
    })
}

/// Loads a Java skin (blocking): 64x64 PNG from the texture server.
pub(crate) fn fetch_java(texture: &Texture) -> Option<Skin> {
    let client = hybrid_platform::http::Client::new(&hybrid_platform::http::Config {
        timeout: Some(std::time::Duration::from_secs(5)),
        ..hybrid_platform::http::Config::default()
    });
    let url = format!("{TEXTURE_HOST}{}", texture.hash);
    let png = client.get(url).call().ok()?.read_to_vec(64 << 10).ok()?;
    Skin::from_java_png(&png, texture.slim, &texture.hash)
}

impl Skin {
    /// A plain 64x64 skin: skin-coloured head and arms, a shirt and trousers.
    pub fn plain() -> Self {
        let mut data = vec![0u8; 64 * 64 * 4];
        // Texture regions of the 64x64 layout (x, y, width, height, RGBA).
        let regions: [(usize, usize, usize, usize, [u8; 4]); 6] = [
            (0, 0, 32, 16, [0xc6, 0x8e, 0x6a, 0xff]),   // head
            (16, 16, 24, 16, [0x2f, 0x8f, 0xa8, 0xff]), // body
            (40, 16, 16, 16, [0xc6, 0x8e, 0x6a, 0xff]), // right arm
            (32, 48, 16, 16, [0xc6, 0x8e, 0x6a, 0xff]), // left arm
            (0, 16, 16, 16, [0x3b, 0x3b, 0x8f, 0xff]),  // right leg
            (16, 48, 16, 16, [0x3b, 0x3b, 0x8f, 0xff]), // left leg
        ];
        for (x0, y0, w, h, rgba) in regions {
            for y in y0..y0.saturating_add(h) {
                for x in x0..x0.saturating_add(w) {
                    let i = y.saturating_mul(64).saturating_add(x).saturating_mul(4);
                    if let Some(px) = data.get_mut(i..i.saturating_add(4)) {
                        px.copy_from_slice(&rgba);
                    }
                }
            }
        }
        Self {
            id: "hybrid.plain".into(),
            resource_patch: DEFAULT_PATCH.as_bytes().to_vec(),
            width: 64,
            height: 64,
            data,
            geometry: HUMANOID_GEOMETRY.as_bytes().to_vec(),
            geometry_version: b"0.0.0".to_vec(),
            slim: false,
        }
    }

    /// A Java skin image (64x64) as a Bedrock skin.
    pub fn from_java_png(png: &[u8], slim: bool, id: &str) -> Option<Self> {
        let (w, h, data) = crate::png::decode_rgba(png)?;
        if (w, h) != (64, 64) {
            return None;
        }
        Some(Self {
            id: format!("hybrid.java.{id}{}", if slim { ".slim" } else { "" }),
            resource_patch: if slim { SLIM_PATCH } else { DEFAULT_PATCH }
                .as_bytes()
                .to_vec(),
            width: w,
            height: h,
            data,
            geometry: HUMANOID_GEOMETRY.as_bytes().to_vec(),
            geometry_version: b"0.0.0".to_vec(),
            slim,
        })
    }

    /// The head of this skin on a model of only the head and hat, for player heads (the model
    /// as Geyser (MIT) builds its skull skins).
    pub fn skull(&self) -> Self {
        Self {
            id: format!("{}.skull", self.id),
            resource_patch: SKULL_PATCH.as_bytes().to_vec(),
            width: self.width,
            height: self.height,
            data: self.data.clone(),
            geometry: SKULL_GEOMETRY.as_bytes().to_vec(),
            geometry_version: b"0.0.0".to_vec(),
            slim: false,
        }
    }

    /// The skin of a Bedrock client's login data, if it is well-formed.
    pub fn from_client_data(c: &Value) -> Option<Self> {
        let decode = |k: &str| {
            STANDARD
                .decode(field(c, k).as_str().unwrap_or_default())
                .ok()
        };
        let width = u32::try_from(field(c, "SkinImageWidth").as_u64()?).ok()?;
        let height = u32::try_from(field(c, "SkinImageHeight").as_u64()?).ok()?;
        let data = decode("SkinData")?;
        let expected = usize::try_from(width.checked_mul(height)?.checked_mul(4)?).ok()?;
        if data.len() != expected || expected > 512 * 512 * 4 {
            return None;
        }
        let slim = field(c, "ArmSize").as_str() == Some("slim");
        // Patch and geometry go to other clients as they are: the client rejects the whole
        // packet if either is not valid JSON, so anything else falls back to the built-in model.
        let custom = decode("SkinResourcePatch")
            .filter(|p| p.len() <= MAX_PATCH)
            .and_then(json_object)
            .zip(
                decode("SkinGeometryData")
                    .filter(|g| g.len() <= MAX_GEOMETRY)
                    .and_then(json_object),
            );
        let (resource_patch, geometry) = custom.unwrap_or_else(|| {
            let patch = if slim { SLIM_PATCH } else { DEFAULT_PATCH };
            (patch.into(), HUMANOID_GEOMETRY.into())
        });
        Some(Self {
            id: field(c, "SkinId")
                .as_str()
                .unwrap_or("custom")
                .chars()
                .take(128)
                .collect(),
            resource_patch,
            width,
            height,
            data,
            geometry,
            geometry_version: decode("SkinGeometryDataEngineVersion")
                .filter(|v| v.len() <= MAX_GEOMETRY_VERSION)
                .unwrap_or_default(),
            slim,
        })
    }

    /// Writes the network form.
    pub fn write(&self, out: &mut Vec<u8>, v: &crate::version::Version) {
        io::write_str(out, &self.id);
        if v.before_26_60() {
            io::write_str(out, ""); // PlayFab id
        }
        io::write_bytes(out, &self.resource_patch);
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        io::write_bytes(out, &self.data);
        io::write_varu32(out, 0); // animations
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        io::write_bytes(out, &[]); // cape
        io::write_bytes(out, &self.geometry);
        io::write_bytes(out, &self.geometry_version);
        io::write_bytes(out, &[]); // animation data
        io::write_str(out, ""); // cape id
        io::write_str(out, &self.id); // full id
        out.push(u8::from(!self.slim));
        out.extend_from_slice(&[0; 4]); // skin colour
        io::write_varu32(out, 0); // persona pieces
        io::write_varu32(out, 0); // piece tints
        out.extend_from_slice(&[0, 0, 0, 0, 0]); // premium, persona, cape on classic, primary, override
        io::write_str(out, "True"); // trusted
        io::write_str(out, ""); // profile hash
    }
}

/// What a client's login data says about its version and skin, as JSON for the packet dump
/// (no identity, no image data).
pub fn describe_client_data(c: &Value, v: &crate::version::Version) -> String {
    let text = |k: &str| field(c, k).as_str().unwrap_or_default().to_owned();
    let decoded = |k: &str| {
        STANDARD
            .decode(field(c, k).as_str().unwrap_or_default())
            .unwrap_or_default()
    };
    let geometry = decoded("SkinGeometryData");
    let animations = field(c, "AnimatedImageData").as_array().map_or(0, Vec::len);
    serde_json::json!({
        "protocol": v.protocol,
        "GameVersion": text("GameVersion"),
        "DeviceOS": field(c, "DeviceOS"),
        "DeviceModel": text("DeviceModel"),
        "SkinId": text("SkinId"),
        "SkinImageWidth": field(c, "SkinImageWidth"),
        "SkinImageHeight": field(c, "SkinImageHeight"),
        "SkinResourcePatch": String::from_utf8_lossy(&decoded("SkinResourcePatch")),
        "SkinGeometryDataBytes": geometry.len(),
        "SkinGeometryDataIsObject": json_object(geometry).is_some(),
        "SkinGeometryDataEngineVersion":
            String::from_utf8_lossy(&decoded("SkinGeometryDataEngineVersion")),
        "AnimatedImageData": animations,
        "PersonaSkin": field(c, "PersonaSkin"),
        "PremiumSkin": field(c, "PremiumSkin"),
        "CapeId": text("CapeId"),
        "ArmSize": text("ArmSize"),
        "TrustedSkin": field(c, "TrustedSkin"),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The client rejects `player_list` (packet 63) unless resource patch and geometry are JSON
    /// (#280: an empty geometry for Java and default skins disconnected every Bedrock player).
    fn assert_json(skin: &Skin) {
        for (what, bytes) in [
            ("patch", &skin.resource_patch),
            ("geometry", &skin.geometry),
        ] {
            let v: Value = serde_json::from_slice(bytes)
                .unwrap_or_else(|e| panic!("{} {what} is not JSON: {e}", skin.id));
            assert!(
                v.is_object() && depth(&v) <= MAX_JSON_DEPTH,
                "{} {what}",
                skin.id
            );
        }
    }

    /// Expected: `DefaultPlayerSkin.get` of 26.4.1 for offline UUIDs.
    #[test]
    fn default_skins_are_those_of_the_java_client() {
        let of = |name: &str| {
            let t = Texture::default_of(hybrid_protocol::types::Uuid::offline(name).0);
            (DEFAULT_SKINS.iter().position(|h| **h == *t.hash), t.slim)
        };
        assert_eq!(of("Alice"), (Some(5), true));
        assert_eq!(of("Bob"), (Some(4), true));
        assert_eq!(of("Steve"), (Some(11), false));
        assert_eq!(of("Bot_1"), (Some(14), false));
    }

    #[test]
    fn every_skin_carries_json_patch_and_geometry() {
        let plain = Skin::plain();
        assert_json(&plain);
        assert_json(&plain.skull());
        let client = |geometry: &str| {
            serde_json::json!({
                "SkinId": "custom",
                "SkinImageWidth": 64,
                "SkinImageHeight": 64,
                "SkinData": STANDARD.encode(vec![0u8; 64 * 64 * 4]),
                "SkinResourcePatch": STANDARD.encode(SLIM_PATCH),
                "SkinGeometryData": STANDARD.encode(geometry),
                "ArmSize": "slim",
            })
        };
        let deep = format!("{}1{}", r#"{"a":"#.repeat(100), "}".repeat(100));
        let huge = format!(r#"{{"a":"{}"}}"#, "x".repeat(MAX_GEOMETRY));
        for geometry in ["", "null", "{", &deep, &huge] {
            let Some(skin) = Skin::from_client_data(&client(geometry)) else {
                panic!("no skin for geometry {geometry:?}");
            };
            assert_json(&skin);
            assert_eq!(skin.geometry, HUMANOID_GEOMETRY.as_bytes(), "{geometry:?}");
            assert_eq!(skin.resource_patch, SLIM_PATCH.as_bytes());
        }
        let own = Skin::from_client_data(&client(SKULL_GEOMETRY)).map(|s| s.geometry);
        assert_eq!(own.as_deref(), Some(SKULL_GEOMETRY.as_bytes()));
    }
}
