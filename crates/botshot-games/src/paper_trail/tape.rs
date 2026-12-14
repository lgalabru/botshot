//! The tape and what a reader is handed (`docs/games/paper-trail.md`, section 5): rows, the
//! context, the slice of a tick cut into chunks. Everything here is a function of the rows and
//! the phase, so the `paper_trail_sim` example rebuilds a reader's inputs from a record's
//! `pt.tape` frames exactly as the stage built them.

use botshot_kit::{READER_CONTEXT_LEN, READER_ROW_LEN, READER_TAPE_LEN, READER_TAPE_ROWS};
use serde_json::{Value, json};

use super::COMPANIES;

/// Chunks a tick may make: past this many rows the oldest are dropped.
pub const MAX_CHUNKS: usize = 4;
/// The most rows a tick's calls read.
pub const MAX_ROWS: usize = MAX_CHUNKS * READER_TAPE_ROWS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Order,
    Fill,
}

/// One line of the tape: an order the game submitted or one fill of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: u64,
    pub at_ms: u64,
    pub kind: RowKind,
    pub company: usize,
    /// +1 buy, −1 sell; a fill's is the taker's.
    pub side: i8,
    /// An order's limit, a fill's price.
    pub price: f64,
    /// Lots.
    pub size: f64,
    /// The order's account or the fill's taker, by code.
    pub trader: u32,
    /// A fill's maker code; `None` for an order.
    pub counter: Option<u32>,
    /// An order's share filled at once; 1 for a fill.
    pub filled: f64,
}

impl Row {
    /// `[id, at_ms, kind, company, side, price, size, trader, counter, filled]`, as `pt.tape`
    /// records it.
    pub fn to_json(&self) -> Value {
        json!([
            self.id,
            self.at_ms,
            match self.kind {
                RowKind::Order => 0,
                RowKind::Fill => 1,
            },
            self.company,
            self.side,
            self.price,
            self.size,
            self.trader,
            self.counter,
            self.filled
        ])
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let a = value.as_array()?;
        Some(Self {
            id: a.first()?.as_u64()?,
            at_ms: a.get(1)?.as_u64()?,
            kind: if a.get(2)?.as_u64()? == 1 {
                RowKind::Fill
            } else {
                RowKind::Order
            },
            company: a.get(3)?.as_u64()? as usize,
            side: a.get(4)?.as_i64()? as i8,
            price: a.get(5)?.as_f64()?,
            size: a.get(6)?.as_f64()?,
            trader: a.get(7)?.as_u64()? as u32,
            counter: a.get(8)?.as_u64().map(|c| c as u32),
            filled: a.get(9)?.as_f64()?,
        })
    }
}

/// What a phase tells a reader about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// 0 in the warm-up.
    pub round: u32,
    pub rounds: u32,
    /// Insiders drawn; 0 in the warm-up.
    pub k: usize,
    pub start_ms: u64,
    /// The phase's scheduled length.
    pub length_ms: u64,
    /// Each market's open this phase.
    pub opens: [f64; COMPANIES],
}

/// One tick of a phase: its time, the one before it in the phase, and its slice of rows.
#[derive(Debug, Clone, Copy)]
pub struct Tick<'a> {
    pub at_ms: u64,
    /// `None` on the phase's first tick.
    pub previous_ms: Option<u64>,
    pub rows: &'a [Row],
    /// Per market, 100 × (last fill price / open − 1) up to this tick, 0 with no fill.
    pub moves: &'a [f64; COMPANIES],
}

/// A reader's inputs for one call.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub tape: Box<[f32; READER_TAPE_LEN]>,
    pub context: [f32; READER_CONTEXT_LEN],
    /// Rows in this chunk.
    pub rows: usize,
}

/// How a tick's slice is read: rows dropped (the oldest past [`MAX_ROWS`]) and the chunks.
pub fn plan(rows: usize) -> (usize, usize) {
    let dropped = rows.saturating_sub(MAX_ROWS);
    let kept = rows - dropped;
    (dropped, kept.div_ceil(READER_TAPE_ROWS).max(1))
}

/// Encodes one row against its phase and the tick that reads it.
pub fn encode_row(row: &Row, frame: &Frame, tick_ms: u64, out: &mut [f32]) {
    let open = frame.opens[row.company];
    let length = frame.length_ms.max(1) as f64;
    out[0] = 1.0;
    out[1] = match row.kind {
        RowKind::Order => 0.0,
        RowKind::Fill => 1.0,
    };
    out[2] = row.company as f32;
    out[3] = f32::from(row.side);
    out[4] = (100.0 * (row.price / open - 1.0)) as f32;
    out[5] = (row.size * row.price / 10_000.0) as f32;
    out[6] = (tick_ms.saturating_sub(row.at_ms) as f64 / 1000.0) as f32;
    out[7] = row.trader as f32;
    out[8] = row.counter.map_or(-1.0, |c| c as f32);
    out[9] = row.filled as f32;
    out[10] = (row.at_ms.saturating_sub(frame.start_ms) as f64 / length) as f32;
    for value in &mut out[11..READER_ROW_LEN] {
        *value = 0.0;
    }
}

