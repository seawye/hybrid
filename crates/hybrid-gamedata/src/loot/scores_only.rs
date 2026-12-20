//! Which named predicates read nothing but scores ([`LootTables::reads_only_scores`]): a test of
//! such a predicate needs neither the level nor the facts of the entities.

use super::{
    Cond, EntityTarget, Eval, IntProvider, IntRange, LootContext, LootRandom, LootTables,
    ScoreTarget,
};

/// A named predicate that is one `entity_scores` test of `this` whose bounds read no score of
/// `this` and no random ([`LootTables::score_checks`]): the bounds as they are now, so testing
/// many entities against it reads only their own scores.
#[derive(Debug)]
pub struct ScoreChecks(Box<[ScoreCheck]>);

/// One objective of [`ScoreChecks`] with its evaluated bounds (`min`, `max`).
type ScoreCheck = (Box<str>, Option<i32>, Option<i32>);

impl ScoreChecks {
    /// `entity_scores`: each objective in order has a score of `this` (`score`) within its
    /// bounds.
    pub fn test(&self, mut score: impl FnMut(&str) -> Option<i32>) -> bool {
        self.0.iter().all(|(objective, min, max)| {
            score(objective)
                .is_some_and(|v| min.is_none_or(|m| v >= m) && max.is_none_or(|m| v <= m))
        })
    }
}

/// How deep named predicates and providers are followed before the answer is "no".
const MAX_DEPTH: u32 = 16;

impl LootTables {
    /// Whether testing the named predicate reads only the context's scores of `this` and of
    /// fixed holders, constants and such predicates: no level, no entity facts, no random.
    pub fn reads_only_scores(&self, id: &str) -> bool {
        self.predicate_ids
            .get(id)
            .and_then(|&i| self.scores_only.get(usize::try_from(i).ok()?))
            .copied()
            .unwrap_or(false)
    }

