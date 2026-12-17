//! Vanilla's block tags that placement and shape updates read. The data packs' tags (with
//! `/reload`) are read from the game data ([`crate::tags::GameTags`]); the built-in lists,
//! resolved from Vanilla's data pack (`data/minecraft/tags/block`), serve only without data
//! packs.
//!
//! The built-in lists are generated from the Vanilla tag files: regenerate them with
//! `cargo xtask place-tags` (also run by `cargo xtask version update`) rather than edit by hand.

use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::tags::{BlockTag, block};

/// A block tag: its handle, its id and the built-in sorted block ids.
#[derive(Debug)]
pub struct Tag {
    handle: BlockTag,
    name: &'static str,
    built_in: &'static [u16],
}

impl Tag {
    const fn new(handle: BlockTag, name: &'static str, built_in: &'static [u16]) -> Tag {
        Tag {
            handle,
            name,
            built_in,
        }
    }

    /// The tag id.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Whether `block` is in the tag of the data packs `tags`, or in the built-in list without
    /// data packs.
    #[inline]
    pub fn contains_in(&self, tags: &crate::tags::GameTags, block: BlockId) -> bool {
        tags.block_known(block.0, self.handle)
            .unwrap_or_else(|| self.built_in.binary_search(&block.0).is_ok())
    }

    /// Whether `block` is in the tag.
    #[inline]
    pub fn contains(&self, data: Option<&hybrid_gamedata::GameData>, block: BlockId) -> bool {
        match data {
            Some(d) => self.contains_in(&d.tags, block),
            None => self.built_in.binary_search(&block.0).is_ok(),
        }
    }

    /// Whether the block of `state` is in the tag (`BlockState.is(TagKey)`).
    #[inline]
    pub fn has(&self, data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
        self.contains(data, state.block())
    }
}

