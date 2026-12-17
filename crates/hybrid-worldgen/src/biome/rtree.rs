//! `Climate.RTree`: the search tree over the climate regions of a parameter list.
//!
//! The tree is built exactly like Vanilla's (same sorts, same bucket sizes, same stable sort
//! order on ties) because the search result on ties depends on the leaf order.
//!
//! # Ties and the last-result cache
//!
//! `SubTree.search` keeps a candidate and only descends into children that are strictly closer
//! than it, replacing it only by strictly closer leaves. Node distances are lower bounds of their
//! leaves' distances, so the search always returns a leaf at the minimal distance, and:
//!
//! * without a candidate it returns the *first* minimal leaf in depth-first tree order (every
//!   subtree containing a minimal leaf is closer than any non-minimal candidate, so it is
//!   entered, and once a minimal leaf is found nothing replaces it);
//! * with a candidate that is itself at the minimal distance it returns the candidate.
//!
//! Vanilla passes the previous result of the same thread (`ThreadLocal lastResult`) as the
//! candidate, so on exact ties (common: neighbouring regions share their boundary values, and
//! a quantized climate lands on a boundary for about one in 10000 float values per axis) the
//! biome depends on the previous search. This port keeps the cache explicit
//! ([`super::climate::SearchCache`]) and owned by each caller, which reproduces Vanilla for the
//! same sequence of searches. Vanilla's own results differ from that only when its worker thread
//! searched the same tree for something else just before (another chunk), which is
//! scheduling-dependent and not reproducible in Vanilla either.

use hybrid_base::jcast;
use hybrid_base::jmath;

use super::climate::{Parameter, distance};

/// Number of dimensions of the parameter space (six climate values and the offset).
const DIMENSIONS: usize = 7;

/// The R-tree; nodes `0..leaf_count` are the leaves in value order, subtrees follow.
#[derive(Debug)]
pub(crate) struct RTree {
    /// Children of every subtree as a range into `child_list` (empty for leaves).
    children: Vec<(u32, u32)>,
    child_list: Vec<u32>,
    /// The parameter space of each `child_list` entry, so a node's children are contiguous.
    /// The only copy of the spaces: a leaf's is at its `leaf_slots` entry (a tree of one leaf
    /// has just that entry).
    child_spaces: Vec<[Parameter; DIMENSIONS]>,
    /// Per leaf: the index of its space in `child_spaces`.
    leaf_slots: Vec<u32>,
    leaf_count: usize,
    root: usize,
}

/// One search of [`RTree::search_lowest_ranks`]: the ranks it prefers equally close leaves
/// by and its best leaf so far as `(leaf, distance, rank)`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RankSearch<'a> {
    pub(crate) ranks: &'a [u32],
    pub(crate) best: (usize, i64, u32),
}

impl RankSearch<'_> {
    /// Whether node `node` at `distance` may hold a better leaf than the best so far.
    #[inline]
    fn improves(&self, node: usize, distance: i64) -> bool {
        distance < self.best.1 || (distance == self.best.1 && self.ranks[node] < self.best.2)
    }
}

/// The tree while it is built, with the space of every node.
struct Builder {
    spaces: Vec<[Parameter; DIMENSIONS]>,
    tree: RTree,
}

impl RTree {
    /// `RTree.create(values, childrenPerNode)` over the parameter spaces of the values.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    pub(crate) fn build(leaves: &[[Parameter; DIMENSIONS]], children_per_node: usize) -> Self {
        assert!(!leaves.is_empty(), "need at least one value");
        let mut builder = Builder {
            spaces: leaves.to_vec(),
            tree: Self {
                children: vec![(0, 0); leaves.len()],
                child_list: Vec::new(),
                child_spaces: Vec::new(),
                leaf_slots: vec![0; leaves.len()],
                leaf_count: leaves.len(),
                root: 0,
            },
        };
        builder.tree.root = builder.build_node((0..leaves.len()).collect(), children_per_node);
        let mut tree = builder.tree;
        if tree.is_leaf(tree.root) {
            tree.leaf_slots[tree.root] = tree.child_spaces.len() as u32;
            tree.child_spaces.push(leaves[tree.root]);
        }
        for (slot, &child) in tree.child_list.iter().enumerate() {
            if tree.is_leaf(child as usize) {
                tree.leaf_slots[child as usize] = slot as u32;
            }
        }
        // Grown by doubling while built; the overworld's trees are kept as long as the
        // generator lives (#313).
        tree.children.shrink_to_fit();
        tree.child_list.shrink_to_fit();
        tree.child_spaces.shrink_to_fit();
        tree
    }
}

