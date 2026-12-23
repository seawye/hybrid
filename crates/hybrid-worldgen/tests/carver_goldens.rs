//! Carvers and value/height providers against Vanilla 26.3 (`CarverGoldens.java`).
#![allow(
    clippy::cast_possible_wrap,
    reason = "test data: golden counts, indices and hashes fit the target types"
)]

mod common;

use hybrid_base::ChunkPos;
use hybrid_base::jcast;
use hybrid_base::random::LegacyRandom;
use hybrid_chunk::slots::{CarverRule, FeatureFactors};
use hybrid_worldgen::carver::providers::{FloatProvider, HeightProvider, IntProvider};
use hybrid_worldgen::carver::{
    CarverId, CarverPlans, CarverRandom, CarverRegistry, CarverRules, CarvingMask,
    WorldGenerationContext, carve_chunk,
};
use serde_json::Value;

fn int(v: &Value) -> i64 {
    v.as_i64().expect("int")
}

fn context(json: &Value) -> WorldGenerationContext {
    WorldGenerationContext::new(
        jcast::l2i(int(&json["min_gen_y"])),
        jcast::l2i(int(&json["gen_depth"])),
        jcast::l2i(int(&json["sea_level"])),
    )
}

fn parse(json: &Value) -> Value {
    serde_json::from_str(json.as_str().expect("provider json")).expect("provider JSON")
}

