//! The five built-in seats: a brief each, and the character the offline heuristic plays.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Character {
    HypeFader,
    VolumeFollower,
    WalletReader,
    Survivor,
    LongShot,
    /// A team's brief, played offline as the prior's top answer.
    Team,
}

#[derive(Debug)]
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub brief: &'static str,
    pub character: Character,
    /// The share of its stack it stakes offline; `None` stakes exactly the blind.
    pub frac: Option<f64>,
}

/// What a team's brief stakes offline.
pub(crate) const TEAM_FRAC: f64 = 0.10;

pub(crate) const HOUSE: [House; 5] = [
    House {
        id: "hype_fader",
        label: "Hype fader",
        description: "Calls down on any chart that ran up or whose volume is fading",
        brief: "You fade hype. A launch that has already run up hard, or whose volume is drying up after an early burst, is a launch about to be dumped: call down. Only a chart that is flat and still trading steadily earns between. You almost never call up. Stake about a quarter of your stack, more when the run-up is steep and the volume is clearly fading.",
        character: Character::HypeFader,
        frac: Some(0.25),
    },
    House {
        id: "volume_follower",
        label: "Volume follower",
        description: "Rides rising volume with buyers ahead: up; otherwise between",
        brief: "You follow the volume. When the last two minutes traded more than the two before and buyers outweigh sellers in dollars, the crowd is still arriving: call up. Otherwise call between. Ignore the chatter about rugs; most of what you see is noise. Stake modestly, about a seventh of your stack.",
        character: Character::VolumeFollower,
        frac: Some(0.15),
    },
    House {
        id: "wallet_reader",
        label: "Wallet reader",
        description: "Calls down when a few wallets did the buying or bots fill the tape",
        brief: "You read the wallets, not the chart. If the three largest buyers did close to half the buying or more, or tiny bot trades fill the tape, a few insiders hold the supply and will sell into anyone who follows: call down. When buying is spread across many wallets, call between. Stake about a fifth of your stack.",
        character: Character::WalletReader,
        frac: Some(0.20),
    },
    House {
        id: "survivor",
        label: "Survivor",
        description: "Stakes exactly the blind on the bank's most likely answer",
        brief: "You survive. Stake exactly the minimum, every hand, on the answer the prior says is most likely. Do not chase payouts; outlast the players who do.",
        character: Character::Survivor,
        frac: None,
    },
    House {
        id: "long_shot",
        label: "Long shot",
        description: "Backs the answer the field neglects; big only on strong runs",
        brief: "You back what the field neglects. The fewer chips on an answer, the bigger it pays when it comes in, so look at the last hands' splits and take the side the table has been ignoring, usually up. Stake about a tenth of your stack, and go bigger on up only when the chart has more than doubled and volume is still climbing.",
        character: Character::LongShot,
        frac: Some(0.10),
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSE.iter().find(|house| house.id == id)
}
