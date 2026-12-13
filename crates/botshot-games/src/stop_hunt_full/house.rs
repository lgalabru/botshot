//! The house teams: six built-in entries on five Traders and four Hunters checked in under
//! `house/`, written by the training kit (`apps/harness/kit/stop_hunt_full/`).
//! `house/manifest.json` lists each file's bytes and digest.

/// A built-in team.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub trader: &'static str,
    pub hunter: &'static str,
}

pub(crate) const HOUSES: [House; 6] = [
    House {
        id: "fortress",
        label: "Fortress",
        description: "Cuts its size when the margin or the spread looks wrong; grinds the other stop.",
        trader: "defender",
        hunter: "grind",
    },
    House {
        id: "brawler",
        label: "Brawler",
        description: "Holds its whole position whatever happens; bursts at a thin book or a shake.",
        trader: "holder",
        hunter: "burst",
    },
    House {
        id: "counterpuncher",
        label: "Counterpuncher",
        description: "Turns over after a run against it; snipes when its forecast points at the stop.",
        trader: "flipper",
        hunter: "sniper",
    },
    House {
        id: "rider",
        label: "Rider",
        description: "Leans with the tape and holds on; grinds the other stop.",
        trader: "rider",
        hunter: "grind",
    },
    House {
        id: "patient",
        label: "Patient",
        description: "Cuts its size when the margin or the spread looks wrong; snipes when its forecast points at the stop.",
        trader: "defender",
        hunter: "sniper",
    },
    House {
        id: "sitter",
        label: "Sitter",
        description: "Goes flat and pays the bleed; its Hunter never trades. The control.",
        trader: "sitter",
        hunter: "idle",
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSES.iter().find(|house| house.id == id)
}

/// Every house Trader's file.
pub static TRADERS: [(&str, &[u8]); 5] = [
    ("holder", include_bytes!("house/traders/holder.onnx")),
    ("defender", include_bytes!("house/traders/defender.onnx")),
    ("flipper", include_bytes!("house/traders/flipper.onnx")),
    ("rider", include_bytes!("house/traders/rider.onnx")),
    ("sitter", include_bytes!("house/traders/sitter.onnx")),
];

/// Every house Hunter's file.
pub static HUNTERS: [(&str, &[u8]); 4] = [
    ("burst", include_bytes!("house/hunters/burst.onnx")),
    ("grind", include_bytes!("house/hunters/grind.onnx")),
    ("sniper", include_bytes!("house/hunters/sniper.onnx")),
    ("idle", include_bytes!("house/hunters/idle.onnx")),
];

pub fn trader(id: &str) -> Option<&'static [u8]> {
    TRADERS
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, b)| *b)
}

pub fn hunter(id: &str) -> Option<&'static [u8]> {
    HUNTERS
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, b)| *b)
}