    /// The named predicate as [`ScoreChecks`], with its bounds evaluated in `ctx` (which needs
    /// only the scores of fixed holders) the way a test of it evaluates them: `None` when it
    /// is not one such `entity_scores` test.
    pub fn score_checks(
        &self,
        game_data: Option<&crate::GameData>,
        id: &str,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
    ) -> Option<ScoreChecks> {
        let Cond::Scores(EntityTarget::This, scores) = self.named(id)? else {
            return None;
        };
        let fixed = |p: &IntProvider| self.int_fixed(p, 0);
        if !scores.iter().all(|(_, range)| match range {
            IntRange::Point(p) => fixed(p),
            IntRange::Line(min, max) => [min, max].into_iter().flatten().all(fixed),
        }) {
            return None;
        }
        let mut out = Vec::new();
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out: &mut out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty: false,
            failed: false,
        };
        // `IntRangePredicate.test`: `int` of each bound (0 on an arithmetic failure).
        let checks = scores
            .iter()
            .map(|(objective, range)| {
                let (min, max) = match range {
                    IntRange::Point(p) => {
                        let v = eval.int(game_data, p);
                        (Some(v), Some(v))
                    }
                    IntRange::Line(min, max) => (
                        min.as_ref().map(|p| eval.int(game_data, p)),
                        max.as_ref().map(|p| eval.int(game_data, p)),
                    ),
                };
                (objective.clone(), min, max)
            })
            .collect();
        Some(ScoreChecks(checks))
    }

    /// The UUID of a named predicate that is one `entity_properties` test of `this` with only
    /// `nbt` of `{UUID: [I; …]}` ([`crate::advancements::predicate::EntityPredicate::nbt_uuid_only`]):
    /// it holds exactly for the entity with this UUID.
    pub fn uuid_check(&self, id: &str) -> Option<u128> {
        match self.named(id)? {
            Cond::Entity(EntityTarget::This, _, Some(full))
            | Cond::EntityFull(EntityTarget::This, full) => full.nbt_uuid_only(),
            _ => None,
        }
    }

    /// The condition of a named predicate, references followed.
    fn named(&self, id: &str) -> Option<&Cond> {
        let mut cond = self
            .predicates
            .get(usize::try_from(*self.predicate_ids.get(id)?).ok()?)?;
        for _ in 0..MAX_DEPTH {
            let Cond::Ref(i) = cond else {
                break;
            };
            cond = self.predicates.get(usize::try_from(*i).ok()?)?;
        }
        Some(cond)
    }

    /// Whether a provider gives the same value for every `this`: constants, scores of fixed
    /// holders and arithmetic of them (no random, no condition).
    fn int_fixed(&self, p: &IntProvider, depth: u32) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        let deeper = depth.saturating_add(1);
        match p {
            IntProvider::Const(_) => true,
            IntProvider::Aggregate(_, all) => all.iter().all(|p| self.int_fixed(p, deeper)),
            IntProvider::Unary(_, p) => self.int_fixed(p, deeper),
            IntProvider::Binary(_, pair) => {
                self.int_fixed(&pair.0, deeper) && self.int_fixed(&pair.1, deeper)
            }
            IntProvider::Score(score) => {
                let (target, _, fallback) = &**score;
                matches!(target, ScoreTarget::Fixed(_)) && self.int_fixed(fallback, deeper)
            }
            IntProvider::Ref(i) => usize::try_from(*i)
                .ok()
                .and_then(|i| self.int_providers.get(i))
                .is_some_and(|p| self.int_fixed(p, deeper)),
            _ => false,
        }
    }

    /// [`LootTables::reads_only_scores`] of every named predicate, by index.
    pub(super) fn find_scores_only(&self) -> Box<[bool]> {
        self.predicates
            .iter()
            .map(|c| self.cond_scores_only(c, 0))
            .collect()
    }

    fn cond_scores_only(&self, cond: &Cond, depth: u32) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        let deeper = depth.saturating_add(1);
        match cond {
            Cond::Const(_) => true,
            Cond::Inverted(c) => self.cond_scores_only(c, deeper),
            Cond::AnyOf(all) | Cond::AllOf(all) => {
                all.iter().all(|c| self.cond_scores_only(c, deeper))
            }
            Cond::Ref(i) => usize::try_from(*i)
                .ok()
                .and_then(|i| self.predicates.get(i))
                .is_some_and(|c| self.cond_scores_only(c, deeper)),
            Cond::Scores(EntityTarget::This, scores) => scores
                .iter()
                .all(|(_, range)| self.range_scores_only(range, deeper)),
            Cond::IntValue(value, range) => {
                self.int_scores_only(value, deeper) && self.range_scores_only(range, deeper)
            }
            _ => false,
        }
    }

    fn range_scores_only(&self, range: &IntRange, depth: u32) -> bool {
        match range {
            IntRange::Point(p) => self.int_scores_only(p, depth),
            IntRange::Line(min, max) => [min, max]
                .into_iter()
                .flatten()
                .all(|p| self.int_scores_only(p, depth)),
        }
    }

    fn int_scores_only(&self, p: &IntProvider, depth: u32) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        let deeper = depth.saturating_add(1);
        match p {
            IntProvider::Const(_) => true,
            IntProvider::Aggregate(_, all) => all.iter().all(|p| self.int_scores_only(p, deeper)),
            IntProvider::Unary(_, p) => self.int_scores_only(p, deeper),
            IntProvider::Binary(_, pair) => {
                self.int_scores_only(&pair.0, deeper) && self.int_scores_only(&pair.1, deeper)
            }
            IntProvider::Score(score) => {
                let (target, _, fallback) = &**score;
                matches!(
                    target,
                    ScoreTarget::Fixed(_) | ScoreTarget::Entity(EntityTarget::This)
                ) && self.int_scores_only(fallback, deeper)
            }
            IntProvider::Conditional(c) => {
                let (cond, on_true, on_false) = &**c;
                self.cond_scores_only(cond, deeper)
                    && self.int_scores_only(on_true, deeper)
                    && self.int_scores_only(on_false, deeper)
            }
            IntProvider::Ref(i) => usize::try_from(*i)
                .ok()
                .and_then(|i| self.int_providers.get(i))
                .is_some_and(|p| self.int_scores_only(p, deeper)),
            _ => false,
        }
    }
}
