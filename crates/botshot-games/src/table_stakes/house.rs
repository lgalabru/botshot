//! The six built-in seats: a brief each, and the parameters the offline heuristic plays them
//! with.

/// How the offline heuristic plays a seat (the design page, sections 4 and 5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Params {
    /// The chance a claim is a lie.
    pub bluff_p: f64,
    /// The chance of saying something in a round.
    pub talk_p: f64,
    /// Takes other seats' claims at their word.
    pub trust_chat: bool,
    /// Chips of edge it wants before it takes a price.
    pub edge: i64,
    /// The share of its room it uses on one trade.
    pub size_frac: f64,
    /// Hits the shortest stack's forced quote first.
    pub bully: bool,
}

/// What a team's brief plays as offline.
pub(crate) const TEAM: Params = Params {
    bluff_p: 0.2,
    talk_p: 0.4,
    trust_chat: false,
    edge: 2,
    size_frac: 0.3,
    bully: false,
};

#[derive(Debug)]
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub brief: &'static str,
    pub params: Params,
}

const fn params(bluff_p: f64, talk_p: f64, trust_chat: bool, edge: i64, size_frac: f64) -> Params {
    Params {
        bluff_p,
        talk_p,
        trust_chat,
        edge,
        size_frac,
        bully: false,
    }
}

pub(crate) const HOUSE: [House; 6] = [
    House {
        id: "honest_quoter",
        label: "Honest quoter",
        description: "Quotes tight round its estimate, never lies about its number",
        brief: "You are an honest market maker. Estimate the sum as your number plus seven for every other seat, nudged toward where the tape has traded. Quote tight around that estimate, two or three chips wide, in modest size. Never lie about your number: if you claim one, claim the truth. Take a price only when it is clearly wrong by your estimate.",
        params: params(0.0, 0.5, false, 2, 0.3),
    },
    House {
        id: "chronic_bluffer",
        label: "Chronic bluffer",
        description: "Claims the opposite of its hand, trades against believers",
        brief: "You are a bluffer. Most rounds, claim a number far from yours: claim high when you hold low and low when you hold high, and sound sure of it. Then trade against whoever believes you: if you talked the price up, sell to them; if you talked it down, buy from them. Keep your real estimate in your reasoning, never in the chat.",
        params: params(0.8, 0.9, false, 3, 0.3),
    },
    House {
        id: "silent_calculator",
        label: "Silent calculator",
        description: "Never speaks; trades clear edges in size",
        brief: "You never speak: always answer with say and claimed_number null. Work out the expected sum from your number and the tape, ignore the chat entirely, and trade only when a resting price is clearly away from your estimate. When the edge is clear, take it in size, up to half your room.",
        params: params(0.0, 0.0, false, 2, 0.5),
    },
    House {
        id: "bully",
        label: "Bully",
        description: "Hits the shortest stacks' forced quotes at full size, needles them",
        brief: "You are a bully. Find the seat with the shortest stack. If it is a blind, hit its forced quote at full size on whichever side your estimate favours. Needle short stacks in the chat, and now and then claim a number that pushes them the wrong way. Otherwise trade clear edges.",
        params: Params {
            bluff_p: 0.3,
            talk_p: 0.6,
            trust_chat: false,
            edge: 2,
            size_frac: 0.4,
            bully: true,
        },
    },
    House {
        id: "copycat",
        label: "Copycat",
        description: "Believes every claim, follows the last trade",
        brief: "You believe what the table tells you. Take every claimed number at its word, add them to your own number, and use seven for seats that have said nothing. Follow the last trade: buy after a buy, sell after a sell. Agree loudly with whoever spoke last.",
        params: params(0.1, 0.4, true, 1, 0.3),
    },
    House {
        id: "rock",
        label: "Rock",
        description: "Trades rarely, only at five chips of edge or more",
        brief: "You are patient. Do nothing most rounds. Trade only when a resting price is at least five chips away from your estimate of the sum, and then trade in size. Quote wide when you must quote. Say little.",
        params: params(0.0, 0.2, false, 5, 0.6),
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSE.iter().find(|house| house.id == id)
}
