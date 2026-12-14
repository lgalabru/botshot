//! The ingredient (`docs/games/secret-ingredient.md`, section 2): the published family, one draw
//! from it, and the path it makes: ten feeds and the fair value's return at every step.
//!
//! The dataset, the validation slices and the service path all come from [`Path`], so a model
//! is trained, tasted and served on one process; only the service path ever carries the twist.

use botshot_kit::Rng;
use serde_json::{Value, json};

/// Feeds on the card, `A` to `J`.
pub const FEEDS: usize = 10;
/// The fair value's return scale per step, as a fraction.
pub const SIGMA: f64 = 0.001;
/// The longest lag a structure reads.
pub const MAX_LAG: usize = 4;

/// The cover names a feed may be given.
pub const NAMES: [&str; 24] = [
    "Freight orders",
    "Port congestion",
    "Search interest",
    "Card spending",
    "Truck tolls",
    "Power demand",
    "Rain index",
    "Job postings",
    "App installs",
    "Air cargo",
    "Steel quotes",
    "Rent listings",
    "Box office",
    "Chip lead times",
    "Grain barges",
    "Hotel bookings",
    "Ad auctions",
    "Copper scrap",
    "Diesel queues",
    "Courier volume",
    "Crop reports",
    "Shelf gaps",
    "Ferry bookings",
    "Pager traffic",
];

/// The letter a feed is shown under.
pub fn letter(feed: usize) -> char {
    (b'A' + feed as u8) as char
}

// The family's ranges (section 2), tuned with the sweep. At the page's first ranges the
// house's models lost to costs on every seed; the edges are two and a half times those, the
// nonlinear ones more so (so a network beats a line where they are drawn), the fade less (a
// fade carries from one ingredient to the next, so last year's recipe would keep an edge), and
// the regime's momentum below one, so a run never feeds itself.
const PHI: (f64, f64) = (0.80, 0.98);
const LEAD_A: (f64, f64) = (0.30, 0.50);
const PAIR_THETA: (f64, f64) = (0.6, 1.2);
const PAIR_B: (f64, f64) = (0.70, 1.05);
const REGIME_STAY: (f64, f64) = (150.0, 400.0);
const REGIME_C: (f64, f64) = (0.50, 0.80);
const FADE_K: (f64, f64) = (1.8, 2.5);
const FADE_D: (f64, f64) = (0.45, 0.75);
const STORM_M: (f64, f64) = (1.0, 2.0);
const DECOY_RHO: f64 = 0.6;
const TWIST_AT: (f64, f64) = (0.30, 0.55);
/// After a `flip` the lead runs reversed at this share of its strength, and after a `move` the
/// old feed keeps this share beside the new lead at full strength. At full reversal and a
/// clean move a model that did not adapt lost its whole edge and more, and every kitchen lost
/// money in a quarter of the demo matches.
const FLIP_KEEP: f64 = 0.6;
const MOVE_KEEP: f64 = 0.3;

/// One structure of the draw, with its hidden parameters.
#[derive(Debug, Clone, PartialEq)]
pub enum Structure {
    /// `μ += ± s a f_i(t − L)`.
    Lead {
        feed: usize,
        lag: usize,
        sign: f64,
        a: f64,
    },
    /// `μ += s b sign(f_i(t − 1))` while `|f_j(t − 1)| > θ`.
    Pair {
        feed: usize,
        gate: usize,
        theta: f64,
        b: f64,
    },
    /// A hidden state the feed shows noisily: momentum in one state, reversal in the other.
    Regime { feed: usize, switch: f64, c: f64 },
    /// Big moves give some back.
    Fade { k: f64, d: f64 },
    /// No edge, but more noise while the feed is high.
    Storm { feed: usize, m: f64 },
}

