//! Bags, and the dealer: a plan of swaps drawn first, targets drawn next, and bags worked
//! backwards from both, so that the planned swaps complete every target at once and no seat can
//! finish with one rival alone.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::Rng;
use serde_json::{Value, json};

/// Every kind a match may use, in the order the first `kinds` are taken.
pub(crate) const KINDS: [&str; 8] = [
    "ruby", "jade", "gold", "opal", "onyx", "pearl", "amber", "cobalt",
];
/// One colour per kind, for the screen.
pub(crate) const COLORS: [&str; 8] = [
    "#d64545", "#2f9e6e", "#d4a72c", "#8fa8c8", "#4a4a5a", "#e8e0d0", "#e08a2c", "#3a5fcd",
];
/// Tries before a round is voided.
pub(crate) const TRIES: u32 = 500;
/// Draws of the second cycle within one try, when four partners are planned.
const CYCLE_DRAWS: u32 = 50;
/// Draws of one seat's target kinds within one try.
const KIND_DRAWS: u32 = 50;

/// Units per kind. Zero counts are left out.
pub(crate) type Bag = BTreeMap<String, i64>;

pub(crate) fn total(bag: &Bag) -> i64 {
    bag.values().sum()
}

pub(crate) fn count(bag: &Bag, kind: &str) -> i64 {
    bag.get(kind).copied().unwrap_or(0)
}

pub(crate) fn add(bag: &mut Bag, kind: &str, n: i64) {
    let next = count(bag, kind) + n;
    if next == 0 {
        bag.remove(kind);
    } else {
        bag.insert(kind.to_string(), next);
    }
}

/// `a − b`, keeping only what is above zero.
pub(crate) fn excess(a: &Bag, b: &Bag) -> Bag {
    a.iter()
        .filter_map(|(k, &n)| {
            let left = n - count(b, k);
            (left > 0).then(|| (k.clone(), left))
        })
        .collect()
}

/// Whether `have` holds at least `want` of every kind.
pub(crate) fn covers(have: &Bag, want: &Bag) -> bool {
    want.iter().all(|(k, &n)| count(have, k) >= n)
}

/// Target units the bag lacks.
pub(crate) fn missing(bag: &Bag, target: &Bag) -> Bag {
    excess(target, bag)
}

/// Target units the bag holds.
pub(crate) fn filled(bag: &Bag, target: &Bag) -> i64 {
    target.iter().map(|(k, &n)| count(bag, k).min(n)).sum()
}

/// `{ "jade": 2 }` as "2 jade"; several kinds joined with " + ".
pub(crate) fn words(bag: &Bag) -> String {
    if bag.is_empty() {
        return "nothing".into();
    }
    bag.iter()
        .map(|(k, n)| format!("{n} {k}"))
        .collect::<Vec<_>>()
        .join(" + ")
}

pub(crate) fn bag_json(bag: &Bag) -> Value {
    json!(bag)
}

/// The shape of a deal, from the settings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DealShape {
    pub kinds: usize,
    pub target_kinds: usize,
    pub bag_units: i64,
    pub partners: usize,
    pub units_per_partner: i64,
}

impl DealShape {
    /// What every seat starts short by.
    pub fn missing(&self) -> i64 {
        self.partners as i64 * self.units_per_partner
    }

    pub fn kind_ids(&self) -> Vec<String> {
        KINDS[..self.kinds.min(KINDS.len())]
            .iter()
            .map(|k| k.to_string())
            .collect()
    }
}

/// One planned swap: seat `a` gives `a_gives` to seat `b`, which gives `b_gives` back.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Swap {
    pub a: usize,
    pub b: usize,
    pub a_gives: Bag,
    pub b_gives: Bag,
}

/// A round's deal: per seat (in the order given) its bag and target, and the plan.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Deal {
    pub bags: Vec<Bag>,
    pub targets: Vec<Bag>,
    pub plan: Vec<Swap>,
    /// The try that succeeded, from 0.
    pub tries: u32,
}

impl Deal {
    /// The committed value: `{ round, kinds, bags, targets, plan }`, seats by id.
    pub fn value(&self, round: u32, kinds: &[String], ids: &[String]) -> Value {
        let per_seat = |bags: &[Bag]| -> Value {
            ids.iter()
                .zip(bags)
                .map(|(id, bag)| (id.clone(), bag_json(bag)))
                .collect::<serde_json::Map<_, _>>()
                .into()
        };
        json!({
            "round": round, "kinds": kinds, "bags": per_seat(&self.bags),
            "targets": per_seat(&self.targets), "plan": plan_json(&self.plan, ids),
        })
    }
}

pub(crate) fn plan_json(plan: &[Swap], ids: &[String]) -> Value {
    plan.iter()
        .map(|s| json!({"a": ids[s.a], "b": ids[s.b], "a_gives": s.a_gives, "b_gives": s.b_gives}))
        .collect()
}

/// Deals for `ids`, drawing try `t` from `rng(t)`. `None` after [`TRIES`] failed tries.
pub(crate) fn deal(shape: &DealShape, ids: &[String], rng: impl Fn(u32) -> Rng) -> Option<Deal> {
    (0..TRIES).find_map(|t| {
        try_deal(shape, ids.len(), &mut rng(t)).map(|mut deal| {
            deal.tries = t;
            deal
        })
    })
}

/// The plan graph: a cycle through every seat in a random order, and for four partners a second
/// cycle sharing no edge with the first. Edges as `(i, j)` with `i < j`, and the first cycle's
/// order.
type Plan = (Vec<(usize, usize)>, Vec<usize>);

