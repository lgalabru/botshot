//! The five house readers, written by the training kit (`apps/harness/kit/paper_trail/`) and
//! checked in under `house/` with `manifest.json`, which lists each file's bytes and digest.

/// A built-in reader.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub bytes: &'static [u8],
}

pub const HOUSES: [House; 5] = [
    House {
        id: "prior",
        label: "Prior",
        description: "Zeros in the answer: always the prior. Scores 0; the baseline.",
        bytes: include_bytes!("house/prior.onnx"),
    },
    House {
        id: "flow_reader",
        label: "Flow reader",
        description: "Per company, decayed signed taker notional and the price move; a trained readout.",
        bytes: include_bytes!("house/flow_reader.onnx"),
    },
    House {
        id: "whale_watcher",
        label: "Whale watcher",
        description: "Flow reader plus 16 hashed trader slots of net notional per company: who is buying, not only how much.",
        bytes: include_bytes!("house/whale_watcher.onnx"),
    },
    House {
        id: "hothead",
        label: "Hothead",
        description: "Whale watcher's readout at temperature 0.5: early, confident, fooled by trails.",
        bytes: include_bytes!("house/hothead.onnx"),
    },
    House {
        id: "skeptic",
        label: "Skeptic",
        description: "Flow reader at temperature 2, mixed half and half with the prior.",
        bytes: include_bytes!("house/skeptic.onnx"),
    },
];

pub fn house(id: &str) -> Option<&'static House> {
    HOUSES.iter().find(|house| house.id == id)
}