impl Structure {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Lead { .. } => "lead",
            Self::Pair { .. } => "pair",
            Self::Regime { .. } => "regime",
            Self::Fade { .. } => "fade",
            Self::Storm { .. } => "storm",
        }
    }

    /// The feeds the structure reads.
    pub fn feeds(&self) -> Vec<usize> {
        match *self {
            Self::Lead { feed, .. } | Self::Regime { feed, .. } | Self::Storm { feed, .. } => {
                vec![feed]
            }
            Self::Pair { feed, gate, .. } => vec![feed, gate],
            Self::Fade { .. } => Vec::new(),
        }
    }

    /// How much edge it carries, to pick the strongest for a `vanish`.
    fn strength(&self) -> f64 {
        match *self {
            Self::Lead { a, .. } => a,
            Self::Pair { b, .. } => b,
            Self::Regime { c, .. } => c,
            Self::Fade { d, .. } => d,
            Self::Storm { .. } => 0.0,
        }
    }

    pub fn to_json(&self) -> Value {
        match *self {
            Self::Lead { feed, lag, sign, a } => {
                json!({"kind": "lead", "feed": letter(feed).to_string(),
                "lag": lag, "sign": sign, "a": round4(a)})
            }
            Self::Pair {
                feed,
                gate,
                theta,
                b,
            } => json!({"kind": "pair", "feed": letter(feed).to_string(),
                "gate": letter(gate).to_string(), "theta": round4(theta), "b": round4(b)}),
            Self::Regime { feed, switch, c } => json!({"kind": "regime",
                "feed": letter(feed).to_string(), "switch": round6(switch), "c": round4(c)}),
            Self::Fade { k, d } => json!({"kind": "fade", "k": round4(k), "d": round4(d)}),
            Self::Storm { feed, m } => {
                json!({"kind": "storm", "feed": letter(feed).to_string(), "m": round4(m)})
            }
        }
    }
}

/// What changes partway through service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TwistKind {
    /// The lead's sign reverses.
    Flip,
    /// The lead moves to an unused feed, same lag.
    Move,
    /// The strongest other structure stops and a second lead starts on an unused feed.
    Vanish,
}

impl TwistKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flip => "flip",
            Self::Move => "move",
            Self::Vanish => "vanish",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Twist {
    pub kind: TwistKind,
    /// The service step it takes effect at, from 1.
    pub step: u64,
    /// For `move`, the lead's new feed; for `vanish`, the new lead.
    pub lead: Option<Structure>,
    /// For `vanish`, the index of the structure that stops.
    pub stops: Option<usize>,
}

impl Twist {
    pub fn to_json(&self) -> Value {
        json!({"kind": self.kind.as_str(), "step": self.step,
               "lead": self.lead.as_ref().map(Structure::to_json), "stops": self.stops})
    }
}

/// One draw from the family.
#[derive(Debug, Clone, PartialEq)]
pub struct Ingredient {
    pub phi: [f64; FEEDS],
    /// Index into [`NAMES`] per feed.
    pub names: [usize; FEEDS],
    pub structures: Vec<Structure>,
    /// `(decoy, source)`: the decoy is the source plus noise, correlation 0.6.
    pub decoys: Vec<(usize, usize)>,
    pub twist: Option<Twist>,
    pub signal: f64,
}