fn plan_graph(n: usize, partners: usize, rng: &mut Rng) -> Option<Plan> {
    let edge = |a: usize, b: usize| (a.min(b), a.max(b));
    let cycle = |order: &[usize]| -> Vec<(usize, usize)> {
        (0..order.len())
            .map(|i| edge(order[i], order[(i + 1) % order.len()]))
            .collect()
    };
    let mut order: Vec<usize> = (0..n).collect();
    rng.shuffle(&mut order);
    let first = cycle(&order);
    if partners < 4 {
        return Some((first, order));
    }
    let used: BTreeSet<(usize, usize)> = first.iter().copied().collect();
    let mut second_order = order.clone();
    for _ in 0..CYCLE_DRAWS {
        rng.shuffle(&mut second_order);
        let second = cycle(&second_order);
        let distinct: BTreeSet<_> = second.iter().copied().collect();
        if distinct.len() == n && second.iter().all(|e| !used.contains(e)) {
            return Some((first.into_iter().chain(second).collect(), order));
        }
    }
    None
}

/// Each seat's target kinds, drawn in the plan's cycle order. A draw sharing more than
/// `target_kinds − 2` kinds with a partner already drawn is drawn again, so every planned swap
/// can move units of a kind one side needs and the other does not.
fn draw_kinds(
    shape: &DealShape,
    kinds: &[String],
    order: &[usize],
    partners: &[BTreeSet<usize>],
    rng: &mut Rng,
) -> Option<Vec<BTreeSet<String>>> {
    let mut drawn: Vec<Option<BTreeSet<String>>> = vec![None; order.len()];
    let most_shared = shape.target_kinds.saturating_sub(2);
    for &seat in order {
        let mut found = None;
        for _ in 0..KIND_DRAWS {
            let mut pool = kinds.to_vec();
            rng.shuffle(&mut pool);
            let set: BTreeSet<String> = pool[..shape.target_kinds].iter().cloned().collect();
            let fits = partners[seat].iter().all(|&p| {
                drawn[p]
                    .as_ref()
                    .is_none_or(|other| set.intersection(other).count() <= most_shared)
            });
            if fits {
                found = Some(set);
                break;
            }
        }
        drawn[seat] = Some(found?);
    }
    drawn.into_iter().collect()
}

fn try_deal(shape: &DealShape, n: usize, rng: &mut Rng) -> Option<Deal> {
    let kinds = shape.kind_ids();
    let (edges, order) = plan_graph(n, shape.partners, rng)?;
    let mut partners = vec![BTreeSet::new(); n];
    for &(a, b) in &edges {
        partners[a].insert(b);
        partners[b].insert(a);
    }
    let sets = draw_kinds(shape, &kinds, &order, &partners, rng)?;
    let mut missing: Vec<Bag> = vec![Bag::new(); n];
    let mut spares: Vec<Bag> = vec![Bag::new(); n];
    let mut shuffled = edges.clone();
    rng.shuffle(&mut shuffled);
    let mut plan = Vec::new();
    for (a, b) in shuffled {
        let mut gives = [Bag::new(), Bag::new()];
        for (dir, (giver, taker)) in [(a, b), (b, a)].into_iter().enumerate() {
            // A unit at a time, of a kind the taker needs and the giver does not; kinds the
            // taker is not yet missing first, so its shortfall spreads over its target.
            for _ in 0..shape.units_per_partner {
                let open: Vec<&String> = sets[taker].difference(&sets[giver]).collect();
                let fresh: Vec<&String> = open
                    .iter()
                    .copied()
                    .filter(|k| count(&missing[taker], k) == 0)
                    .collect();
                let kind = *rng.pick(if fresh.is_empty() { &open } else { &fresh })?;
                add(&mut missing[taker], kind, 1);
                add(&mut spares[giver], kind, 1);
                add(&mut gives[dir], kind, 1);
            }
        }
        let [a_gives, b_gives] = gives;
        plan.push(Swap {
            a,
            b,
            a_gives,
            b_gives,
        });
    }
    // Targets worked backwards: each target kind is what the seat misses of it, plus one unit it
    // keeps, plus the bag's slack; a kind it misses none of takes slack first, so that every
    // target kind counts 2 or more.
    let slack = shape.bag_units - shape.target_kinds as i64 - shape.missing();
    let mut targets = Vec::with_capacity(n);
    for seat in 0..n {
        let mut target: Bag = sets[seat]
            .iter()
            .map(|k| (k.clone(), count(&missing[seat], k) + 1))
            .collect();
        let mut left = slack;
        for units in target.values_mut() {
            if *units < 2 {
                if left == 0 {
                    return None;
                }
                *units += 1;
                left -= 1;
            }
        }
        let keys: Vec<String> = target.keys().cloned().collect();
        for _ in 0..left {
            let k = rng.pick(&keys)?.clone();
            add(&mut target, &k, 1);
        }
        targets.push(target);
    }
    // No seat may finish with one rival alone.
    for (a, spare) in spares.iter().enumerate() {
        for (b, short) in missing.iter().enumerate() {
            if a != b && covers(spare, short) {
                return None;
            }
        }
    }
    let bags: Vec<Bag> = (0..n)
        .map(|i| {
            let mut bag = targets[i].clone();
            for (k, &m) in &missing[i] {
                add(&mut bag, k, -m);
            }
            for (k, &s) in &spares[i] {
                add(&mut bag, k, s);
            }
            bag
        })
        .collect();
    plan.sort_by_key(|s| (s.a, s.b));
    Some(Deal {
        bags,
        targets,
        plan,
        tries: 0,
    })
}

/// Units of every kind across all bags.
pub(crate) fn supply(bags: &[Bag]) -> Bag {
    let mut out = Bag::new();
    for bag in bags {
        for (k, &n) in bag {
            add(&mut out, k, n);
        }
    }
    out
}
