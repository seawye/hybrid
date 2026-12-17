use super::*;

#[test]
fn reads_beacon_and_loom_actions() {
    // Request 1: beacon payment (speed, none), loom craft `cre`; no filter strings.
    let mut body = vec![1, 2, 2];
    body.extend_from_slice(&[8, 0, 2, 0]);
    body.extend_from_slice(&[15, 0, 3, b'c', b'r', b'e', 1]);
    body.extend_from_slice(&[0, 0, 0, 0, 0]);
    let reqs = read_stack_requests(&body, crate::Version::latest()).unwrap_or_default();
    let actions = reqs.first().map(|r| r.actions.clone()).unwrap_or_default();
    assert_eq!(
        actions,
        vec![
            StackAction::BeaconPayment {
                primary: 1,
                secondary: 0
            },
            StackAction::CraftLoom { pattern: *b"cre\0" },
        ]
    );
}

/// Reference layout of one added `player_list` entry for protocol 2225 (1.26.60), field by
/// field as gophertunnel's `PlayerListEntry`/`Skin` (v1.26.60) encode it.
fn reference_entry(e: &ListEntry<'_>) -> Vec<u8> {
    fn var(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push(u8::try_from(v & 0x7f).unwrap_or(0) | 0x80);
            v >>= 7;
        }
        out.push(u8::try_from(v).unwrap_or(0));
    }
    fn bytes(out: &mut Vec<u8>, b: &[u8]) {
        var(out, u64::try_from(b.len()).unwrap_or(0));
        out.extend_from_slice(b);
    }
    let s = e.skin;
    let mut out = vec![1, 0]; // entry variant: add; legacy action byte: add
    let [hi, lo] =
        [e.uuid >> 64, e.uuid & u128::from(u64::MAX)].map(|h| u64::try_from(h).unwrap_or(0));
    out.extend_from_slice(&hi.to_le_bytes());
    out.extend_from_slice(&lo.to_le_bytes());
    let id = u64::from_ne_bytes(((e.entity_id << 1) ^ (e.entity_id >> 63)).to_ne_bytes());
    var(&mut out, id);
    bytes(&mut out, e.name.as_bytes());
    bytes(&mut out, e.xuid.as_bytes());
    bytes(&mut out, b""); // PlayFab id
    bytes(&mut out, b""); // platform chat id
    out.extend_from_slice(&(-1i32).to_le_bytes()); // build platform: unknown
    bytes(&mut out, s.id.as_bytes());
    bytes(&mut out, &s.resource_patch);
    out.extend_from_slice(&s.width.to_le_bytes());
    out.extend_from_slice(&s.height.to_le_bytes());
    bytes(&mut out, &s.data);
    var(&mut out, 0); // animations
    out.extend_from_slice(&[0; 8]); // cape width, height
    bytes(&mut out, b""); // cape data
    bytes(&mut out, &s.geometry);
    bytes(&mut out, &s.geometry_version);
    bytes(&mut out, b""); // animation data
    bytes(&mut out, b""); // cape id
    bytes(&mut out, s.id.as_bytes()); // full id
    out.push(u8::from(!s.slim)); // arm size: slim 0, wide 1
    out.extend_from_slice(&[0; 4]); // skin colour (BE ARGB)
    var(&mut out, 0); // persona pieces
    var(&mut out, 0); // piece tint colours
    out.extend_from_slice(&[0; 5]); // premium, persona, cape on classic, primary, override
    bytes(&mut out, b"True"); // trusted
    bytes(&mut out, b""); // profile hash
    out.extend_from_slice(&[0, 0, 0]); // teacher, host, sub-client
    out.extend_from_slice(&[0; 4]); // player colour (BE ARGB)
    out
}

#[test]
fn player_list_add_matches_v2225_layout() {
    let java = crate::skin::Skin::plain();
    let bedrock = crate::skin::Skin {
        id: "c18e65aa-7b21-4637-9b63-8ad63622ef01_Alex".into(),
        resource_patch: br#"{"geometry":{"default":"geometry.humanoid.customSlim"}}"#.to_vec(),
        width: 128,
        height: 128,
        data: vec![0x7f; 128 * 128 * 4],
        geometry: b"{}".to_vec(),
        geometry_version: b"1.26.60".to_vec(),
        slim: true,
    };
    let entries = [
        ListEntry {
            uuid: 0x0011_2233_4455_6677_8899_aabb_ccdd_eeff,
            entity_id: 7,
            name: "Steve",
            xuid: "",
            skin: &java,
        },
        ListEntry {
            uuid: 0xfedc_ba98_7654_3210_0123_4567_89ab_cdef,
            entity_id: -3,
            name: ".Bedrock",
            xuid: "2535400000000001",
            skin: &bedrock,
        },
    ];
    let v = Version::of(2225).unwrap_or_else(Version::latest);
    let mut expected = vec![2];
    for e in &entries {
        expected.extend(reference_entry(e));
    }
    assert_eq!(player_list_add(&entries, v), expected);
}
