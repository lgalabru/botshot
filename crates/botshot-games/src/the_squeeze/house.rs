//! The house entries: six seats built on five ladders checked in under `house/`, written by
//! the training kit (`apps/harness/kit/the_squeeze/`). `house/manifest.json` lists each file's
//! bytes and digest.

/// A built-in seat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub ladder: &'static str,
    /// `never`, `when_safe` or `always`.
    pub auto_drop: &'static str,
    pub margin: i64,
    pub after: f64,
}

pub(crate) const HOUSES: [House; 6] = [
    House {
        id: "trend_rider",
        label: "Trend rider",
        description: "Reads drift from the mean of recent returns, patiently. Never drops.",
        ladder: "trend",
        auto_drop: "never",
        margin: 300,
        after: 0.1,
    },
    House {
        id: "echo_fader",
        label: "Echo fader",
        description: "Watches for a big jump with a wide spread and fades the echo. Never drops.",
        ladder: "echo",
        auto_drop: "never",
        margin: 300,
        after: 0.1,
    },
    House {
        id: "whisper_reader",
        label: "Whisper reader",
        description: "Follows quiet buying in the book and fades loud buying. Never drops.",
        ladder: "whisper",
        auto_drop: "never",
        margin: 300,
        after: 0.1,
    },
    House {
        id: "full_stack",
        label: "Full stack",
        description: "Reads everything it is given, short and long horizons together. Never drops.",
        ladder: "full",
        auto_drop: "never",
        margin: 300,
        after: 0.1,
    },
    House {
        id: "early_dropper",
        label: "Early dropper",
        description: "The Full stack ladder, dropping a rung early whenever it is 600 clear of the line.",
        ladder: "full",
        auto_drop: "when_safe",
        margin: 600,
        after: 0.1,
    },
    House {
        id: "scalper",
        label: "Scalper",
        description: "Trades the next two steps at full urgency, and always drops a tenth of the way in.",
        ladder: "scalper",
        auto_drop: "always",
        margin: 0,
        after: 0.1,
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSES.iter().find(|house| house.id == id)
}

/// Each ladder's seven files, ring 1 first.
static LADDERS: [(&str, [&[u8]; 7]); 5] = [
    (
        "trend",
        [
            include_bytes!("house/trend/r1.onnx"),
            include_bytes!("house/trend/r2.onnx"),
            include_bytes!("house/trend/r3.onnx"),
            include_bytes!("house/trend/r4.onnx"),
            include_bytes!("house/trend/r5.onnx"),
            include_bytes!("house/trend/r6.onnx"),
            include_bytes!("house/trend/r7.onnx"),
        ],
    ),
    (
        "echo",
        [
            include_bytes!("house/echo/r1.onnx"),
            include_bytes!("house/echo/r2.onnx"),
            include_bytes!("house/echo/r3.onnx"),
            include_bytes!("house/echo/r4.onnx"),
            include_bytes!("house/echo/r5.onnx"),
            include_bytes!("house/echo/r6.onnx"),
            include_bytes!("house/echo/r7.onnx"),
        ],
    ),
    (
        "whisper",
        [
            include_bytes!("house/whisper/r1.onnx"),
            include_bytes!("house/whisper/r2.onnx"),
            include_bytes!("house/whisper/r3.onnx"),
            include_bytes!("house/whisper/r4.onnx"),
            include_bytes!("house/whisper/r5.onnx"),
            include_bytes!("house/whisper/r6.onnx"),
            include_bytes!("house/whisper/r7.onnx"),
        ],
    ),
    (
        "full",
        [
            include_bytes!("house/full/r1.onnx"),
            include_bytes!("house/full/r2.onnx"),
            include_bytes!("house/full/r3.onnx"),
            include_bytes!("house/full/r4.onnx"),
            include_bytes!("house/full/r5.onnx"),
            include_bytes!("house/full/r6.onnx"),
            include_bytes!("house/full/r7.onnx"),
        ],
    ),
    (
        "scalper",
        [
            include_bytes!("house/scalper/r1.onnx"),
            include_bytes!("house/scalper/r2.onnx"),
            include_bytes!("house/scalper/r3.onnx"),
            include_bytes!("house/scalper/r4.onnx"),
            include_bytes!("house/scalper/r5.onnx"),
            include_bytes!("house/scalper/r6.onnx"),
            include_bytes!("house/scalper/r7.onnx"),
        ],
    ),
];

/// A ladder's files, ring 1 first.
pub(crate) fn ladder(id: &str) -> Option<&'static [&'static [u8]; 7]> {
    LADDERS
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, files)| files)
}