/// `#minecraft:all_hanging_signs`.
pub static ALL_HANGING_SIGNS: Tag = Tag::new(
    block::ALL_HANGING_SIGNS,
    "minecraft:all_hanging_signs",
    &[
        280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297,
        298, 299, 300, 301, 302, 303, 304, 305,
    ],
);
/// `#minecraft:animals_spawnable_on`.
pub static ANIMALS_SPAWNABLE_ON: Tag = Tag::new(
    block::ANIMALS_SPAWNABLE_ON,
    "minecraft:animals_spawnable_on",
    &[8],
);
/// `#minecraft:anvil`.
pub static ANVIL: Tag = Tag::new(block::ANVIL, "minecraft:anvil", &[524, 525, 526]);
/// `#minecraft:banners`.
pub static BANNERS: Tag = Tag::new(
    block::BANNERS,
    "minecraft:banners",
    &[
        626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643,
        644, 645, 646, 647, 648, 649, 650, 651, 652, 653, 654, 655, 656, 657,
    ],
);
/// `#minecraft:bars`.
pub static BARS: Tag = Tag::new(
    block::BARS,
    "minecraft:bars",
    &[395, 396, 397, 398, 399, 400, 401, 402, 403],
);
/// `#minecraft:beds`.
pub static BEDS: Tag = Tag::new(
    block::BEDS,
    "minecraft:beds",
    &[
        119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
    ],
);
/// `#minecraft:campfires`.
pub static CAMPFIRES: Tag = Tag::new(block::CAMPFIRES, "minecraft:campfires", &[959, 960]);
/// `#minecraft:candle_cakes`.
pub static CANDLE_CAKES: Tag = Tag::new(
    block::CANDLE_CAKES,
    "minecraft:candle_cakes",
    &[
        1061, 1062, 1063, 1064, 1065, 1066, 1067, 1068, 1069, 1070, 1071, 1072, 1073, 1074, 1075,
        1076, 1077,
    ],
);
/// `#minecraft:candles`.
pub static CANDLES: Tag = Tag::new(
    block::CANDLES,
    "minecraft:candles",
    &[
        1044, 1045, 1046, 1047, 1048, 1049, 1050, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058,
        1059, 1060,
    ],
);
/// `#minecraft:cannot_support_kelp`.
pub static CANNOT_SUPPORT_KELP: Tag = Tag::new(
    block::CANNOT_SUPPORT_KELP,
    "minecraft:cannot_support_kelp",
    &[739],
);
/// `#minecraft:cannot_support_seagrass`.
pub static CANNOT_SUPPORT_SEAGRASS: Tag = Tag::new(
    block::CANNOT_SUPPORT_SEAGRASS,
    "minecraft:cannot_support_seagrass",
    &[739],
);
/// `#minecraft:cannot_support_snow_layer`.
pub static CANNOT_SUPPORT_SNOW_LAYER: Tag = Tag::new(
    block::CANNOT_SUPPORT_SNOW_LAYER,
    "minecraft:cannot_support_snow_layer",
    &[326, 582],
);
/// `#minecraft:cats_can_lie_on`.
pub static CATS_CAN_LIE_ON: Tag = Tag::new(
    block::CATS_CAN_LIE_ON,
    "minecraft:cats_can_lie_on",
    &[
        119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
    ],
);
/// `#minecraft:cats_can_sit_on`.
pub static CATS_CAN_SIT_ON: Tag = Tag::new(
    block::CATS_CAN_SIT_ON,
    "minecraft:cats_can_sit_on",
    &[
        119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 245, 253,
    ],
);
/// `#minecraft:causes_continuous_geyser_eruptions`.
pub static CAUSES_CONTINUOUS_GEYSER_ERUPTIONS: Tag = Tag::new(
    block::CAUSES_CONTINUOUS_GEYSER_ERUPTIONS,
    "minecraft:causes_continuous_geyser_eruptions",
    &[38],
);
/// `#minecraft:causes_periodic_geyser_eruptions`.
pub static CAUSES_PERIODIC_GEYSER_ERUPTIONS: Tag = Tag::new(
    block::CAUSES_PERIODIC_GEYSER_ERUPTIONS,
    "minecraft:causes_periodic_geyser_eruptions",
    &[739],
);
/// `#minecraft:convertible_to_mud`.
pub static CONVERTIBLE_TO_MUD: Tag = Tag::new(
    block::CONVERTIBLE_TO_MUD,
    "minecraft:convertible_to_mud",
    &[9, 10, 1264],
);
/// `#minecraft:copper`.
pub static COPPER: Tag = Tag::new(
    block::COPPER,
    "minecraft:copper",
    &[1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155],
);
/// `#minecraft:copper_chests`.
pub static COPPER_CHESTS: Tag = Tag::new(
    block::COPPER_CHESTS,
    "minecraft:copper_chests",
    &[1222, 1223, 1224, 1225, 1226, 1227, 1228, 1229],
);
/// `#minecraft:copper_golem_statues`.
pub static COPPER_GOLEM_STATUES: Tag = Tag::new(
    block::COPPER_GOLEM_STATUES,
    "minecraft:copper_golem_statues",
    &[1230, 1231, 1232, 1233, 1234, 1235, 1236, 1237],
);
/// `#minecraft:coral_blocks`.
pub static CORAL_BLOCKS: Tag = Tag::new(
    block::CORAL_BLOCKS,
    "minecraft:coral_blocks",
    &[853, 854, 855, 856, 857],
);
/// `#minecraft:cushion_uses_collision_shape`.
pub static CUSHION_USES_COLLISION_SHAPE: Tag = Tag::new(
    block::CUSHION_USES_COLLISION_SHAPE,
    "minecraft:cushion_uses_collision_shape",
    &[441, 442, 443, 444, 534, 1009],
);
/// `#minecraft:dirt`.
pub static DIRT: Tag = Tag::new(block::DIRT, "minecraft:dirt", &[9, 10, 1264]);
/// `#minecraft:doors`.
pub static DOORS: Tag = Tag::new(
    block::DOORS,
    "minecraft:doors",
    &[
        265, 308, 711, 712, 713, 714, 715, 716, 717, 718, 719, 720, 999, 1000, 1190, 1191, 1192,
        1193, 1194, 1195, 1196, 1197,
    ],
);
/// `#minecraft:edible_for_sheep`.
pub static EDIBLE_FOR_SHEEP: Tag = Tag::new(
    block::EDIBLE_FOR_SHEEP,
    "minecraft:edible_for_sheep",
    &[140, 141, 145, 146],
);
/// `#minecraft:enables_bubble_column_drag_down`.
pub static ENABLES_BUBBLE_COLUMN_DRAG_DOWN: Tag = Tag::new(
    block::ENABLES_BUBBLE_COLUMN_DRAG_DOWN,
    "minecraft:enables_bubble_column_drag_down",
    &[739],
);
/// `#minecraft:enables_bubble_column_push_up`.
pub static ENABLES_BUBBLE_COLUMN_PUSH_UP: Tag = Tag::new(
    block::ENABLES_BUBBLE_COLUMN_PUSH_UP,
    "minecraft:enables_bubble_column_push_up",
    &[339],
);
/// `#minecraft:enchantment_power_provider`.
pub static ENCHANTMENT_POWER_PROVIDER: Tag = Tag::new(
    block::ENCHANTMENT_POWER_PROVIDER,
    "minecraft:enchantment_power_provider",
    &[221],
);
/// `#minecraft:enchantment_power_transmitter`.
pub static ENCHANTMENT_POWER_TRANSMITTER: Tag = Tag::new(
    block::ENCHANTMENT_POWER_TRANSMITTER,
    "minecraft:enchantment_power_transmitter",
    &[
        0, 37, 38, 140, 141, 142, 143, 144, 145, 146, 147, 148, 240, 241, 325, 420, 421, 422, 583,
        624, 625, 743, 894, 895, 896, 969, 970, 982, 1258, 1263,
    ],
);
/// `#minecraft:fences`.
pub static FENCES: Tag = Tag::new(
    block::FENCES,
    "minecraft:fences",
    &[
        337, 436, 701, 702, 703, 704, 705, 706, 707, 708, 709, 710, 989, 990,
    ],
);
/// `#minecraft:fire`.
pub static FIRE: Tag = Tag::new(block::FIRE, "minecraft:fire", &[240, 241]);
/// `#minecraft:foxes_spawnable_on`.
pub static FOXES_SPAWNABLE_ON: Tag = Tag::new(
    block::FOXES_SPAWNABLE_ON,
    "minecraft:foxes_spawnable_on",
    &[8, 10, 11, 325, 327],
);
/// `#minecraft:frog_prefer_jump_to`.
pub static FROG_PREFER_JUMP_TO: Tag = Tag::new(
    block::FROG_PREFER_JUMP_TO,
    "minecraft:frog_prefer_jump_to",
    &[428, 1260],
);
/// `#minecraft:grows_crops`.
pub static GROWS_CROPS: Tag = Tag::new(block::GROWS_CROPS, "minecraft:grows_crops", &[252]);
/// `#minecraft:guarded_by_piglins`.
pub static GUARDED_BY_PIGLINS: Tag = Tag::new(
    block::GUARDED_BY_PIGLINS,
    "minecraft:guarded_by_piglins",
    &[
        44, 45, 50, 217, 245, 455, 527, 745, 746, 747, 748, 749, 750, 751, 752, 753, 754, 755, 756,
        757, 758, 759, 760, 761, 939, 1035, 1222, 1223, 1224, 1225, 1226, 1227, 1228, 1229, 1290,
    ],
);
/// `#minecraft:ice_melts_when_destroyed_above`.
pub static ICE_MELTS_WHEN_DESTROYED_ABOVE: Tag = Tag::new(
    block::ICE_MELTS_WHEN_DESTROYED_ABOVE,
    "minecraft:ice_melts_when_destroyed_above",
    &[
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
        36, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83,
        84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104,
        105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122,
        123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 135, 138, 149, 150, 151, 152,
        153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167, 168, 169, 170,
        171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188,
        189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 199, 217, 218, 219, 220, 221, 222, 223,
        224, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 235, 236, 237, 242, 243, 244, 245,
        247, 248, 249, 250, 252, 253, 265, 268, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289,
        290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303, 304, 305, 307, 308,
        309, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 320, 321, 326, 327, 328, 329, 330,
        331, 332, 334, 336, 337, 338, 339, 340, 341, 342, 347, 349, 350, 351, 353, 354, 355, 356,
        357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 369, 370, 371, 372, 373, 374,
        375, 376, 377, 378, 379, 380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 391, 392,
        393, 394, 395, 396, 397, 398, 399, 400, 401, 402, 403, 404, 405, 406, 407, 408, 409, 410,
        411, 412, 413, 414, 415, 423, 424, 425, 426, 427, 429, 430, 431, 432, 433, 434, 435, 436,
        437, 439, 440, 441, 442, 443, 444, 446, 447, 448, 449, 452, 453, 454, 455, 458, 459, 460,
        461, 462, 463, 464, 465, 524, 525, 526, 527, 528, 529, 531, 532, 533, 534, 535, 536, 537,
        538, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 553, 554, 555, 556,
        557, 558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 569, 570, 571, 572, 573, 574,
        575, 576, 577, 578, 579, 580, 581, 582, 584, 585, 586, 587, 588, 589, 590, 591, 592, 593,
        594, 595, 612, 613, 614, 615, 616, 617, 618, 619, 626, 627, 628, 629, 630, 631, 632, 633,
        634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 649, 650, 651,
        652, 653, 654, 655, 656, 657, 658, 659, 660, 661, 662, 663, 664, 665, 666, 667, 668, 669,
        670, 671, 672, 673, 674, 675, 676, 677, 678, 679, 680, 681, 682, 683, 684, 685, 686, 687,
        688, 689, 690, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 701, 702, 703, 704, 705,
        706, 707, 708, 709, 710, 711, 712, 713, 714, 715, 716, 717, 718, 719, 720, 724, 725, 726,
        727, 728, 733, 735, 736, 737, 738, 739, 740, 741, 742, 744, 745, 746, 747, 748, 749, 750,
        751, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768,
        769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 784, 785, 786,
        787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 800, 801, 802, 803, 804,
        805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820, 821, 822,
        823, 824, 825, 826, 827, 828, 829, 830, 831, 832, 833, 834, 835, 836, 837, 838, 839, 840,
        841, 844, 845, 846, 847, 848, 849, 850, 851, 852, 853, 854, 855, 856, 857, 858, 859, 860,
        861, 862, 868, 869, 870, 871, 872, 878, 879, 880, 881, 882, 889, 890, 892, 897, 898, 899,
        900, 901, 902, 903, 904, 905, 906, 907, 908, 909, 910, 911, 912, 913, 914, 915, 916, 917,
        918, 919, 920, 921, 922, 923, 924, 925, 926, 927, 928, 929, 930, 931, 932, 933, 934, 935,
        936, 938, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 949, 950, 951, 952, 953, 954,
        955, 956, 957, 958, 959, 960, 962, 963, 964, 965, 966, 968, 971, 972, 973, 974, 975, 977,
        983, 984, 985, 986, 987, 988, 989, 990, 991, 992, 993, 994, 995, 996, 999, 1000, 1005,
        1006, 1007, 1008, 1009, 1010, 1011, 1012, 1013, 1014, 1015, 1016, 1017, 1018, 1023, 1024,
        1025, 1026, 1027, 1028, 1029, 1030, 1031, 1032, 1033, 1034, 1035, 1036, 1037, 1038, 1040,
        1041, 1042, 1043, 1061, 1062, 1063, 1064, 1065, 1066, 1067, 1068, 1069, 1070, 1071, 1072,
        1073, 1074, 1075, 1076, 1077, 1078, 1080, 1081, 1082, 1083, 1084, 1085, 1086, 1087, 1088,
        1089, 1090, 1091, 1092, 1093, 1094, 1095, 1096, 1097, 1098, 1099, 1100, 1101, 1102, 1103,
        1104, 1105, 1106, 1107, 1108, 1109, 1110, 1111, 1112, 1113, 1114, 1115, 1116, 1117, 1118,
        1119, 1120, 1121, 1122, 1123, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1132, 1133,
        1134, 1135, 1136, 1137, 1138, 1139, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149,
        1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1158, 1159, 1160, 1161, 1162, 1163, 1164,
        1165, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 1174, 1175, 1176, 1177, 1178, 1179,
        1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194,
        1195, 1196, 1197, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209,
        1210, 1211, 1212, 1213, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1222, 1223, 1224,
        1225, 1226, 1227, 1228, 1229, 1238, 1239, 1240, 1241, 1242, 1243, 1244, 1245, 1246, 1247,
        1248, 1249, 1259, 1264, 1265, 1266, 1267, 1268, 1269, 1270, 1271, 1272, 1273, 1274, 1275,
        1276, 1277, 1278, 1279, 1280, 1281, 1282, 1283, 1284, 1285, 1286, 1287, 1288, 1289, 1290,
        1293, 1294, 1295, 1297, 1298, 1299, 1300, 1301, 1303,
    ],
);
/// `#minecraft:impermeable`.
pub static IMPERMEABLE: Tag = Tag::new(
    block::IMPERMEABLE,
    "minecraft:impermeable",
    &[
        110, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 582,
        1139,
    ],
);
/// `#minecraft:leaves`.
pub static LEAVES: Tag = Tag::new(
    block::LEAVES,
    "minecraft:leaves",
    &[
        94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107,
    ],
);
/// `#minecraft:lightning_rods`.
pub static LIGHTNING_RODS: Tag = Tag::new(
    block::LIGHTNING_RODS,
    "minecraft:lightning_rods",
    &[1238, 1239, 1240, 1241, 1242, 1243, 1244, 1245],
);
/// `#minecraft:logs`.
pub static LOGS: Tag = Tag::new(
    block::LOGS,
    "minecraft:logs",
    &[
        20, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 75, 76,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 962, 963, 964, 965,
        971, 972, 973, 974,
    ],
);
/// `#minecraft:maintains_farmland`.
pub static MAINTAINS_FARMLAND: Tag = Tag::new(
    block::MAINTAINS_FARMLAND,
    "minecraft:maintains_farmland",
    &[
        199, 202, 251, 416, 417, 418, 419, 423, 497, 498, 691, 692, 693, 694, 695, 696, 697, 698,
        699, 700, 729, 730, 732, 993, 994,
    ],
);
/// `#minecraft:mob_interactable_doors`.
pub static MOB_INTERACTABLE_DOORS: Tag = Tag::new(
    block::MOB_INTERACTABLE_DOORS,
    "minecraft:mob_interactable_doors",
    &[
        265, 711, 712, 713, 714, 715, 716, 717, 718, 719, 720, 999, 1000, 1190, 1191, 1192, 1193,
        1194, 1195, 1196, 1197,
    ],
);
/// `#minecraft:nylium`.
pub static NYLIUM: Tag = Tag::new(block::NYLIUM, "minecraft:nylium", &[966, 975]);
/// `#minecraft:overrides_mushroom_light_requirement`.
pub static OVERRIDES_MUSHROOM_LIGHT_REQUIREMENT: Tag = Tag::new(
    block::OVERRIDES_MUSHROOM_LIGHT_REQUIREMENT,
    "minecraft:overrides_mushroom_light_requirement",
    &[11, 427, 966, 975],
);
/// `#minecraft:pale_oak_logs`.
pub static PALE_OAK_LOGS: Tag = Tag::new(
    block::PALE_OAK_LOGS,
    "minecraft:pale_oak_logs",
    &[20, 58, 70, 91],
);
/// `#minecraft:parrots_spawnable_on`.
pub static PARROTS_SPAWNABLE_ON: Tag = Tag::new(
    block::PARROTS_SPAWNABLE_ON,
    "minecraft:parrots_spawnable_on",
    &[
        0, 8, 20, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73,
        75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97,
        98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 962, 963, 964, 965, 971, 972, 973, 974,
    ],
);
/// `#minecraft:polar_bears_spawnable_on_alternate`.
pub static POLAR_BEARS_SPAWNABLE_ON_ALTERNATE: Tag = Tag::new(
    block::POLAR_BEARS_SPAWNABLE_ON_ALTERNATE,
    "minecraft:polar_bears_spawnable_on_alternate",
    &[326],
);
/// `#minecraft:prevent_mob_spawning_inside`.
pub static PREVENT_MOB_SPAWNING_INSIDE: Tag = Tag::new(
    block::PREVENT_MOB_SPAWNING_INSIDE,
    "minecraft:prevent_mob_spawning_inside",
    &[136, 137, 267, 539],
);
/// `#minecraft:prevents_nearby_leaf_decay`.
pub static PREVENTS_NEARBY_LEAF_DECAY: Tag = Tag::new(
    block::PREVENTS_NEARBY_LEAF_DECAY,
    "minecraft:prevents_nearby_leaf_decay",
    &[
        20, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 75, 76,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 962, 963, 964, 965,
        971, 972, 973, 974,
    ],
);
/// `#minecraft:rabbits_spawnable_on`.
pub static RABBITS_SPAWNABLE_ON: Tag = Tag::new(
    block::RABBITS_SPAWNABLE_ON,
    "minecraft:rabbits_spawnable_on",
    &[8, 39, 325, 327],
);
/// `#minecraft:rails`.
pub static RAILS: Tag = Tag::new(block::RAILS, "minecraft:rails", &[136, 137, 267, 539]);
/// `#minecraft:required_for_poplar_leaf_ambience`.
pub static REQUIRED_FOR_POPLAR_LEAF_AMBIENCE: Tag = Tag::new(
    block::REQUIRED_FOR_POPLAR_LEAF_AMBIENCE,
    "minecraft:required_for_poplar_leaf_ambience",
    &[51, 52, 53, 54, 55, 56, 57, 58, 59, 60],
);
/// `#minecraft:sand`.
pub static SAND: Tag = Tag::new(block::SAND, "minecraft:sand", &[39, 40, 41]);
/// `#minecraft:sculk_growth_inhibitors`.
pub static SCULK_GROWTH_INHIBITORS: Tag = Tag::new(
    block::SCULK_GROWTH_INHIBITORS,
    "minecraft:sculk_growth_inhibitors",
    &[1141, 1146],
);
/// `#minecraft:sculk_replaceable`.
pub static SCULK_REPLACEABLE: Tag = Tag::new(
    block::SCULK_REPLACEABLE,
    "minecraft:sculk_replaceable",
    &[
        1, 2, 4, 6, 8, 9, 10, 11, 39, 41, 42, 62, 115, 334, 338, 339, 340, 341, 427, 447, 541, 542,
        543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 553, 554, 555, 556, 612, 658, 966, 975,
        1024, 1085, 1099, 1113, 1126, 1246, 1259, 1264, 1265, 1266, 1287, 1303,
    ],
);
/// `#minecraft:sculk_replaceable_world_gen`.
pub static SCULK_REPLACEABLE_WORLD_GEN: Tag = Tag::new(
    block::SCULK_REPLACEABLE_WORLD_GEN,
    "minecraft:sculk_replaceable_world_gen",
    &[
        1, 2, 4, 6, 8, 9, 10, 11, 39, 41, 42, 62, 115, 334, 338, 339, 340, 341, 427, 447, 541, 542,
        543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 553, 554, 555, 556, 612, 658, 966, 975,
        1024, 1085, 1099, 1113, 1126, 1246, 1259, 1264, 1265, 1266, 1267, 1271, 1275, 1279, 1284,
        1285, 1287, 1303,
    ],
);
/// `#minecraft:shears_extreme_breaking_speed`.
pub static SHEARS_EXTREME_BREAKING_SPEED: Tag = Tag::new(
    block::SHEARS_EXTREME_BREAKING_SPEED,
    "minecraft:shears_extreme_breaking_speed",
    &[
        94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107,
    ],
);
/// `#minecraft:shears_major_breaking_speed`.
pub static SHEARS_MAJOR_BREAKING_SPEED: Tag = Tag::new(
    block::SHEARS_MAJOR_BREAKING_SPEED,
    "minecraft:shears_major_breaking_speed",
    &[
        151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167, 168,
        169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186,
        187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198,
    ],
);
/// `#minecraft:shears_minor_breaking_speed`.
pub static SHEARS_MINOR_BREAKING_SPEED: Tag = Tag::new(
    block::SHEARS_MINOR_BREAKING_SPEED,
    "minecraft:shears_minor_breaking_speed",
    &[420, 421],
);
/// `#minecraft:shulker_boxes`.
pub static SHULKER_BOXES: Tag = Tag::new(
    block::SHULKER_BOXES,
    "minecraft:shulker_boxes",
    &[
        745, 746, 747, 748, 749, 750, 751, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761,
    ],
);
/// `#minecraft:sniffer_egg_hatch_boost`.
pub static SNIFFER_EGG_HATCH_BOOST: Tag = Tag::new(
    block::SNIFFER_EGG_HATCH_BOOST,
    "minecraft:sniffer_egg_hatch_boost",
    &[1259],
);
/// `#minecraft:snow`.
pub static SNOW: Tag = Tag::new(block::SNOW, "minecraft:snow", &[325, 327, 1140]);
/// `#minecraft:soul_fire_base_blocks`.
pub static SOUL_FIRE_BASE_BLOCKS: Tag = Tag::new(
    block::SOUL_FIRE_BASE_BLOCKS,
    "minecraft:soul_fire_base_blocks",
    &[339, 340],
);
/// `#minecraft:speeds_up_zombie_villager_curing`.
pub static SPEEDS_UP_ZOMBIE_VILLAGER_CURING: Tag = Tag::new(
    block::SPEEDS_UP_ZOMBIE_VILLAGER_CURING,
    "minecraft:speeds_up_zombie_villager_curing",
    &[
        119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 395,
    ],
);
/// `#minecraft:speleothems`.
pub static SPELEOTHEMS: Tag = Tag::new(
    block::SPELEOTHEMS,
    "minecraft:speleothems",
    &[1247, 1248, 1249],
);
/// `#minecraft:support_override_cactus_flower`.
pub static SUPPORT_OVERRIDE_CACTUS_FLOWER: Tag = Tag::new(
    block::SUPPORT_OVERRIDE_CACTUS_FLOWER,
    "minecraft:support_override_cactus_flower",
    &[252, 332],
);
/// `#minecraft:support_override_snow_layer`.
pub static SUPPORT_OVERRIDE_SNOW_LAYER: Tag = Tag::new(
    block::SUPPORT_OVERRIDE_SNOW_LAYER,
    "minecraft:support_override_snow_layer",
    &[339, 1013, 1265],
);
/// `#minecraft:supports_azalea`.
pub static SUPPORTS_AZALEA: Tag = Tag::new(
    block::SUPPORTS_AZALEA,
    "minecraft:supports_azalea",
    &[8, 9, 10, 11, 62, 252, 334, 427, 1259, 1264, 1265, 1303],
);
/// `#minecraft:supports_bamboo`.
pub static SUPPORTS_BAMBOO: Tag = Tag::new(
    block::SUPPORTS_BAMBOO,
    "minecraft:supports_bamboo",
    &[
        8, 9, 10, 11, 39, 40, 41, 42, 43, 62, 427, 891, 892, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_big_dripleaf`.
pub static SUPPORTS_BIG_DRIPLEAF: Tag = Tag::new(
    block::SUPPORTS_BIG_DRIPLEAF,
    "minecraft:supports_big_dripleaf",
    &[8, 9, 10, 11, 62, 252, 334, 427, 1259, 1264, 1265],
);
/// `#minecraft:supports_cactus`.
pub static SUPPORTS_CACTUS: Tag = Tag::new(
    block::SUPPORTS_CACTUS,
    "minecraft:supports_cactus",
    &[39, 40, 41],
);
/// `#minecraft:supports_chorus_flower`.
pub static SUPPORTS_CHORUS_FLOWER: Tag = Tag::new(
    block::SUPPORTS_CHORUS_FLOWER,
    "minecraft:supports_chorus_flower",
    &[447],
);
/// `#minecraft:supports_chorus_plant`.
pub static SUPPORTS_CHORUS_PLANT: Tag = Tag::new(
    block::SUPPORTS_CHORUS_PLANT,
    "minecraft:supports_chorus_plant",
    &[447],
);
/// `#minecraft:supports_cocoa`.
pub static SUPPORTS_COCOA: Tag = Tag::new(
    block::SUPPORTS_COCOA,
    "minecraft:supports_cocoa",
    &[54, 66, 78, 87],
);
/// `#minecraft:supports_crimson_fungus`.
pub static SUPPORTS_CRIMSON_FUNGUS: Tag = Tag::new(
    block::SUPPORTS_CRIMSON_FUNGUS,
    "minecraft:supports_crimson_fungus",
    &[
        8, 9, 10, 11, 62, 252, 340, 427, 966, 975, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_crimson_roots`.
pub static SUPPORTS_CRIMSON_ROOTS: Tag = Tag::new(
    block::SUPPORTS_CRIMSON_ROOTS,
    "minecraft:supports_crimson_roots",
    &[
        8, 9, 10, 11, 62, 252, 340, 427, 966, 975, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_crops`.
pub static SUPPORTS_CROPS: Tag =
    Tag::new(block::SUPPORTS_CROPS, "minecraft:supports_crops", &[252]);
/// `#minecraft:supports_dry_vegetation`.
pub static SUPPORTS_DRY_VEGETATION: Tag = Tag::new(
    block::SUPPORTS_DRY_VEGETATION,
    "minecraft:supports_dry_vegetation",
    &[
        8, 9, 10, 11, 39, 40, 41, 62, 252, 427, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550,
        551, 552, 553, 554, 555, 556, 612, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_frogspawn`.
pub static SUPPORTS_FROGSPAWN: Tag = Tag::new(
    block::SUPPORTS_FROGSPAWN,
    "minecraft:supports_frogspawn",
    &[],
);
/// `#minecraft:supports_hanging_mangrove_propagule`.
pub static SUPPORTS_HANGING_MANGROVE_PROPAGULE: Tag = Tag::new(
    block::SUPPORTS_HANGING_MANGROVE_PROPAGULE,
    "minecraft:supports_hanging_mangrove_propagule",
    &[102],
);
/// `#minecraft:supports_lily_pad`.
pub static SUPPORTS_LILY_PAD: Tag = Tag::new(
    block::SUPPORTS_LILY_PAD,
    "minecraft:supports_lily_pad",
    &[326, 737, 738],
);
/// `#minecraft:supports_mangrove_propagule`.
pub static SUPPORTS_MANGROVE_PROPAGULE: Tag = Tag::new(
    block::SUPPORTS_MANGROVE_PROPAGULE,
    "minecraft:supports_mangrove_propagule",
    &[8, 9, 10, 11, 62, 252, 334, 427, 1259, 1264, 1265, 1303],
);
/// `#minecraft:supports_melon_stem`.
pub static SUPPORTS_MELON_STEM: Tag = Tag::new(
    block::SUPPORTS_MELON_STEM,
    "minecraft:supports_melon_stem",
    &[252],
);
/// `#minecraft:supports_melon_stem_fruit`.
pub static SUPPORTS_MELON_STEM_FRUIT: Tag = Tag::new(
    block::SUPPORTS_MELON_STEM_FRUIT,
    "minecraft:supports_melon_stem_fruit",
    &[8, 9, 10, 11, 62, 252, 427, 1259, 1264, 1265, 1303],
);
/// `#minecraft:supports_nether_sprouts`.
pub static SUPPORTS_NETHER_SPROUTS: Tag = Tag::new(
    block::SUPPORTS_NETHER_SPROUTS,
    "minecraft:supports_nether_sprouts",
    &[
        8, 9, 10, 11, 62, 252, 340, 427, 966, 975, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_nether_wart`.
pub static SUPPORTS_NETHER_WART: Tag = Tag::new(
    block::SUPPORTS_NETHER_WART,
    "minecraft:supports_nether_wart",
    &[339],
);
/// `#minecraft:supports_pumpkin_stem`.
pub static SUPPORTS_PUMPKIN_STEM: Tag = Tag::new(
    block::SUPPORTS_PUMPKIN_STEM,
    "minecraft:supports_pumpkin_stem",
    &[252],
);
/// `#minecraft:supports_pumpkin_stem_fruit`.
pub static SUPPORTS_PUMPKIN_STEM_FRUIT: Tag = Tag::new(
    block::SUPPORTS_PUMPKIN_STEM_FRUIT,
    "minecraft:supports_pumpkin_stem_fruit",
    &[8, 9, 10, 11, 62, 252, 427, 1259, 1264, 1265, 1303],
);
/// `#minecraft:supports_small_dripleaf`.
pub static SUPPORTS_SMALL_DRIPLEAF: Tag = Tag::new(
    block::SUPPORTS_SMALL_DRIPLEAF,
    "minecraft:supports_small_dripleaf",
    &[334, 1259],
);
/// `#minecraft:supports_sugar_cane`.
pub static SUPPORTS_SUGAR_CANE: Tag = Tag::new(
    block::SUPPORTS_SUGAR_CANE,
    "minecraft:supports_sugar_cane",
    &[8, 9, 10, 11, 39, 40, 41, 62, 427, 1259, 1264, 1265, 1303],
);
/// `#minecraft:supports_sugar_cane_adjacently`.
pub static SUPPORTS_SUGAR_CANE_ADJACENTLY: Tag = Tag::new(
    block::SUPPORTS_SUGAR_CANE_ADJACENTLY,
    "minecraft:supports_sugar_cane_adjacently",
    &[737],
);
/// `#minecraft:supports_vegetation`.
pub static SUPPORTS_VEGETATION: Tag = Tag::new(
    block::SUPPORTS_VEGETATION,
    "minecraft:supports_vegetation",
    &[8, 9, 10, 11, 62, 252, 427, 1259, 1264, 1265, 1303],
);
/// `#minecraft:supports_warped_fungus`.
pub static SUPPORTS_WARPED_FUNGUS: Tag = Tag::new(
    block::SUPPORTS_WARPED_FUNGUS,
    "minecraft:supports_warped_fungus",
    &[
        8, 9, 10, 11, 62, 252, 340, 427, 966, 975, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_warped_roots`.
pub static SUPPORTS_WARPED_ROOTS: Tag = Tag::new(
    block::SUPPORTS_WARPED_ROOTS,
    "minecraft:supports_warped_roots",
    &[
        8, 9, 10, 11, 62, 252, 340, 427, 966, 975, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:supports_wither_rose`.
pub static SUPPORTS_WITHER_ROSE: Tag = Tag::new(
    block::SUPPORTS_WITHER_ROSE,
    "minecraft:supports_wither_rose",
    &[
        8, 9, 10, 11, 62, 252, 338, 339, 340, 427, 1259, 1264, 1265, 1303,
    ],
);
/// `#minecraft:trapdoors`.
pub static TRAPDOORS: Tag = Tag::new(
    block::TRAPDOORS,
    "minecraft:trapdoors",
    &[
        369, 370, 371, 372, 373, 374, 375, 376, 377, 378, 379, 584, 991, 992, 1198, 1199, 1200,
        1201, 1202, 1203, 1204, 1205,
    ],
);
/// `#minecraft:triggers_ambient_dried_ghast_block_sounds`.
pub static TRIGGERS_AMBIENT_DRIED_GHAST_BLOCK_SOUNDS: Tag = Tag::new(
    block::TRIGGERS_AMBIENT_DRIED_GHAST_BLOCK_SOUNDS,
    "minecraft:triggers_ambient_dried_ghast_block_sounds",
    &[339, 340],
);
/// `#minecraft:underwater_bonemeals`.
pub static UNDERWATER_BONEMEALS: Tag = Tag::new(
    block::UNDERWATER_BONEMEALS,
    "minecraft:underwater_bonemeals",
    &[
        147, 863, 864, 865, 866, 867, 873, 874, 875, 876, 877, 883, 884, 885, 886, 887,
    ],
);
/// `#minecraft:unstable_bottom_center`.
pub static UNSTABLE_BOTTOM_CENTER: Tag = Tag::new(
    block::UNSTABLE_BOTTOM_CENTER,
    "minecraft:unstable_bottom_center",
    &[
        423, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 993, 994,
    ],
);
/// `#minecraft:vibration_resonators`.
pub static VIBRATION_RESONATORS: Tag = Tag::new(
    block::VIBRATION_RESONATORS,
    "minecraft:vibration_resonators",
    &[1078],
);
/// `#minecraft:villager_babies_can_jump_on_bed`.
pub static VILLAGER_BABIES_CAN_JUMP_ON_BED: Tag = Tag::new(
    block::VILLAGER_BABIES_CAN_JUMP_ON_BED,
    "minecraft:villager_babies_can_jump_on_bed",
    &[
        119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
    ],
);
/// `#minecraft:villagers_can_sleep_on_bed`.
pub static VILLAGERS_CAN_SLEEP_ON_BED: Tag = Tag::new(
    block::VILLAGERS_CAN_SLEEP_ON_BED,
    "minecraft:villagers_can_sleep_on_bed",
    &[
        119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
    ],
);
/// `#minecraft:wall_corals`.
pub static WALL_CORALS: Tag = Tag::new(
    block::WALL_CORALS,
    "minecraft:wall_corals",
    &[883, 884, 885, 886, 887],
);
/// `#minecraft:wall_hanging_signs`.
pub static WALL_HANGING_SIGNS: Tag = Tag::new(
    block::WALL_HANGING_SIGNS,
    "minecraft:wall_hanging_signs",
    &[
        293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303, 304, 305,
    ],
);
/// `#minecraft:wall_post_override`.
pub static WALL_POST_OVERRIDE: Tag = Tag::new(
    block::WALL_POST_OVERRIDE,
    "minecraft:wall_post_override",
    &[
        215, 216, 238, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 269, 270, 271, 272,
        273, 274, 275, 276, 277, 278, 279, 307, 309, 310, 311, 312, 313, 314, 315, 316, 317, 318,
        319, 322, 333, 343, 345, 457, 528, 529, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635,
        636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 649, 650, 651, 652, 653,
        654, 655, 656, 657, 987, 988, 1001, 1002, 1003, 1004, 1038,
    ],
);
/// `#minecraft:walls`.
pub static WALLS: Tag = Tag::new(
    block::WALLS,
    "minecraft:walls",
    &[
        331, 433, 464, 465, 618, 924, 925, 926, 927, 928, 929, 930, 931, 932, 933, 934, 935, 936,
        1026, 1034, 1040, 1088, 1092, 1097, 1103, 1107, 1111, 1116, 1120, 1124, 1130, 1134, 1138,
        1270, 1274, 1278, 1282,
    ],
);
/// `#minecraft:wither_summon_base_blocks`.
pub static WITHER_SUMMON_BASE_BLOCKS: Tag = Tag::new(
    block::WITHER_SUMMON_BASE_BLOCKS,
    "minecraft:wither_summon_base_blocks",
    &[339, 340],
);
/// `#minecraft:wolves_spawnable_on`.
pub static WOLVES_SPAWNABLE_ON: Tag = Tag::new(
    block::WOLVES_SPAWNABLE_ON,
    "minecraft:wolves_spawnable_on",
    &[8, 10, 11, 325, 327],
);
/// `#minecraft:wooden_fences`.
pub static WOODEN_FENCES: Tag = Tag::new(
    block::WOODEN_FENCES,
    "minecraft:wooden_fences",
    &[
        337, 701, 702, 703, 704, 705, 706, 707, 708, 709, 710, 989, 990,
    ],
);
/// `#minecraft:wooden_shelves`.
pub static WOODEN_SHELVES: Tag = Tag::new(
    block::WOODEN_SHELVES,
    "minecraft:wooden_shelves",
    &[
        223, 224, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 235,
    ],
);

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_data::block::ids;
    use std::collections::HashMap;

    #[test]
    fn data_pack_tags_replace_the_built_in_ones() {
        let none = crate::tags::GameTags::default();
        assert!(FENCES.contains_in(&none, ids::OAK_FENCE));
        assert!(!FENCES.contains_in(&none, ids::STONE));
        let tags = HashMap::from([(
            "minecraft:block".to_owned(),
            HashMap::from([("minecraft:fences".to_owned(), vec![u32::from(ids::STONE.0)])]),
        )]);
        let compiled = crate::tags::GameTags::build(&tags);
        assert!(FENCES.contains_in(&compiled, ids::STONE));
        assert!(!FENCES.contains_in(&compiled, ids::OAK_FENCE));
        // A tag the packs do not have is empty, like Vanilla.
        assert!(!BEDS.contains_in(&compiled, ids::RED_BED));
    }
}