/// Every call of one tick, oldest rows first, as the stage makes them.
pub fn chunks(frame: &Frame, tick: &Tick) -> Vec<Chunk> {
    let (dropped, count) = plan(tick.rows.len());
    let kept = &tick.rows[dropped..];
    let length = frame.length_ms.max(1) as f64;
    let time_left = (frame.start_ms + frame.length_ms).saturating_sub(tick.at_ms) as f64 / length;
    let since_last = tick.previous_ms.map_or(0.0, |previous| {
        tick.at_ms.saturating_sub(previous) as f64 / 1000.0
    });
    (0..count)
        .map(|index| {
            let rows = kept
                .iter()
                .skip(index * READER_TAPE_ROWS)
                .take(READER_TAPE_ROWS);
            let mut tape = Box::new([0.0f32; READER_TAPE_LEN]);
            let mut n = 0;
            for (i, row) in rows.enumerate() {
                encode_row(
                    row,
                    frame,
                    tick.at_ms,
                    &mut tape[i * READER_ROW_LEN..(i + 1) * READER_ROW_LEN],
                );
                n += 1;
            }
            let mut context = [0.0f32; READER_CONTEXT_LEN];
            context[0] = frame.round as f32;
            context[1] = frame.rounds as f32;
            context[2] = time_left as f32;
            context[3] = since_last as f32;
            context[4] = n as f32;
            context[5] = dropped as f32;
            context[6] = index as f32;
            context[7] = count as f32;
            context[8] = frame.k as f32;
            context[9] = if index == 0 && tick.previous_ms.is_none() {
                1.0
            } else {
                0.0
            };
            for (c, value) in tick.moves.iter().enumerate() {
                context[10 + c] = *value as f32;
            }
            Chunk {
                tape,
                context,
                rows: n,
            }
        })
        .collect()
}

/// Per market, the last fill's move from the open, folded over rows as they come.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Moves(pub [f64; COMPANIES]);

impl Moves {
    pub fn see(&mut self, row: &Row, opens: &[f64; COMPANIES]) {
        if row.kind == RowKind::Fill {
            self.0[row.company] = 100.0 * (row.price / opens[row.company] - 1.0);
        }
    }
}

/// The bytes a call is hashed over in `pt.call`: `tape ‖ context ‖ case_file`, float32
/// little-endian.
pub fn input_bytes(tape: &[f32], context: &[f32], file: &[f32]) -> Vec<u8> {
    tape.iter()
        .chain(context)
        .chain(file)
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

/// A file's 1,024 bytes, float32 little-endian.
pub fn file_bytes(file: &[f32]) -> Vec<u8> {
    file.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A file from its bytes, or `None` when they are not 1,024.
pub fn file_from_bytes(bytes: &[u8]) -> Option<[f32; botshot_kit::READER_FILE_LEN]> {
    if bytes.len() != 4 * botshot_kit::READER_FILE_LEN {
        return None;
    }
    let mut file = [0.0f32; botshot_kit::READER_FILE_LEN];
    for (i, chunk) in bytes.chunks_exact(4).enumerate() {
        file[i] = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    Some(file)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding: how files travel in the live document and the record.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let b = [
            group[0],
            group.get(1).copied().unwrap_or(0),
            group.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= group.len() {
                out.push(BASE64[((n >> shift) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    for group in bytes.chunks(4) {
        let mut n = 0u32;
        let mut pad = 0;
        for &c in group {
            let v = if c == b'=' {
                pad += 1;
                0
            } else {
                BASE64.iter().position(|&b| b == c)? as u32
            };
            n = (n << 6) | v;
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One tick rebuilt from a record: its number, time and every call's inputs.
#[derive(Debug, Clone)]
pub struct ReplayedTick {
    pub tick: u64,
    pub at_ms: u64,
    pub frame: Frame,
    pub rows: Vec<Row>,
    pub chunks: Vec<Chunk>,
}

/// Rebuilds what each reader was handed from the public record alone: feed it the `pt.round`
/// and `pt.tape` frames in the order they were written.
#[derive(Debug, Clone)]
pub struct Replay {
    rounds: u32,
    warmup_ms: u64,
    trading_ms: u64,
    frame: Option<Frame>,
    moves: Moves,
    previous_ms: Option<u64>,
}

impl Replay {
    pub fn new(rounds: u32, warmup_ms: u64, trading_ms: u64) -> Self {
        Self {
            rounds,
            warmup_ms,
            trading_ms,
            frame: None,
            moves: Moves::default(),
            previous_ms: None,
        }
    }

    /// A `pt.round` frame: a phase begins.
    pub fn round(&mut self, body: &Value) {
        let round = body["round"].as_u64().unwrap_or(0) as u32;
        let mut opens = [0.0; COMPANIES];
        if let Some(values) = body["opens"].as_array() {
            for (c, v) in values.iter().take(COMPANIES).enumerate() {
                opens[c] = v.as_f64().unwrap_or(0.0);
            }
        }
        self.frame = Some(Frame {
            round,
            rounds: self.rounds,
            k: body["k"].as_u64().unwrap_or(0) as usize,
            start_ms: body["at_ms"].as_u64().unwrap_or(0),
            length_ms: if round == 0 {
                self.warmup_ms
            } else {
                self.trading_ms
            },
            opens,
        });
        self.moves = Moves::default();
        self.previous_ms = None;
    }

    /// A `pt.tape` frame: the tick's calls, rebuilt.
    pub fn tape(&mut self, body: &Value) -> Option<ReplayedTick> {
        // A phase's tail: rows after its last tick, which no reader was handed.
        if body["tail"].as_bool() == Some(true) {
            return None;
        }
        let frame = self.frame.clone()?;
        let at_ms = body["at_ms"].as_u64()?;
        let rows: Vec<Row> = body["rows"]
            .as_array()?
            .iter()
            .map(Row::from_json)
            .collect::<Option<_>>()?;
        for row in &rows {
            self.moves.see(row, &frame.opens);
        }
        let chunks = chunks(
            &frame,
            &Tick {
                at_ms,
                previous_ms: self.previous_ms,
                rows: &rows,
                moves: &self.moves.0,
            },
        );
        self.previous_ms = Some(at_ms);
        Some(ReplayedTick {
            tick: body["tick"].as_u64()?,
            at_ms,
            frame,
            rows,
            chunks,
        })
    }
}
