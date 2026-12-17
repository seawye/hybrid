use super::*;

fn java(name: &str) -> u16 {
    hybrid_data::registry::ITEM.id(name).unwrap()
}

#[test]
fn potions_enchantments_and_colours_reach_bedrock() {
    let items = crate::Version::latest().palette.items();
    let potion_id = |n: &str| hybrid_data::registry::POTION.id(n).unwrap();
    let with = |item: &str, component: u16, value: Vec<u8>| {
        let mut s = ItemStack::new(java(item), 1);
        s.set_component(component, value.into_boxed_slice());
        s
    };
    // potion_contents: present, the potion id, no colour, no effects, no name.
    let contents = |p: &str| vec![1, u8::try_from(potion_id(p)).unwrap(), 0, 0, 0];
    let healing = with(
        "minecraft:potion",
        ids::POTION_CONTENTS,
        contents("minecraft:strong_healing"),
    );
    assert_eq!(items.parts(&healing).map(|p| p.1), Some(22));
    let arrow = with(
        "minecraft:tipped_arrow",
        ids::POTION_CONTENTS,
        contents("minecraft:poison"),
    );
    assert_eq!(items.parts(&arrow).map(|p| p.1), Some(26));

    // Enchantments through the server's registry order.
    let names: Vec<String> = ["minecraft:aqua_affinity", "minecraft:sharpness"]
        .map(String::from)
        .to_vec();
    let ench = Enchantments::from_names(&names);
    assert_eq!(ench.bedrock(1), Some(9));
    let sword = with("minecraft:diamond_sword", ids::ENCHANTMENTS, vec![1, 1, 5]);
    let mut out = Vec::new();
    items.write_instance(&mut out, &sword, 1, &ench);
    let tag = out.windows(4).position(|w| w == b"ench").expect("ench tag");
    // List of one compound: id 9 (sharpness), lvl 5.
    assert_eq!(out[tag + 4], 10);
    assert_eq!(out[tag + 5..tag + 9], 1i32.to_le_bytes());
    let id = out.windows(2).position(|w| w == b"id").unwrap();
    assert_eq!(out[id + 2..id + 4], 9i16.to_le_bytes());

    let boots = with(
        "minecraft:leather_boots",
        ids::DYED_COLOR,
        vec![0, 0x12, 0x34, 0x56],
    );
    let mut out = Vec::new();
    items.write_instance(&mut out, &boots, 1, &ench);
    let tag = out.windows(11).position(|w| w == b"customColor").unwrap();
    assert_eq!(out[tag + 11..tag + 15], [0x56, 0x34, 0x12, 0xff]);
}

#[test]
fn fireworks_stars_and_stews_reach_bedrock() {
    let items = crate::Version::latest().palette.items();
    let ench = Enchantments::default();
    // A red star with a blue fade and a trail, as the creative entry builds it.
    let mut star = ItemStack::new(java("minecraft:firework_star"), 1);
    let data = [2, 1, 1, 1, 1, 4];
    assert!(creative_components(&mut star, 6, &data, &ench).is_some());
    assert_eq!(items.parts(&star).map(|p| p.1), Some(1));
    let mut out = Vec::new();
    items.write_instance(&mut out, &star, 1, &ench);
    assert!(out.windows(13).any(|w| w == b"FireworksItem"));
    let at = out.windows(13).position(|w| w == b"FireworkColor").unwrap();
    assert_eq!(out[at + 13..at + 18], [1, 0, 0, 0, 1]);

    let mut rocket = ItemStack::new(java("minecraft:firework_rocket"), 1);
    let data = [3, 1, 0, 0, 1, 15, 0];
    assert!(creative_components(&mut rocket, 3, &data, &ench).is_some());
    let mut out = Vec::new();
    items.write_instance(&mut out, &rocket, 1, &ench);
    let at = out.windows(6).position(|w| w == b"Flight").unwrap();
    assert_eq!(out[at + 6], 3);
    assert!(out.windows(10).any(|w| w == b"Explosions"));

    let mut stew = ItemStack::new(java("minecraft:suspicious_stew"), 1);
    assert!(creative_components(&mut stew, 7, &[8], &ench).is_some());
    assert_eq!(items.parts(&stew).map(|p| p.1), Some(8));
}

#[test]
fn every_java_item_maps_to_a_bedrock_item() {
    for palette in [
        &crate::data::V26_40,
        &crate::data::V26_50,
        &crate::data::V26_60,
    ] {
        let items = palette.items();
        for java in 1..items.len() {
            let java = u16::try_from(java).unwrap_or(0);
            assert_ne!(items.bedrock(java).0, 0, "{}", ItemId(java).name());
        }
    }
    let items = crate::data::V26_70.items();
    assert_eq!(items.len(), hybrid_data::item::ITEMS.len());
    for java in 1..items.len() {
        let java = u16::try_from(java).unwrap_or(0);
        let (id, _) = items.bedrock(java);
        assert_ne!(id, 0, "{} has no Bedrock item", ItemId(java).name());
    }
    // Round trips of plain items, block items carry their block.
    let stone = ItemId::by_name("minecraft:stone").map_or(0, |i| i.0);
    let (id, _) = items.bedrock(stone);
    assert_ne!(items.block.get(usize::from(stone)), Some(&0));
    assert!(!items.creative.is_empty(), "empty");
    assert!(items.creative(1, &Enchantments::default()).is_some());
    // Creative potions and enchanted books carry their Java components.
    let ench = Enchantments::from_names(&["minecraft:protection".to_owned()]);
    let variants: Vec<ItemStack> = (1..=u32::try_from(items.creative.len()).unwrap_or(0))
        .filter_map(|n| items.creative(n, &ench))
        .collect();
    let healing = hybrid_data::registry::POTION
        .id("minecraft:healing")
        .unwrap();
    assert!(variants.iter().any(|s| {
        ItemId(s.item).name() == "minecraft:potion"
            && s.component(ids::POTION_CONTENTS)
                == Some(&[1, u8::try_from(healing).unwrap(), 0, 0, 0][..])
    }));
    assert!(variants.iter().any(|s| {
        ItemId(s.item).name() == "minecraft:enchanted_book"
            && s.component(ids::STORED_ENCHANTMENTS) == Some(&[1, 0, 4][..])
    }));
    assert!(
        variants
            .iter()
            .any(|s| ItemId(s.item).name() == "minecraft:tipped_arrow")
    );
    let mut out = Vec::new();
    items.write_instance(
        &mut out,
        &ItemStack::new(stone, 5),
        7,
        &Enchantments::default(),
    );
    let i = read_instance(&mut Reader::new(&out)).unwrap_or_default();
    assert_eq!((i.id, i.count, i.net_id), (id, 5, 7));
}