impl Builder {
    /// `RTree.build(dimensions, children, childrenPerNode)`.
    fn build_node(&mut self, mut children: Vec<usize>, children_per_node: usize) -> usize {
        if children.len() == 1 {
            return children[0];
        }
        if children.len() <= children_per_node {
            children.sort_by_key(|&c| {
                self.spaces[c]
                    .iter()
                    .fold(0i64, |sum, p| sum.wrapping_add(p.center().wrapping_abs()))
            });
            return self.push_subtree(&children);
        }
        let mut min_cost = i64::MAX;
        let mut min_dimension = 0;
        let mut min_buckets: Vec<Vec<usize>> = Vec::new();
        for d in 0..DIMENSIONS {
            // Each sort starts from the previous order, as Vanilla sorts the same list in place.
            children.sort_by(|&a, &b| compare_spaces(&self.spaces[a], &self.spaces[b], d, false));
            let buckets = bucketize(&children, children_per_node);
            let total_cost = buckets.iter().fold(0i64, |sum, b| {
                sum.wrapping_add(cost(&self.union_space(b.iter().copied())))
            });
            if min_cost > total_cost {
                min_cost = total_cost;
                min_dimension = d;
                min_buckets = buckets;
            }
        }
        let mut buckets: Vec<(Vec<usize>, [Parameter; DIMENSIONS])> = min_buckets
            .into_iter()
            .map(|b| {
                let space = self.union_space(b.iter().copied());
                (b, space)
            })
            .collect();
        // `sort(minBuckets, dimensions, minDimension, true)`.
        buckets.sort_by(|a, b| compare_spaces(&a.1, &b.1, min_dimension, true));
        let nodes: Vec<usize> = buckets
            .into_iter()
            .map(|(b, _)| self.build_node(b, children_per_node))
            .collect();
        self.push_subtree(&nodes)
    }

    /// `buildParameterSpace(children)`: the union of the children's spaces.
    #[allow(
        clippy::expect_used,
        reason = "a sub-tree is built from at least one child"
    )]
    fn union_space(&self, nodes: impl Iterator<Item = usize>) -> [Parameter; DIMENSIONS] {
        let mut space: Option<[Parameter; DIMENSIONS]> = None;
        for n in nodes {
            let s = &self.spaces[n];
            space = Some(match space {
                None => *s,
                Some(acc) => std::array::from_fn(|d| s[d].union(&acc[d])),
            });
        }
        space.expect("SubTree needs at least one child")
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "Vanilla's (float)/(double)/(byte) casts of small counters and indices, bit for bit"
    )]
    fn push_subtree(&mut self, children: &[usize]) -> usize {
        let space = self.union_space(children.iter().copied());
        let start = self.tree.child_list.len() as u32;
        self.tree
            .child_list
            .extend(children.iter().map(|&c| c as u32));
        let spaces: Vec<_> = children.iter().map(|&c| self.spaces[c]).collect();
        self.tree.child_spaces.extend(spaces);
        self.spaces.push(space);
        self.tree.children.push((start, children.len() as u32));
        self.spaces.len() - 1
    }
}

impl RTree {
    #[inline]
    fn is_leaf(&self, node: usize) -> bool {
        node < self.leaf_count
    }

    /// The parameter space of leaf `leaf` (a value index).
    #[inline]
    pub(crate) fn leaf_space(&self, leaf: usize) -> &[Parameter; DIMENSIONS] {
        &self.child_spaces[self.leaf_slots[leaf] as usize]
    }

    /// Per leaf: its position in depth-first tree order, the order in which [`Self::search`]
    /// prefers equally close leaves (see the module documentation).
    pub(crate) fn depth_first_ranks(&self) -> Vec<u32> {
        let mut ranks = vec![0; self.leaf_count];
        let mut next = 0;
        let mut stack = vec![self.root];
        while let Some(node) = stack.pop() {
            if self.is_leaf(node) {
                ranks[node] = next;
                next += 1;
            } else {
                let (start, len) = self.children[node];
                let children = &self.child_list[start as usize..(start + len) as usize];
                stack.extend(children.iter().rev().map(|&c| c as usize));
            }
        }
        ranks
    }

    /// [`Self::depth_first_ranks`] (indexed by leaf) extended to every node: a subtree's entry
    /// is the lowest rank of its leaves.
    pub(crate) fn node_ranks(&self, leaf_ranks: &[u32]) -> Vec<u32> {
        let mut ranks = leaf_ranks.to_vec();
        ranks.resize(self.children.len(), u32::MAX);
        // A subtree is pushed after its children, so they come first.
        for node in self.leaf_count..self.children.len() {
            let (start, len) = self.children[node];
            ranks[node] = self.child_list[start as usize..(start + len) as usize]
                .iter()
                .map(|&c| ranks[c as usize])
                .min()
                .unwrap_or(u32::MAX);
        }
        ranks
    }

    /// The distance of leaf `leaf` to `target`.
    #[inline]
    pub(crate) fn leaf_distance(&self, leaf: usize, target: &[i64; DIMENSIONS]) -> i64 {
        distance(self.leaf_space(leaf), target)
    }