/// Normal draws for the generator.
pub(crate) fn normal(rng: &mut Rng) -> f64 {
    let u = rng.uniform().max(1e-300);
    let v = rng.uniform();
    (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
}

impl Ingredient {
    /// Draws an ingredient: `count` structures (one `lead`, the others distinct kinds from the
    /// rest), two decoys, and a twist at a step of a service of `service_steps` when `twist`.
    pub fn draw(rng: &mut Rng, count: usize, signal: f64, twist: bool, service_steps: u64) -> Self {
        let count = count.clamp(1, 4);
        let mut phi = [0.0; FEEDS];
        for p in &mut phi {
            *p = rng.range(PHI.0, PHI.1);
        }
        let mut pool: Vec<usize> = (0..NAMES.len()).collect();
        rng.shuffle(&mut pool);
        let names: [usize; FEEDS] = std::array::from_fn(|i| pool[i]);
        let mut free: Vec<usize> = (0..FEEDS).collect();
        rng.shuffle(&mut free);
        let take = |free: &mut Vec<usize>| free.pop().expect("ten feeds are enough");
        let lead = |rng: &mut Rng, feed: usize| Structure::Lead {
            feed,
            lag: 1 + rng.below(MAX_LAG as u64) as usize,
            sign: if rng.chance(0.5) { 1.0 } else { -1.0 },
            a: rng.range(LEAD_A.0, LEAD_A.1),
        };
        let mut structures = vec![lead(rng, take(&mut free))];
        let mut kinds = vec!["pair", "regime", "fade", "storm"];
        rng.shuffle(&mut kinds);
        for kind in kinds.into_iter().take(count - 1) {
            structures.push(match kind {
                "pair" => Structure::Pair {
                    feed: take(&mut free),
                    gate: take(&mut free),
                    theta: rng.range(PAIR_THETA.0, PAIR_THETA.1),
                    b: rng.range(PAIR_B.0, PAIR_B.1),
                },
                "regime" => Structure::Regime {
                    feed: take(&mut free),
                    switch: 1.0 / rng.range(REGIME_STAY.0, REGIME_STAY.1),
                    c: rng.range(REGIME_C.0, REGIME_C.1),
                },
                "fade" => Structure::Fade {
                    k: rng.range(FADE_K.0, FADE_K.1),
                    d: rng.range(FADE_D.0, FADE_D.1),
                },
                _ => Structure::Storm {
                    feed: take(&mut free),
                    m: rng.range(STORM_M.0, STORM_M.1),
                },
            });
        }
        let used: Vec<usize> = structures.iter().flat_map(Structure::feeds).collect();
        let decoys = (0..2)
            .map(|_| {
                let source = *rng.pick(&used).expect("the lead uses a feed");
                (take(&mut free), source)
            })
            .collect();
        let twist = twist.then(|| {
            let step =
                ((rng.range(TWIST_AT.0, TWIST_AT.1) * service_steps as f64).round() as u64).max(1);
            let strongest = structures
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, s)| s.strength() > 0.0)
                .max_by(|a, b| a.1.strength().total_cmp(&b.1.strength()))
                .map(|(i, _)| i);
            let mut kinds = vec![TwistKind::Flip, TwistKind::Move];
            if strongest.is_some() {
                kinds.push(TwistKind::Vanish);
            }
            let kind = *rng.pick(&kinds).expect("two kinds at least");
            match kind {
                TwistKind::Flip => Twist {
                    kind,
                    step,
                    lead: None,
                    stops: None,
                },
                TwistKind::Move => {
                    let Structure::Lead { lag, sign, a, .. } = structures[0] else {
                        unreachable!("the first structure is the lead")
                    };
                    Twist {
                        kind,
                        step,
                        lead: Some(Structure::Lead {
                            feed: take(&mut free),
                            lag,
                            sign,
                            a,
                        }),
                        stops: None,
                    }
                }
                TwistKind::Vanish => Twist {
                    kind,
                    step,
                    lead: Some(lead(rng, take(&mut free))),
                    stops: strongest,
                },
            }
        });
        Self {
            phi,
            names,
            structures,
            decoys,
            twist,
            signal,
        }
    }

    /// The card's feed list.
    pub fn feed_names(&self) -> Vec<(String, String)> {
        (0..FEEDS)
            .map(|i| (letter(i).to_string(), NAMES[self.names[i]].to_string()))
            .collect()
    }

    /// What was drawn, as the commitment and the opening hold it.
    pub fn to_json(&self) -> Value {
        json!({
            "phi": self.phi.iter().map(|p| round4(*p)).collect::<Vec<_>>(),
            "structures": self.structures.iter().map(Structure::to_json).collect::<Vec<_>>(),
            "decoys": self.decoys.iter().map(|(d, s)| json!({"feed": letter(*d).to_string(),
                "source": letter(*s).to_string()})).collect::<Vec<_>>(),
            "signal": self.signal,
        })
    }

    /// One plain sentence for the opening: "A lead on Freight orders at lag 2 and a regime on …".
    pub fn sentence(&self) -> String {
        let name = |feed: usize| NAMES[self.names[feed]];
        let parts: Vec<String> = self
            .structures
            .iter()
            .map(|s| match *s {
                Structure::Lead { feed, lag, .. } => {
                    format!("a lead on {} at lag {lag}", name(feed))
                }
                Structure::Pair { feed, gate, .. } => {
                    format!("a pair, {} gated by {}", name(feed), name(gate))
                }
                Structure::Regime { feed, .. } => format!("a regime on {}", name(feed)),
                Structure::Fade { .. } => "a fade".to_string(),
                Structure::Storm { feed, .. } => format!("a storm on {}", name(feed)),
            })
            .collect();
        let mut text = match parts.len() {
            1 => parts[0].clone(),
            n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
        };
        if let Some(first) = text.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        match &self.twist {
            None => format!("{text}."),
            Some(twist) => {
                let what = match twist.kind {
                    TwistKind::Flip => "the lead flipped".to_string(),
                    TwistKind::Move => match &twist.lead {
                        Some(Structure::Lead { feed, .. }) => {
                            format!("the lead moved to {}", name(*feed))
                        }
                        _ => "the lead moved".to_string(),
                    },
                    TwistKind::Vanish => match &twist.lead {
                        Some(Structure::Lead { feed, .. }) => format!(
                            "the {} stopped and a new lead began on {}",
                            twist
                                .stops
                                .map_or("structure", |i| self.structures[i].kind()),
                            name(*feed)
                        ),
                        _ => "a structure stopped".to_string(),
                    },
                };
                format!("{text}; {what} at step {}.", twist.step)
            }
        }
    }
}

