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
pub(crate) const BALANCED: Params = params(4, 0.18, [1, 2, 0, 1], 0.10, 0.6, 0.2);

/// The brief an empty entry plays with.
pub(crate) const BALANCED_BRIEF: &str = "Run a balanced desk: two makers on calm, ranging markets, two trend agents on the markets that are moving, and a scout on the sector where most of your capital works. Hire early, with about a fifth of the treasury each. Pull an agent that is losing steadily, and act on warnings and scout reports before a change lands.";

pub(crate) const HOUSE: [House; 6] = [
    House {
        id: "steady",
        label: "Steady hand",
        description: "Three big agents, trend-led with one maker, rarely moves",
        brief: "You are a steady hand. Wait until the markets show their character, then hire three agents with about a quarter of the treasury each: trend agents on the two clearest trending markets and a maker alone on the calmest ranging thick book. Leave them alone unless one loses more than 15% of its capital or its market's look turns against it. Ignore most noise. Never chase.",
        params: params(3, 0.25, [1, 2, 0, 0], 0.15, 0.5, 0.05),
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
        description: "Scouts first, acts on every report",
        brief: "Information first. Hire a scout on the sector you will trade most (a second on the next, where the rules allow one), then a maker and two trend agents, all in the scouted sectors where the markets suit them. Act on every scout report: pull agents out of a market before a halt that will go against them, move makers off a market about to turn or get volatile, and put a trend agent on a new listing.",
        params: params(5, 0.15, [1, 2, 0, 2], 0.10, 1.0, 0.2),
    },
    House {
        id: "quant",
        label: "Pair quant",
        description: "An arb on OIL/GAS, a maker and two trend agents; pulls the arb at a decouple",
        brief: "You trade relationships. Put one arb on OIL/GAS (the thin CUP/TIN cannot beat its spreads), a maker alone on a calm thick market and trend agents on the two clearest movers. If the pair is about to come apart or a leg is about to halt, recall the arb and hire it back once it is over.",
        params: params(4, 0.18, [1, 2, 1, 0], 0.10, 0.7, 0.1),
    },
    House {
        id: "penny",
        label: "Penny pincher",
        description: "Two trend agents, patient, no scout",
        brief: "Wages and fees are the enemy. Run two agents at most, trend agents on the two clearest movers, with about a fifth of the treasury each, and no scout. Recall an agent only when it has lost a tenth of its capital or its market stops trending. Do not move agents; recall and rehire only when it clearly pays.",
        params: params(2, 0.22, [0, 2, 0, 0], 0.10, 0.5, 0.1),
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