    /// For each search: the leaf closest to `target`, of equally close leaves the one with the
    /// lowest rank (`ranks` is [`Self::node_ranks`]: per node, the lowest rank of its leaves),
    /// with its distance and rank. The ranks of a search are distinct, so its answer is unique,
    /// and the leaf a search starts with (`best`: any leaf with its distance and rank, best
    /// one close to the answer) only narrows it down: subtrees that cannot hold a closer leaf,
    /// or an equally close one of lower rank, are skipped. Searches with different ranks over
    /// the same leaves share the distances.
    pub(crate) fn search_lowest_ranks(
        &self,
        target: &[i64; DIMENSIONS],
        searches: &mut [RankSearch<'_>],
    ) {
        if self.is_leaf(self.root) {
            let distance = distance(self.leaf_space(self.root), target);
            for search in searches {
                search.best = (self.root, distance, search.ranks[self.root]);
            }
            return;
        }
        self.search_lowest_ranks_in(self.root, target, searches);
    }

    fn search_lowest_ranks_in(
        &self,
        node: usize,
        target: &[i64; DIMENSIONS],
        searches: &mut [RankSearch<'_>],
    ) {
        let (start, len) = self.children[node];
        let range = start as usize..(start + len) as usize;
        for (&child, space) in self.child_list[range.clone()]
            .iter()
            .zip(&self.child_spaces[range])
        {
            let child = child as usize;
            let child_distance = distance(space, target);
            if !searches.iter().any(|s| s.improves(child, child_distance)) {
                continue;
            }
            if self.is_leaf(child) {
                for search in searches.iter_mut() {
                    if search.improves(child, child_distance) {
                        search.best = (child, child_distance, search.ranks[child]);
                    }
                }
            } else {
                self.search_lowest_ranks_in(child, target, searches);
            }
        }
    }

    /// `RTree.search(target)` with the previous result as candidate; returns the value index.
    #[inline]
    pub(crate) fn search(&self, target: &[i64; DIMENSIONS], candidate: Option<usize>) -> usize {
        let candidate = candidate.filter(|&c| self.is_leaf(c));
        if self.is_leaf(self.root) {
            return self.root;
        }
        // Vanilla throws (NullPointerException) if no leaf is closer than `Long.MAX_VALUE`, which
        // needs absurd targets; fall back to the first value.
        let candidate = candidate.map(|c| (c, distance(self.leaf_space(c), target)));
        self.search_subtree(self.root, target, candidate)
            .map_or(0, |(leaf, _)| leaf)
    }

    /// `SubTree.search(target, candidate, Node::distance)`; leaves come with their distance
    /// to `target` (computed once instead of at every level).
    fn search_subtree(
        &self,
        node: usize,
        target: &[i64; DIMENSIONS],
        candidate: Option<(usize, i64)>,
    ) -> Option<(usize, i64)> {
        let mut min_distance = candidate.map_or(i64::MAX, |(_, d)| d);
        let mut closest = candidate;
        let (start, len) = self.children[node];
        let range = start as usize..(start + len) as usize;
        for (&child, space) in self.child_list[range.clone()]
            .iter()
            .zip(&self.child_spaces[range])
        {
            let child = child as usize;
            let child_distance = distance(space, target);
            if min_distance > child_distance {
                let (leaf, leaf_distance) = if self.is_leaf(child) {
                    (child, child_distance)
                } else {
                    let Some(found) = self.search_subtree(child, target, closest) else {
                        continue;
                    };
                    found
                };
                if min_distance > leaf_distance {
                    min_distance = leaf_distance;
                    closest = Some((leaf, leaf_distance));
                }
            }
        }
        closest
    }
}

/// `RTree.comparator(dimension, absolute)` chained over all dimensions starting at `dimension`.
fn compare_spaces(
    a: &[Parameter; DIMENSIONS],
    b: &[Parameter; DIMENSIONS],
    dimension: usize,
    absolute: bool,
) -> std::cmp::Ordering {
    let key = |p: &Parameter| {
        let c = p.center();
        if absolute { c.wrapping_abs() } else { c }
    };
    for k in 0..DIMENSIONS {
        let d = (dimension + k) % DIMENSIONS;
        let ord = key(&a[d]).cmp(&key(&b[d]));
        if ord.is_ne() {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

/// `RTree.bucketize(nodes, childrenPerNode)`.
#[allow(
    clippy::cast_precision_loss,
    reason = "Vanilla's (float)/(double)/(byte) casts of small counters and indices, bit for bit"
)]
fn bucketize(nodes: &[usize], children_per_node: usize) -> Vec<Vec<usize>> {
    let per_node = children_per_node as f64;
    let exponent = (jmath::log(nodes.len() as f64 - 0.01) / jmath::log(per_node)).floor();
    let expected = jcast::d2i(jmath::pow(per_node, exponent));
    let expected = jcast::index(expected.max(1));
    nodes.chunks(expected).map(<[usize]>::to_vec).collect()
}

/// `RTree.cost(parameterSpace)`.
fn cost(space: &[Parameter; DIMENSIONS]) -> i64 {
    space.iter().fold(0i64, |sum, p| {
        sum.wrapping_add(p.max.wrapping_sub(p.min).wrapping_abs())
    })
}