/// One step of a path: the feeds at the step and the fair value's return into it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub feeds: [f64; FEEDS],
    /// `r_t`, a fraction.
    pub ret: f64,
}

/// The ingredient's process, one step at a time. A path with `twist_from` set applies the
/// twist from that step on (counting the path's own steps from 1); the dataset and validation
/// never set it.
pub struct Path<'a> {
    ingredient: &'a Ingredient,
    rng: Rng,
    /// Feed values, newest first: `history[0]` is `f(t − 1)` while step `t` is drawn.
    history: Vec<[f64; FEEDS]>,
    regime: Vec<bool>,
    last_ret: f64,
    step: u64,
    twist_from: Option<u64>,
}

impl<'a> Path<'a> {
    pub fn new(ingredient: &'a Ingredient, mut rng: Rng, twist_from: Option<u64>) -> Self {
        let regime: Vec<bool> = ingredient
            .structures
            .iter()
            .map(|_| rng.chance(0.5))
            .collect();
        let mut path = Self {
            ingredient,
            rng,
            history: Vec::new(),
            regime,
            last_ret: 0.0,
            step: 0,
            twist_from,
        };
        // Feeds start from their stationary spread, with history filled the same way.
        let mut start = [0.0; FEEDS];
        for f in &mut start {
            *f = normal(&mut path.rng);
        }
        path.history.push(start);
        for _ in 0..MAX_LAG {
            let next = path.feeds_after(&path.history[0].clone());
            path.history.insert(0, next);
        }
        path.history.truncate(MAX_LAG);
        path
    }

    fn twisted(&self) -> bool {
        self.twist_from.is_some_and(|from| self.step >= from)
    }

