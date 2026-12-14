//! The house makers: five `maker/1` models checked in under `house/`, written by the training
//! kit (`apps/harness/kit/pick_off/`). `house/manifest.json` lists each file's bytes and digest.

/// A built-in maker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub bytes: &'static [u8],
}

pub const HOUSES: [House; 5] = [
    House {
        id: "tight_quoter",
        label: "Tight quoter",
        description: "One tick either side of the reference, fifty lots: the most flow, and \
                      picked off at every jump.",
        bytes: include_bytes!("house/tight_quoter.onnx"),
    },
    House {
        id: "wide_quoter",
        label: "Wide quoter",
        description: "Four ticks out and thirty lots: the backstop the crowd reaches when the \
                      inside is gone, so it meets the informed.",
        bytes: include_bytes!("house/wide_quoter.onnx"),
    },
    House {
        id: "skewer",
        label: "Inventory skewer",
        description: "One tick out, thirty lots, both quotes shifted away from what it holds.",
        bytes: include_bytes!("house/skewer.onnx"),
    },
    House {
        id: "momentum_leaner",
        label: "Momentum leaner",
        description: "Leans with the market's net flow: it catches tips, and falls for herds.",
        bytes: include_bytes!("house/momentum_leaner.onnx"),
    },
    House {
        id: "flow_reader",
        label: "Flow reader",
        description: "Pulls the side being hit when its flow is one-sided and comes from few \
                      hands.",
        bytes: include_bytes!("house/flow_reader.onnx"),
    },
];

pub fn house(id: &str) -> Option<&'static House> {
    HOUSES.iter().find(|house| house.id == id)
}