#[test]
fn carving_masks_match_vanilla() {
    let golden = common::golden("carver");
    let registry = CarverRegistry::load(common::packs()).expect("carver registry");
    let sets: Vec<(String, Vec<CarverId>, WorldGenerationContext)> = ["overworld", "nether"]
        .iter()
        .map(|name| {
            let names: Vec<String> = golden["carver_sets"][name]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap().to_owned())
                .collect();
            let ids = registry.ids(&names).expect("carver ids");
            ((*name).to_owned(), ids, context(&golden[*name]))
        })
        .collect();

    let mut failures = Vec::new();
    for run in golden["runs"].as_array().unwrap() {
        let set = run["set"].as_str().unwrap();
        let (_, ids, ctx) = sets.iter().find(|(n, _, _)| n == set).unwrap();
        let seed = int(&run["seed"]);
        let pos = ChunkPos::new(jcast::l2i(int(&run["x"])), jcast::l2i(int(&run["z"])));
        let lookup = |_: ChunkPos| ids.as_slice();
        let mask = carve_chunk(&registry, &lookup, seed, pos, ctx, None);
        // The same from the shared per-source plans.
        let plans = CarverPlans::default();
        assert_eq!(
            carve_chunk(&registry, &lookup, seed, pos, ctx, Some(&plans)),
            mask,
            "{set} seed {seed} chunk {pos:?}: planned carving differs"
        );

        assert_eq!(i64::from(mask.min_y()), int(&run["min_y"]));
        assert_eq!(i64::from(mask.max_y()), int(&run["max_y"]));
        let bit_hash = mask
            .set_bits()
            .fold(0_i64, |h, i| h.wrapping_mul(31).wrapping_add(i as i64));
        let mut visit_hash = 0_i64;
        let mut segments = Vec::new();
        mask.visit(|x, z, bottom, top| {
            for v in [x, z, bottom, top] {
                visit_hash = visit_hash.wrapping_mul(31).wrapping_add(i64::from(v));
            }
            if segments.len() < 6 {
                segments.push(Value::from(vec![x, z, bottom, top]));
            }
        });
        let ok = mask.count() as i64 == int(&run["count"])
            && bit_hash == int(&run["bit_hash"])
            && visit_hash == int(&run["visit_hash"])
            && Value::from(segments.clone()) == run["segments"];
        if !ok {
            failures.push(format!(
                "{set} seed {seed} chunk {pos:?}: count {} vs {}, segments {:?} vs {}",
                mask.count(),
                run["count"],
                segments,
                run["segments"]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn seeds() -> [i64; 3] {
    [0, 42, -7302402383914416]
}

#[test]
fn int_providers_match_vanilla() {
    let golden = common::golden("carver");
    for entry in golden["providers"]["int"].as_array().unwrap() {
        let provider = IntProvider::from_json(&parse(&entry["json"])).expect("int provider");
        assert_eq!(
            i64::from(provider.min_inclusive()),
            int(&entry["min"]),
            "{}",
            entry["json"]
        );
        assert_eq!(
            i64::from(provider.max_inclusive()),
            int(&entry["max"]),
            "{}",
            entry["json"]
        );
        let mut samples = Vec::new();
        for seed in seeds() {
            let mut random = LegacyRandom::new(seed);
            for _ in 0..24 {
                samples.push(Value::from(provider.sample(&mut random)));
            }
        }
        assert_eq!(Value::from(samples), entry["samples"], "{}", entry["json"]);
    }
}

#[test]
fn float_providers_match_vanilla() {
    let golden = common::golden("carver");
    for entry in golden["providers"]["float"].as_array().unwrap() {
        let provider = FloatProvider::from_json(&parse(&entry["json"])).expect("float provider");
        assert_eq!(
            provider.min().to_bits(),
            common::f32_bits(&entry["min"]).to_bits()
        );
        assert_eq!(
            provider.max().to_bits(),
            common::f32_bits(&entry["max"]).to_bits()
        );
        let mut samples = Vec::new();
        for seed in seeds() {
            let mut random = LegacyRandom::new(seed);
            for _ in 0..24 {
                samples.push(Value::from(
                    provider.sample(&mut random).to_bits().cast_signed(),
                ));
            }
        }
        assert_eq!(Value::from(samples), entry["samples"], "{}", entry["json"]);
    }
}

#[test]
fn height_providers_match_vanilla() {
    let golden = common::golden("carver");
    let contexts = [context(&golden["overworld"]), context(&golden["nether"])];
    for entry in golden["providers"]["height"].as_array().unwrap() {
        let provider = HeightProvider::from_json(&parse(&entry["json"])).expect("height provider");
        let mut samples = Vec::new();
        for ctx in &contexts {
            for seed in seeds() {
                let mut random = LegacyRandom::new(seed);
                for _ in 0..24 {
                    samples.push(Value::from(provider.sample(&mut random, ctx)));
                }
            }
        }
        assert_eq!(Value::from(samples), entry["samples"], "{}", entry["json"]);
    }
}

#[test]
fn worldgen_random_keeps_its_gaussian_cache() {
    let golden = common::golden("carver");
    let normal = FloatProvider::from_json(&parse(&golden["providers"]["float"][4]["json"]))
        .expect("clamped normal");
    let mut samples = Vec::new();
    for seed in seeds() {
        let mut random = CarverRandom::new();
        for i in 0..8 {
            random.set_large_feature_seed(seed + i, 3, -4);
            samples.push(Value::from(
                normal.sample(&mut random).to_bits().cast_signed(),
            ));
            if i % 3 == 0 {
                samples.push(Value::from(
                    normal.sample(&mut random).to_bits().cast_signed(),
                ));
            }
        }
    }
    assert_eq!(
        Value::from(samples),
        golden["providers"]["worldgen_random_gaussian"]
    );
}

/// Per-chunk factors: `value` in every chunk, counting the calls.
#[derive(Debug)]
struct Factors {
    value: f32,
    calls: std::sync::atomic::AtomicUsize,
}

impl FeatureFactors for Factors {
    fn factors(&self, _: ChunkPos, out: &mut [f32]) {
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        out.fill(self.value);
    }
}

/// Carver rules scale the carvers' start probability: 1 keeps Vanilla's carving block for block,
/// 0 carves nothing, 2 starts a superset of Vanilla's carvers, and a rule's factor is the one
/// of the chunk a carver starts in.
#[test]
fn carver_rules_scale_the_starts() {
    let golden = common::golden("carver");
    let packs = common::packs();
    let registry = CarverRegistry::load(packs).expect("carver registry");
    let names: Vec<String> = golden["carver_sets"]["overworld"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_owned())
        .collect();
    let ids = registry.ids(&names).expect("carver ids");
    let ctx = context(&golden["overworld"]);
    let rules = |scale: f32, factor: Option<u32>, value: Option<f32>| {
        let all: Vec<CarverRule> = names
            .iter()
            .map(|carver| CarverRule {
                carver: carver.clone(),
                scale,
                factor,
            })
            .collect();
        let factors = value.map(|value| {
            std::sync::Arc::new(Factors {
                value,
                calls: std::sync::atomic::AtomicUsize::new(0),
            }) as std::sync::Arc<dyn FeatureFactors>
        });
        CarverRules::new(&registry, packs, &all, factors).expect("carver rules")
    };
    let carve = |rules: &CarverRules, seed: i64, pos: ChunkPos| -> CarvingMask {
        let lookup = |_: ChunkPos| ids.as_slice();
        let mut plans = CarverPlans::default();
        plans.set_rules(rules.clone());
        carve_chunk(&registry, &lookup, seed, pos, &ctx, Some(&plans))
    };
    let (vanilla, same, none) = (
        CarverRules::default(),
        rules(1.0, None, None),
        rules(0.0, None, None),
    );
    let (double, factor_one, factor_zero) = (
        rules(2.0, None, None),
        rules(1.0, Some(3), Some(1.0)),
        rules(1.0, Some(3), Some(0.0)),
    );
    let mut carved = 0;
    for run in golden["runs"].as_array().unwrap() {
        if run["set"].as_str() != Some("overworld") {
            continue;
        }
        let seed = int(&run["seed"]);
        let pos = ChunkPos::new(jcast::l2i(int(&run["x"])), jcast::l2i(int(&run["z"])));
        let expected = carve(&vanilla, seed, pos);
        carved += expected.count();
        assert_eq!(carve(&same, seed, pos), expected, "scale 1 at {pos:?}");
        assert_eq!(
            carve(&factor_one, seed, pos),
            expected,
            "factor 1 at {pos:?}"
        );
        assert_eq!(carve(&none, seed, pos).count(), 0, "scale 0 at {pos:?}");
        assert_eq!(
            carve(&factor_zero, seed, pos).count(),
            0,
            "factor 0 at {pos:?}"
        );
        let more = carve(&double, seed, pos);
        let bits: std::collections::HashSet<_> = more.set_bits().collect();
        assert!(
            expected.set_bits().all(|bit| bits.contains(&bit)),
            "scale 2 at {pos:?} keeps Vanilla's carving"
        );
    }
    assert!(carved > 0, "the golden runs carve");
    let error = CarverRules::new(
        &registry,
        packs,
        &[CarverRule {
            carver: "minecraft:no_such_carver".into(),
            scale: 1.0,
            factor: None,
        }],
        None,
    );
    assert!(error.is_err(), "an unknown carver is refused");
}