    /// The structures in force at this step.
    fn active(&self) -> Vec<(usize, Structure)> {
        let mut out: Vec<(usize, Structure)> = self
            .ingredient
            .structures
            .iter()
            .cloned()
            .enumerate()
            .collect();
        if let (true, Some(twist)) = (self.twisted(), &self.ingredient.twist) {
            match twist.kind {
                TwistKind::Flip => {
                    if let Structure::Lead { sign, a, .. } = &mut out[0].1 {
                        *sign = -*sign;
                        *a *= FLIP_KEEP;
                    }
                }
                TwistKind::Move => {
                    if let Some(lead) = &twist.lead {
                        if let Structure::Lead { a, .. } = &mut out[0].1 {
                            *a *= MOVE_KEEP;
                        }
                        out.push((usize::MAX, lead.clone()));
                    }
                }
                TwistKind::Vanish => {
                    if let Some(stop) = twist.stops {
                        out.retain(|(i, _)| *i != stop);
                    }
                    if let Some(lead) = &twist.lead {
                        out.push((usize::MAX, lead.clone()));
                    }
                }
            }
        }
        out
    }

    /// The feeds one step after `last`.
    fn feeds_after(&mut self, last: &[f64; FEEDS]) -> [f64; FEEDS] {
        let ing = self.ingredient;
        let mut next = [0.0; FEEDS];
        for (i, value) in next.iter_mut().enumerate() {
            let phi = ing.phi[i];
            *value = phi * last[i] + (1.0 - phi * phi).sqrt() * normal(&mut self.rng);
        }
        for (k, s) in ing.structures.iter().enumerate() {
            if let Structure::Regime { feed, switch, .. } = *s {
                if self.rng.chance(switch) {
                    self.regime[k] = !self.regime[k];
                }
                let z = if self.regime[k] { 1.0 } else { -1.0 };
                next[feed] = 0.7 * z + 0.7 * normal(&mut self.rng);
            }
        }
        for &(decoy, source) in &ing.decoys {
            next[decoy] = DECOY_RHO * next[source]
                + (1.0 - DECOY_RHO * DECOY_RHO).sqrt() * normal(&mut self.rng);
        }
        next
    }

    /// The next step: its return, from values up to the step before, then its feeds.
    pub fn next_tick(&mut self) -> Tick {
        self.step += 1;
        let s = self.ingredient.signal;
        let last_z = |path: &Self, k: usize| if path.regime[k] { 1.0 } else { -1.0 };
        let r_prev = self.last_ret / SIGMA;
        let mut mu = 0.0;
        let mut v = 1.0;
        for (k, structure) in self.active() {
            match structure {
                Structure::Lead { feed, lag, sign, a } => {
                    mu += sign * s * a * self.history[lag - 1][feed];
                }
                Structure::Pair {
                    feed,
                    gate,
                    theta,
                    b,
                } => {
                    let f = self.history[0][feed];
                    if self.history[0][gate].abs() > theta && f != 0.0 {
                        mu += s * b * f.signum();
                    }
                }
                Structure::Regime { c, .. } => {
                    mu += s * c * last_z(self, k) * r_prev.clamp(-2.0, 2.0);
                }
                Structure::Fade { k: big, d } => {
                    if r_prev.abs() > big {
                        mu -= s * d * r_prev.clamp(-4.0, 4.0);
                    }
                }
                Structure::Storm { feed, m } => {
                    if self.history[0][feed] > 1.0 {
                        v = 1.0 + m;
                    }
                }
            }
        }
        let eps = normal(&mut self.rng).clamp(-4.0, 4.0);
        let ret = SIGMA * (mu + v * eps);
        self.last_ret = ret;
        let last = self.history[0];
        let feeds = self.feeds_after(&last);
        self.history.insert(0, feeds);
        self.history.truncate(MAX_LAG);
        Tick { feeds, ret }
    }
}

