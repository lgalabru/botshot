//! The six built-in desk heads, and the one a team's brief plays as offline: a brief each and
//! the parameters the offline heuristic plays them with (the design page, section 4).

/// How the offline heuristic runs a desk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Params {
    /// Agents it aims to have working.
    pub agents: usize,
    /// Each hire's capital, as a share of the starting treasury.
    pub cap_frac: f64,
    /// Weights of maker, trend, arb and scout.
    pub roles: [u32; 4],
    /// Recalls an agent once it has lost this share of its capital.
    pub cut: f64,
    /// The chance it acts on a warning or a scout report.
    pub heed: f64,
    /// The chance it moves its slowest trend agent to a faster market.
    pub churn: f64,
}

#[derive(Debug)]
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub brief: &'static str,
    pub params: Params,
}

const fn params(
    agents: usize,
    cap_frac: f64,
    roles: [u32; 4],
    cut: f64,
    heed: f64,
    churn: f64,
) -> Params {
    Params {
        agents,
        cap_frac,
        roles,
        cut,
        heed,
        churn,
    }
}

/// What a team's brief, or an empty one, plays as offline.
pub(crate) const BALANCED: Params = params(4, 0.18, [2, 2, 1, 1], 0.10, 0.6, 0.3);

/// The brief an empty entry plays with.
pub(crate) const BALANCED_BRIEF: &str = "Run a balanced desk: two makers on calm, ranging markets, two trend agents on the markets that are moving, an arb on a linked pair, and a scout on the sector where most of your capital works. Hire early, with about a fifth of the treasury each. Pull an agent that is losing steadily, and act on warnings and scout reports before a change lands.";

pub(crate) const HOUSE: [House; 6] = [
    House {
        id: "steady",
        label: "Steady hand",
        description: "Few big agents, makers on calm books, rarely moves",
        brief: "You are a steady hand. Hire three agents with about a quarter of the treasury each: makers on the calmest ranging markets, thick books first, and one arb on a linked pair. Leave them alone unless one loses more than 15% of its capital. Ignore most noise. Never chase.",
        params: params(3, 0.25, [3, 1, 1, 0], 0.15, 0.3, 0.1),
    },
    House {
        id: "chaser",
        label: "Momentum chaser",
        description: "Trend agents on the biggest movers, moved often",
        brief: "You chase momentum. Put trend agents on the markets moving most in the last five minutes, and move them as soon as another market is moving faster. Keep a scout on the sector where you trade most. Cut an agent quickly if its market goes flat or turns.",
        params: params(5, 0.15, [0, 4, 0, 1], 0.05, 0.5, 0.8),
    },
    House {
        id: "spymaster",
        label: "Spymaster",
        description: "Two scouts first, acts on every report",
        brief: "Information first. Hire two scouts at once, on the sectors you will trade, then a maker, two trend agents and an arb. Act on every scout report: pull agents out of a market before a halt, move makers off a market about to turn or get volatile, pull an arb before its pair comes apart, and put a trend agent on a new listing.",
        params: params(5, 0.15, [1, 2, 1, 2], 0.10, 1.0, 0.4),
    },
    House {
        id: "quant",
        label: "Pair quant",
        description: "Arbs on both pairs plus makers; pulls arbs at a decouple",
        brief: "You trade relationships. Put an arb on each linked pair, OIL/GAS and CUP/TIN, and makers on two calm thick markets. If a pair is about to come apart, recall its arb and hire it back once the decouple is over.",
        params: params(5, 0.15, [2, 0, 2, 0], 0.10, 0.7, 0.2),
    },
    House {
        id: "penny",
        label: "Penny pincher",
        description: "Two agents, recalls anything losing",
        brief: "Wages and fees are the enemy. Run two agents at most, a maker on a calm market and a trend agent on a clear mover, with a fifth of the treasury each. Recall anything that loses 3% of its capital. Do not move agents; recall and rehire only when it clearly pays.",
        params: params(2, 0.20, [1, 1, 0, 0], 0.03, 0.5, 0.3),
    },
    House {
        id: "swarm",
        label: "Swarm",
        description: "Every slot, small capital everywhere",
        brief: "Fill every slot. Hire as many agents as the desk allows, small capital each, spread over makers, trend agents, an arb and a scout, so no one market can hurt you much. Recall only agents that lose a fifth of their capital.",
        params: params(8, 0.08, [3, 3, 1, 1], 0.20, 0.2, 0.2),
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSE.iter().find(|house| house.id == id)
}
