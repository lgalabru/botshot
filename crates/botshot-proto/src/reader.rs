//! The reader seam: a model that reads a tape of orders and fills and rewrites a small file.
//!
//! A reader is a pure function, `(tape, context, file) -> file'`. It has no state of its own:
//! the host keeps nothing for it but the file it last returned, and hands that back on the next
//! call. Everything a reader remembers is in that file, which the host may show to anyone.
//!
//! This is contract `reader/1`. A model file is an ONNX graph with, all float32:
//!
//! | Tensor | Direction | Shape |
//! | --- | --- | --- |
//! | `tape` | input | `[1, 128, 16]` |
//! | `context` | input | `[1, 16]` |
//! | `case_file` | input | `[1, 256]` |
//! | `case_file_out` | output | `[1, 256]` |
//!
//! The meaning of the tape's columns, the context and the file is the game's: the tables below
//! are what the first game to use it, Paper Trail, publishes, and they are part of the contract
//! so a reader trained for one match reads every other.

/// The version of the contract below. Recorded with every match that uses it.
pub const READER_LAYOUT_VERSION: u32 = 1;

/// The contract's name, as records and errors show it.
pub const READER_CONTRACT: &str = "reader/1";

/// Rows of the tape handed to one call.
pub const READER_TAPE_ROWS: usize = 128;

/// Numbers per tape row.
pub const READER_ROW_LEN: usize = 16;

/// Numbers in the tape, row after row.
pub const READER_TAPE_LEN: usize = READER_TAPE_ROWS * READER_ROW_LEN;

/// Numbers in the context.
pub const READER_CONTEXT_LEN: usize = 16;

/// Numbers in the file: 1,024 bytes of float32.
pub const READER_FILE_LEN: usize = 256;

/// What each column of a tape row holds. `(index, name, meaning)`. Unused rows are all zero.
pub const READER_ROW_LAYOUT: [(usize, &str, &str); 12] = [
    (0, "present", "1 for a row, 0 for padding"),
    (1, "kind", "0 an order, 1 a fill"),
    (2, "company", "The market's index"),
    (3, "side", "+1 buy, −1 sell; a fill's is the taker's"),
    (
        4,
        "price",
        "100 × (price / the round's open − 1); an order's limit",
    ),
    (5, "notional", "size × price / 10,000"),
    (6, "ago", "Seconds from the row to the call"),
    (
        7,
        "trader",
        "The order's account or the fill's taker, by its code (0 the house)",
    ),
    (8, "counter", "The fill's maker code; −1 for an order"),
    (
        9,
        "filled",
        "The share of an order filled at once; 1 for a fill",
    ),
    (10, "elapsed", "The row's time as a share of its phase"),
    (11, "reserved", "Indexes 11 to 15: 0"),
];

/// What each context index holds. `(index, name, meaning)`.
pub const READER_CONTEXT_LAYOUT: [(usize, &str, &str); 11] = [
    (0, "round", "The round, 0 in the warm-up"),
    (1, "rounds", "Rounds in the match"),
    (2, "time_left", "The share of the phase still to run"),
    (
        3,
        "since_last",
        "Seconds since the previous call's tick; 0 on a phase's first tick",
    ),
    (4, "rows", "Rows in this chunk"),
    (5, "dropped", "Rows dropped from this tick's slice"),
    (6, "chunk", "This chunk's index in the tick, from 0"),
    (7, "chunks", "Chunks in this tick"),
    (8, "insiders", "Insiders drawn this round; 0 in the warm-up"),
    (9, "new_round", "1 on a phase's first call, otherwise 0"),
    (
        10,
        "move",
        "Indexes 10 to 15, per market: 100 × (last fill price / open − 1), 0 with no fill",
    ),
];

/// The regions of the file. `(first index, name, meaning)`.
pub const READER_FILE_LAYOUT: [(usize, &str, &str); 3] = [
    (
        0,
        "answer",
        "Indexes 0 to 41: per market c and outcome o, index 7c + o, a weight",
    ),
    (42, "reserved", "Indexes 42 to 47: kept, ignored"),
    (48, "notes", "Indexes 48 to 255: free"),
];