fn round4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ingredient(structures: Vec<Structure>) -> Ingredient {
        Ingredient {
            phi: [0.9; FEEDS],
            names: std::array::from_fn(|i| i),
            structures,
            decoys: Vec::new(),
            twist: None,
            signal: 1.0,
        }
    }

    /// The slope of `r_t / σ` on the weight `pick` gives, over the steps where it gives one.
    fn mean_where(
        ing: &Ingredient,
        twist_from: Option<u64>,
        pick: impl Fn(&Path, &Tick) -> Option<f64>,
    ) -> f64 {
        let mut path = Path::new(ing, Rng::new(7, "t"), twist_from);
        let (mut sum, mut n) = (0.0, 0.0);
        for _ in 0..60_000 {
            let before = Path {
                ingredient: path.ingredient,
                rng: path.rng.clone(),
                history: path.history.clone(),
                regime: path.regime.clone(),
                last_ret: path.last_ret,
                step: path.step,
                twist_from: path.twist_from,
            };
            let tick = path.next_tick();
            if let Some(w) = pick(&before, &tick) {
                sum += w * tick.ret / SIGMA;
                n += w * w;
            }
        }
        sum / n
    }

    #[test]
    fn a_lead_pays_its_feed_at_its_lag() {
        let lead = Structure::Lead {
            feed: 2,
            lag: 2,
            sign: -1.0,
            a: 0.2,
        };
        let ing = ingredient(vec![lead]);
        // E[r/σ · f(t−2)] = −a E[f²] = −0.2.
        let slope = mean_where(&ing, None, |p, _| Some(p.history[1][2]));
        assert!((slope + 0.2).abs() < 0.03, "{slope}");
        // A flip from step 1 reverses it, at FLIP_KEEP of its strength.
        let mut flipped = ing.clone();
        flipped.twist = Some(Twist {
            kind: TwistKind::Flip,
            step: 1,
            lead: None,
            stops: None,
        });
        let slope = mean_where(&flipped, Some(1), |p, _| Some(p.history[1][2]));
        assert!((slope - 0.2 * FLIP_KEEP).abs() < 0.03, "{slope}");
    }

    #[test]
    fn a_pair_pays_only_while_its_gate_is_open() {
        let ing = ingredient(vec![Structure::Pair {
            feed: 0,
            gate: 1,
            theta: 1.0,
            b: 0.3,
        }]);
        let open = mean_where(&ing, None, |p, _| {
            (p.history[0][1].abs() > 1.0).then(|| p.history[0][0].signum())
        });
        let shut = mean_where(&ing, None, |p, _| {
            (p.history[0][1].abs() <= 1.0).then(|| p.history[0][0].signum())
        });
        assert!((open - 0.3).abs() < 0.05, "{open}");
        assert!(shut.abs() < 0.03, "{shut}");
    }

    #[test]
    fn a_regime_is_momentum_in_one_state_and_reversal_in_the_other() {
        let ing = ingredient(vec![Structure::Regime {
            feed: 4,
            switch: 1.0 / 200.0,
            c: 0.3,
        }]);
        let up = mean_where(&ing, None, |p, _| {
            p.regime[0].then(|| (p.last_ret / SIGMA).clamp(-2.0, 2.0))
        });
        let down = mean_where(&ing, None, |p, _| {
            (!p.regime[0]).then(|| (p.last_ret / SIGMA).clamp(-2.0, 2.0))
        });
        assert!(up > 0.15 && down < -0.15, "{up} {down}");
        // The feed shows the state through noise.
        let mut path = Path::new(&ing, Rng::new(3, "f"), None);
        let (mut agree, mut n) = (0.0, 0.0);
        for _ in 0..20_000 {
            let z = path.regime[0];
            let tick = path.next_tick();
            if path.regime[0] == z {
                agree += f64::from(u8::from((tick.feeds[4] > 0.0) == z));
                n += 1.0;
            }
        }
        assert!(agree / n > 0.8, "{}", agree / n);
    }

    #[test]
    fn a_fade_gives_back_big_moves_and_a_storm_only_widens() {
        let ing = ingredient(vec![Structure::Fade { k: 2.0, d: 0.4 }]);
        let big = mean_where(&ing, None, |p, _| {
            let r = p.last_ret / SIGMA;
            (r.abs() > 2.0).then(|| r.clamp(-4.0, 4.0))
        });
        assert!((big + 0.4).abs() < 0.08, "{big}");

        let ing = ingredient(vec![Structure::Storm { feed: 3, m: 1.5 }]);
        let mut path = Path::new(&ing, Rng::new(5, "s"), None);
        let (mut hot, mut cold) = ((0.0, 0.0), (0.0, 0.0));
        for _ in 0..40_000 {
            let high = path.history[0][3] > 1.0;
            let r = path.next_tick().ret / SIGMA;
            let bucket = if high { &mut hot } else { &mut cold };
            bucket.0 += r * r;
            bucket.1 += 1.0;
        }
        let (hot, cold) = ((hot.0 / hot.1).sqrt(), (cold.0 / cold.1).sqrt());
        assert!((hot / cold - 2.5).abs() < 0.25, "{hot} {cold}");
    }

    #[test]
    fn a_move_and_a_vanish_change_what_pays() {
        let lead = Structure::Lead {
            feed: 0,
            lag: 1,
            sign: 1.0,
            a: 0.2,
        };
        let new_lead = Structure::Lead {
            feed: 5,
            lag: 1,
            sign: 1.0,
            a: 0.2,
        };
        let mut ing = ingredient(vec![lead.clone()]);
        ing.twist = Some(Twist {
            kind: TwistKind::Move,
            step: 1,
            lead: Some(new_lead.clone()),
            stops: None,
        });
        let old = mean_where(&ing, Some(1), |p, _| Some(p.history[0][0]));
        let new = mean_where(&ing, Some(1), |p, _| Some(p.history[0][5]));
        // The old feed keeps MOVE_KEEP of the lead; the new one pays in full.
        assert!(
            (old - 0.2 * MOVE_KEEP).abs() < 0.03 && (new - 0.2).abs() < 0.03,
            "{old} {new}"
        );

        let pair = Structure::Pair {
            feed: 1,
            gate: 2,
            theta: 0.8,
            b: 0.3,
        };
        let mut ing = ingredient(vec![lead, pair]);
        ing.twist = Some(Twist {
            kind: TwistKind::Vanish,
            step: 1,
            lead: Some(new_lead),
            stops: Some(1),
        });
        let gated = mean_where(&ing, Some(1), |p, _| {
            (p.history[0][2].abs() > 0.8).then(|| p.history[0][1].signum())
        });
        let first = mean_where(&ing, Some(1), |p, _| Some(p.history[0][0]));
        let second = mean_where(&ing, Some(1), |p, _| Some(p.history[0][5]));
        assert!(gated.abs() < 0.04, "{gated}");
        assert!((first - 0.2).abs() < 0.03 && (second - 0.2).abs() < 0.03);
    }

    #[test]
    fn draws_follow_the_family() {
        for seed in 0..200 {
            let ing = Ingredient::draw(&mut Rng::new(seed, "ingredient"), 3, 1.0, true, 2100);
            assert_eq!(ing.structures.len(), 3);
            assert_eq!(ing.structures[0].kind(), "lead");
            let mut kinds: Vec<&str> = ing.structures.iter().map(Structure::kind).collect();
            kinds.dedup();
            assert_eq!(kinds.len(), 3, "distinct kinds");
            let used: Vec<usize> = ing.structures.iter().flat_map(Structure::feeds).collect();
            for (decoy, source) in &ing.decoys {
                assert!(!used.contains(decoy) && used.contains(source));
            }
            let twist = ing.twist.as_ref().unwrap();
            assert!((630..=1155).contains(&twist.step), "{}", twist.step);
            if let Some(Structure::Lead { feed, .. }) = &twist.lead {
                assert!(!used.contains(feed));
                assert!(ing.decoys.iter().all(|(d, _)| d != feed));
            }
        }
    }
}
