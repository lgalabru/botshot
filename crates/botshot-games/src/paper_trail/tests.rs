//! Paper Trail on the kit's test host: the arithmetic, the lottery, the tape, the entry and
//! whole stages, with the real ONNX runner behind the kit's `Loader`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::doc::Viewer;
use botshot_kit::testing::{StageRun, TestMatch};
use botshot_kit::{
    Actor, CheckStatus, EntryDraft, FileData, Game, Loader, Policy, PolicyError,
    READER_CONTEXT_LEN, READER_FILE_LEN, READER_ROW_LEN, READER_TAPE_LEN, READER_TAPE_ROWS, Reader,
    Rng, Visibility,
};
use botshot_proto::policy::PolicyError as RunnerError;
use serde_json::{Value, json};

use super::lottery::{self, Candidate, Record, Style};
use super::score::{self, Hold, Line};
use super::tape::{self, Frame, Row, RowKind, Tick};
use super::{CELLS, COMPANIES, COMPANY_LIST, OUTCOMES, PaperTrail, code_text};

// ---- A loader over the real runner ----------------------------------------------------------

/// The ONNX runner, as the server gives it. `fixed` replaces every deadline, so a debug build's
/// slow calls never turn into faults and a run depends only on its inputs. With `late_every`,
/// every so many stage calls answer late, as a slow machine would.
#[derive(Default)]
pub(super) struct Runner {
    fixed: Option<Duration>,
    late_every: Option<u64>,
}

impl Runner {
    pub(super) fn steady() -> Arc<Self> {
        Arc::new(Self {
            fixed: Some(Duration::from_secs(10)),
            late_every: None,
        })
    }

    fn flaky(every: u64) -> Arc<Self> {
        Arc::new(Self {
            fixed: Some(Duration::from_secs(10)),
            late_every: Some(every),
        })
    }
}

struct RunnerReader {
    reader: botshot_runner::OnnxReader,
    late_every: Option<u64>,
    calls: AtomicU64,
}

impl Reader for RunnerReader {
    fn read(
        &self,
        tape: &[f32; READER_TAPE_LEN],
        context: &[f32; READER_CONTEXT_LEN],
        file: &[f32; READER_FILE_LEN],
    ) -> Result<[f32; READER_FILE_LEN], PolicyError> {
        let n = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        if self.late_every.is_some_and(|every| n.is_multiple_of(every)) {
            return Err(PolicyError::Late { limit_ms: 100 });
        }
        self.reader
            .read(tape, context, file)
            .map_err(|error| match error {
                RunnerError::Late { limit_ms } => PolicyError::Late { limit_ms },
                RunnerError::Invalid(detail) => PolicyError::Invalid(detail),
                RunnerError::Failed(detail) => PolicyError::Failed(detail),
            })
    }
}

impl Loader for Runner {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Err("Paper Trail loads readers only".into())
    }

    fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err("Paper Trail loads readers only".into())
    }

    fn load_reader(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Reader>, String> {
        botshot_runner::load_reader(bytes, self.fixed.unwrap_or(deadline))
            .map(|reader| {
                Box::new(RunnerReader {
                    reader,
                    late_every: self.late_every,
                    calls: AtomicU64::new(0),
                }) as Box<dyn Reader>
            })
            .map_err(|error| error.to_string())
    }

    fn qualify_reader(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        botshot_runner::qualify_reader(bytes, self.fixed.unwrap_or(deadline))
            .map(|q| format!("{} calls answered", q.calls))
            .map_err(|error| error.to_string())
    }
}

/// A loader whose qualification refuses with the runner's words, to see the check name them.
struct Refusing(&'static str);

impl Loader for Refusing {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Err("no".into())
    }

    fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err("no".into())
    }

    fn load_reader(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Reader>, String> {
        Runner::steady().load_reader(bytes, deadline)
    }

    fn qualify_reader(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err(self.0.into())
    }
}

/// A loader that passes the entry check (whose load has a five-second deadline) and then
/// cannot load the reader when the stage starts, as on a server that has run out of room.
struct WontLoad;

impl Loader for WontLoad {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Err("no".into())
    }

    fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err("no".into())
    }

    fn load_reader(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Reader>, String> {
        if deadline == Duration::from_secs(5) {
            return Runner::steady().load_reader(bytes, deadline);
        }
        Err("out of memory".into())
    }

    fn qualify_reader(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        Runner::steady().qualify_reader(bytes, deadline)
    }
}

// ---- Fixtures -------------------------------------------------------------------------------

const HOUSES: [(&str, &str); 5] = [
    ("Prior", "prior"),
    ("Flow reader", "flow_reader"),
    ("Whale watcher", "whale_watcher"),
    ("Hothead", "hothead"),
    ("Skeptic", "skeptic"),
];

fn game(preset: &str, seed: u64) -> TestMatch {
    let mut m = TestMatch::new(PaperTrail)
        .preset(preset)
        .seed(seed)
        .loader(Runner::steady());
    for (name, id) in HOUSES {
        m = m.house(name, id);
    }
    m
}

/// A demo with its phases shortened, for whole stages in a debug build.
fn short_demo(seed: u64) -> TestMatch {
    game("demo", seed)
        .setting("warmup_s", json!(10))
        .setting("trading_s", json!(60))
        .setting("choose_s", json!(10))
        .setting("reveal_s", json!(3))
        .setting("break_s", json!(2))
}

fn spectator(id: &str) -> Actor {
    Actor::Spectator(id.into())
}

/// The error name of each answer `actor` was given, in order; `ok` for a success.
fn answers(stage: &StageRun, actor: &Actor, kind: &str) -> Vec<String> {
    stage
        .replies
        .iter()
        .filter(|r| &r.actor == actor && r.action["type"] == kind)
        .map(|r| match &r.result {
            Ok(_) => "ok".to_string(),
            Err((_, message)) => message.split(':').next().unwrap_or("").to_string(),
        })
        .collect()
}

fn public_frames<'a>(stage: &'a StageRun, kind: &str) -> Vec<&'a Value> {
    stage
        .records
        .iter()
        .filter(|r| r.kind == kind && r.visibility == Visibility::Public)
        .map(|r| &r.body)
        .collect()
}

fn ledger_held(stage: &StageRun) {
    let checks = stage.records_of("pt.checks");
    assert!(!checks.is_empty());
    for check in checks {
        assert_eq!(check["ok"], true, "{check}");
        assert_eq!(check["cash_sum"], "0", "{check}");
        for net in check["positions"].as_array().unwrap() {
            assert_eq!(net, 0, "{check}");
        }
    }
}

/// Each lottery opens to its commitment and redraws the same; each choice opens to its own.
fn commitments_open(stage: &StageRun, insiders: usize) {
    let commits = public_frames(stage, "pt.lottery_commit");
    let opens = public_frames(stage, "pt.lottery_open");
    assert_eq!(commits.len(), opens.len());
    for (commit, open) in commits.iter().zip(&opens) {
        let opening = Opening {
            salt: open["salt"].as_str().unwrap().into(),
            value: open["value"].clone(),
        };
        let commitment = Commitment {
            digest: commit["commitment"].as_str().unwrap().into(),
        };
        assert!(commitment.verify(&opening), "round {}", open["round"]);
        assert!(lottery::redraw_matches(&open["value"], insiders, true));
    }
    let choice_commits = public_frames(stage, "pt.choice_commit");
    for open in public_frames(stage, "pt.choice_open") {
        let commit = choice_commits
            .iter()
            .find(|c| c["round"] == open["round"] && c["slot"] == open["slot"])
            .expect("every opened choice was committed");
        let value = json!({"round": open["round"], "slot": open["slot"],
                           "company": open["company"], "event": open["event"]});
        let opening = Opening {
            salt: open["salt"].as_str().unwrap().into(),
            value,
        };
        let commitment = Commitment {
            digest: commit["commitment"].as_str().unwrap().into(),
        };
        assert!(commitment.verify(&opening), "{open}");
        let lottery = opens.iter().find(|o| o["round"] == open["round"]).unwrap();
        let slot = lottery["value"]["insiders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["slot"] == open["slot"])
            .unwrap();
        assert!(
            slot["shortlist"]
                .as_array()
                .unwrap()
                .contains(&open["company"]),
            "{open} is off its shortlist {slot}"
        );
    }
}

// ---- The arithmetic -------------------------------------------------------------------------

#[test]
fn the_prior_follows_the_insiders_drawn() {
    let p = score::prior(3);
    assert_eq!(p[0], 0.5);
    for event in &p[1..] {
        assert!((event - 1.0 / 12.0).abs() < 1e-15);
    }
    // Nobody eligible: nobody drawn, and the prior is certain of nothing happening.
    assert_eq!(score::prior(0), [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(lottery::draw(7, &[], 3, true).is_empty());
    for k in 0..=3 {
        assert!((score::prior(k).iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }
}

#[test]
fn the_worked_example_scores_to_its_digits() {
    let prior = score::prior(3);
    let mut file = [0.0f32; READER_FILE_LEN];
    // ORCA (5): [.2, .1, .1, .05, 0, .55, 0]; KITE (2): .7 on none, the rest spread.
    let orca = [0.2, 0.1, 0.1, 0.05, 0.0, 0.55, 0.0];
    let kite = [0.7, 0.05, 0.05, 0.05, 0.05, 0.05, 0.05];
    file[35..42].copy_from_slice(&orca);
    file[14..21].copy_from_slice(&kite);
    let q = score::read(&file, &prior, 0.02);
    let merger = q[OUTCOMES * 5 + 5];
    assert!((merger - 0.5407).abs() < 5e-5, "{merger}");
    let points = score::company_points(&q, 5, 5, &prior);
    assert_eq!(format!("{points:.3}"), "1.870");
    assert!((q[OUTCOMES * 2] - 0.696).abs() < 5e-4);
    assert_eq!(
        format!("{:.3}", score::company_points(&q, 2, 0, &prior)),
        "0.331"
    );
    // A company whose answer is all zeros reads as the prior and scores nothing.
    assert_eq!(score::company_points(&q, 0, 0, &prior), 0.0);
    assert_eq!(score::company_points(&q, 0, 3, &prior), 0.0);

    // The pool over six seats, the prior's among them.
    let cell = OUTCOMES * 5 + 5;
    let seats: Vec<[f64; CELLS]> = [0.54, 0.61, 0.48, 0.70, prior[5], 0.58]
        .iter()
        .map(|&v| {
            let mut q = score::prior_cells(&prior);
            q[cell] = v;
            q
        })
        .collect();
    let pooled = score::pool(&seats, &prior)[cell];
    assert_eq!(format!("{pooled:.4}"), "0.4989");

    // The insider's profit, the forfeit and the pot.
    let profit = 60.0 * (290.00 - 240.62) - 14.44;
    assert_eq!(score::forfeit(10_000.0, 10_000.0 + profit), 2948.36);
    assert_eq!(score::pot_shares(2948.36, 37), (79.68, 0.20));
    assert_eq!(score::forfeit(10_000.0, 9_000.0), 0.0);
    assert_eq!(score::pot_shares(1.0, 0), (0.0, 1.0));
    assert_eq!(score::pot_shares(0.05, 7), (0.0, 0.05));

    // A round's score is 100 × the mean of its samples.
    assert_eq!(score::round_score(&[1.0, 2.0, 3.0]), 200.0);
    assert_eq!(score::round_score(&[]), 0.0);
}

#[test]
fn the_prior_scores_exactly_zero_and_a_confident_wrong_file_scores_below_it() {
    let prior = score::prior(2);
    let zeros = [0.0f32; READER_FILE_LEN];
    let q = score::read(&zeros, &prior, 0.02);
    let outcomes = [0, 5, 0, 6, 0, 0];
    assert_eq!(score::points(&q, &outcomes, &prior), 0.0);
    let mut wrong = [0.0f32; READER_FILE_LEN];
    wrong[OUTCOMES + 3] = 1.0;
    let q = score::read(&wrong, &prior, 0.02);
    assert!(score::points(&q, &outcomes, &prior) < 0.0);
    // Negative and non-numeric weights read as nothing.
    let mut odd = [0.0f32; READER_FILE_LEN];
    odd[0] = -3.0;
    let q = score::read(&odd, &prior, 0.02);
    assert_eq!(q[0], prior[0]);
}

#[test]
fn the_hold_busts_after_its_time_and_a_tick_below_clears_it() {
    let mut hold = Hold::default();
    assert_eq!(hold.tick(0, 0.1, 0.5), Line::Under);
    assert_eq!(hold.tick(3000, 0.52, 0.5), Line::Crossed);
    assert_eq!(hold.tick(6000, 0.55, 0.5), Line::Over(3000));
    assert!(!score::busts(Line::Over(3000), 5000));
    // A tick below clears it: the window starts again.
    assert_eq!(hold.tick(9000, 0.49, 0.5), Line::Cleared(6000));
    assert!(hold.ticks.is_empty());
    assert_eq!(hold.tick(12_000, 0.5, 0.5), Line::Crossed);
    assert_eq!(hold.tick(15_000, 0.6, 0.5), Line::Over(3000));
    let line = hold.tick(18_000, 0.6, 0.5);
    assert_eq!(line, Line::Over(6000));
    assert!(score::busts(line, 5000));
    assert_eq!(hold.ticks.len(), 3);
    // A hold of zero busts on the crossing itself.
    assert!(score::busts(Line::Crossed, 0));
}

// ---- The lottery ----------------------------------------------------------------------------

fn record(code: u32, person: bool, fills: usize) -> Record {
    Record {
        code,
        person,
        taker_fills: fills,
        opted_out: false,
        insider_last: false,
    }
}

#[test]
fn eligibility_wants_trades_and_skips_the_opted_out_and_last_rounds_insiders() {
    let mut records = vec![
        record(40, true, 3),
        record(12, false, 5),
        record(7, true, 2),
        record(99, true, 3),
        record(3, false, 3),
    ];
    records[3].opted_out = true;
    records[4].insider_last = true;
    let eligible = lottery::eligible(&records, 3);
    assert_eq!(
        eligible,
        vec![
            Candidate {
                code: 12,
                person: false
            },
            Candidate {
                code: 40,
                person: true
            },
        ]
    );
    assert_eq!(lottery::eligible(&records, 0).len(), 3);
}

#[test]
fn the_draw_puts_a_person_first_and_deals_distinct_shortlists() {
    let eligible: Vec<Candidate> = (1..=40)
        .map(|code| Candidate {
            code,
            person: code % 10 == 0,
        })
        .collect();
    for seed in 0..200 {
        let drawn = lottery::draw(seed, &eligible, 3, true);
        assert_eq!(drawn.len(), 3);
        assert!(drawn[0].person, "slot 1 is a person when any is eligible");
        let codes: BTreeSet<u32> = drawn.iter().map(|d| d.code).collect();
        assert_eq!(codes.len(), 3);
        let companies: BTreeSet<usize> = drawn.iter().flat_map(|d| d.shortlist).collect();
        assert_eq!(companies.len(), 6, "every company dealt once");
        for d in &drawn {
            assert_eq!(d.style.is_some(), !d.person);
            assert_eq!(d.slot, drawn.iter().position(|x| x == d).unwrap() + 1);
        }
        // The same seed and list redraw the same.
        assert_eq!(drawn, lottery::draw(seed, &eligible, 3, true));
        let value = lottery::commit_value(2, seed, &eligible, &drawn);
        assert!(lottery::redraw_matches(&value, 3, true));
    }
    // Without real_first, or with no person eligible, slot 1 is anyone.
    let sims: Vec<Candidate> = (1..=9)
        .map(|code| Candidate {
            code,
            person: false,
        })
        .collect();
    let drawn = lottery::draw(5, &sims, 3, true);
    assert_eq!(drawn.len(), 3);
    assert!(drawn.iter().all(|d| !d.person));
    let firsts: BTreeSet<bool> = (0..200)
        .map(|seed| lottery::draw(seed, &eligible, 1, false)[0].person)
        .collect();
    assert_eq!(
        firsts.len(),
        2,
        "without real_first slot 1 is sometimes simulated"
    );
    // Fewer eligible than insiders: as many as there are.
    assert_eq!(lottery::draw(1, &sims[..2], 3, true).len(), 2);
    let styles: BTreeSet<&str> = (0..50)
        .flat_map(|seed| lottery::draw(seed, &sims, 3, true))
        .filter_map(|d| d.style.map(Style::as_str))
        .collect();
    assert_eq!(styles.len(), 2);
}

#[test]
fn the_automatic_choice_is_on_the_shortlist_and_an_event() {
    let mut seen = BTreeSet::new();
    for slot in 1..=200 {
        let mut rng = Rng::new(9, &format!("auto/1/{slot}"));
        let (company, event) = lottery::auto_choice(&mut rng, [1, 4]);
        assert!(company == 1 || company == 4);
        assert!((1..OUTCOMES).contains(&event));
        seen.insert((company, event));
        let mut again = Rng::new(9, &format!("auto/1/{slot}"));
        assert_eq!(lottery::auto_choice(&mut again, [1, 4]), (company, event));
    }
    assert_eq!(seen.len(), 12, "every pairing turns up");
}

// ---- The tape -------------------------------------------------------------------------------

fn frame() -> Frame {
    Frame {
        round: 2,
        rounds: 6,
        k: 3,
        start_ms: 60_000,
        length_ms: 540_000,
        opens: [48.0, 72.0, 100.0, 125.0, 160.0, 240.0],
    }
}

#[test]
fn a_row_and_the_context_encode_as_the_page_says() {
    let order = Row {
        id: 1,
        at_ms: 330_000,
        kind: RowKind::Order,
        company: 5,
        side: 1,
        price: 243.0,
        size: 20.0,
        trader: 412,
        counter: None,
        filled: 0.5,
    };
    let fill = Row {
        id: 2,
        kind: RowKind::Fill,
        price: 240.66,
        size: 10.0,
        counter: Some(0),
        filled: 1.0,
        ..order.clone()
    };
    let mut out = [9.0f32; READER_ROW_LEN];
    tape::encode_row(&order, &frame(), 333_000, &mut out);
    let expect = [
        1.0,
        0.0,
        5.0,
        1.0,
        (100.0 * (243.0 / 240.0 - 1.0)) as f32,
        (20.0 * 243.0 / 10_000.0) as f32,
        3.0,
        412.0,
        -1.0,
        0.5,
        0.5,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    assert_eq!(out, expect);
    tape::encode_row(&fill, &frame(), 333_000, &mut out);
    assert_eq!(out[1], 1.0);
    assert_eq!(out[8], 0.0);
    assert_eq!(out[9], 1.0);
    assert_eq!(Row::from_json(&fill.to_json()), Some(fill.clone()));
    assert_eq!(Row::from_json(&order.to_json()), Some(order.clone()));

    let moves = [0.0, 0.0, 0.0, 0.0, 0.0, 0.275];
    let rows = [order, fill];
    let chunks = tape::chunks(
        &frame(),
        &Tick {
            at_ms: 333_000,
            previous_ms: Some(330_000),
            rows: &rows,
            moves: &moves,
        },
    );
    assert_eq!(chunks.len(), 1);
    let c = &chunks[0].context;
    assert_eq!(c[0], 2.0);
    assert_eq!(c[1], 6.0);
    assert!((c[2] - (267_000.0 / 540_000.0) as f32).abs() < 1e-7);
    assert_eq!(c[3], 3.0);
    assert_eq!(c[4], 2.0);
    assert_eq!((c[5], c[6], c[7], c[8], c[9]), (0.0, 0.0, 1.0, 3.0, 0.0));
    assert_eq!(c[15], 0.275);
    // Unused rows are all zero.
    assert!(
        chunks[0].tape[2 * READER_ROW_LEN..]
            .iter()
            .all(|&v| v == 0.0)
    );
}

#[test]
fn a_slice_is_cut_in_chunks_of_128_and_past_512_the_oldest_drop() {
    assert_eq!(tape::plan(0), (0, 1));
    assert_eq!(tape::plan(128), (0, 1));
    assert_eq!(tape::plan(129), (0, 2));
    assert_eq!(tape::plan(512), (0, 4));
    assert_eq!(tape::plan(700), (188, 4));
    let rows: Vec<Row> = (0..700)
        .map(|i| Row {
            id: i + 1,
            at_ms: 1000 + i,
            kind: RowKind::Order,
            company: (i % 6) as usize,
            side: 1,
            price: 100.0,
            size: 5.0,
            trader: 1 + i as u32,
            counter: None,
            filled: 1.0,
        })
        .collect();
    let chunks = tape::chunks(
        &frame(),
        &Tick {
            at_ms: 2000,
            previous_ms: None,
            rows: &rows,
            moves: &[0.0; COMPANIES],
        },
    );
    assert_eq!(chunks.len(), 4);
    for (i, chunk) in chunks.iter().enumerate() {
        assert_eq!(chunk.rows, READER_TAPE_ROWS);
        assert_eq!(chunk.context[5], 188.0);
        assert_eq!(chunk.context[6], i as f32);
        assert_eq!(chunk.context[7], 4.0);
        assert_eq!(chunk.context[9], if i == 0 { 1.0 } else { 0.0 });
    }
    // The first kept row is the 189th, oldest first.
    assert_eq!(chunks[0].tape[7], 189.0);
    assert_eq!(
        chunks[3].tape[(READER_TAPE_ROWS - 1) * READER_ROW_LEN + 7],
        700.0
    );
    // A tick with no rows still makes one call.
    let empty = tape::chunks(
        &frame(),
        &Tick {
            at_ms: 2000,
            previous_ms: Some(1000),
            rows: &[],
            moves: &[0.0; COMPANIES],
        },
    );
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].rows, 0);
}

#[test]
fn files_travel_as_base64_of_their_bytes() {
    let mut file = [0.0f32; READER_FILE_LEN];
    file[3] = 0.25;
    file[255] = -1.5;
    let bytes = tape::file_bytes(&file);
    assert_eq!(bytes.len(), 1024);
    let text = tape::base64(&bytes);
    assert_eq!(tape::unbase64(&text).unwrap(), bytes);
    assert_eq!(tape::file_from_bytes(&bytes), Some(file));
    assert_eq!(tape::base64(b"ab"), "YWI=");
    assert_eq!(tape::base64(b"abc"), "YWJj");
}

// ---- The entry ------------------------------------------------------------------------------

fn uploaded(name: &str, bytes: impl Into<Vec<u8>>) -> EntryDraft {
    EntryDraft::default().with_file(FileData::from_bytes("reader", name, bytes))
}

fn check_names(m: &TestMatch) -> Vec<(String, CheckStatus, String)> {
    m.checks()
        .into_iter()
        .map(|(seat, check)| {
            let name = check
                .detail
                .as_deref()
                .and_then(|d| d.split(':').next())
                .unwrap_or("")
                .to_string();
            (seat, check.status, name)
        })
        .collect()
}

#[test]
fn the_entry_check_names_its_errors() {
    let flow = super::house::house("flow_reader").unwrap().bytes.to_vec();
    let mut big = flow.clone();
    big.resize(300 * 1024, 0);
    let m = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .loader(Runner::steady())
        .seat("Fine", uploaded("flow.onnx", flow.clone()))
        .seat("Big", uploaded("big.onnx", big))
        .seat("Text", uploaded("notes.onnx", "not a model at all"))
        .seat(
            "Trader",
            uploaded(
                "hold.onnx",
                include_bytes!("../../../botshot-runner/samples/hold.onnx").to_vec(),
            ),
        )
        .house("House", "whale_watcher")
        .seat("Empty", EntryDraft::default());
    let checks = check_names(&m);
    let by_seat: BTreeMap<&str, (&CheckStatus, &str)> = checks
        .iter()
        .map(|(seat, status, name)| (seat.as_str(), (status, name.as_str())))
        .collect();
    assert_eq!(by_seat["s1"].0, &CheckStatus::Passed);
    assert_eq!(by_seat["s2"].1, "over_cap");
    assert_eq!(by_seat["s3"].1, "not_a_model");
    assert_eq!(by_seat["s4"].1, "bad_contract");
    assert_eq!(by_seat["s5"].0, &CheckStatus::Passed);
    assert_eq!(by_seat["s6"].1, "no_reader");
    let detail = m.checks()[3].1.detail.clone().unwrap();
    assert!(
        detail.contains("tape") || detail.contains("observation"),
        "{detail}"
    );
    let summaries: Vec<String> = m.checks().iter().map(|(_, c)| c.summary.clone()).collect();
    assert!(summaries[0].starts_with("Reader · "), "{summaries:?}");
    assert_eq!(summaries[4], "House: Whale watcher");

    for (words, name) in [
        (
            "not pure: qualification call 10 of 300 gave two files",
            "not_pure",
        ),
        (
            "qualification call 3 of 300 gave no file: no answer within 20 ms",
            "slow",
        ),
    ] {
        let m = TestMatch::new(PaperTrail)
            .preset("quick_test")
            .loader(Arc::new(Refusing(words)))
            .seat("A", uploaded("flow.onnx", flow.clone()));
        let (_, status, got) = &check_names(&m)[0];
        assert_eq!(status, &CheckStatus::Failed);
        assert_eq!(got, name, "{words}");
    }
    // No loader: the server cannot run readers.
    let m = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .seat("A", uploaded("flow.onnx", flow));
    assert_eq!(check_names(&m)[0].2, "no_runner");
}

#[test]
fn every_house_reader_is_in_the_manifest_qualifies_and_fits_the_cap() {
    let manifest: Value =
        serde_json::from_str(include_str!("house/manifest.json")).expect("the manifest parses");
    for house in super::house::HOUSES {
        let entry = &manifest["readers"][house.id];
        assert_eq!(entry["bytes"], house.bytes.len(), "{}", house.id);
        assert_eq!(
            entry["sha256"],
            tape::sha256_hex(house.bytes),
            "{}",
            house.id
        );
        assert!(house.bytes.len() as u64 <= super::settings::DEFAULT_MAX_MODEL_BYTES);
        botshot_runner::qualify_reader(house.bytes, Duration::from_secs(10))
            .unwrap_or_else(|e| panic!("{}: {e}", house.id));
    }
    // The prior's answer is all zeros, which reads as the prior.
    let prior = botshot_runner::load_reader(
        super::house::house("prior").unwrap().bytes,
        Duration::from_secs(10),
    )
    .unwrap();
    let mut file = [0.0f32; READER_FILE_LEN];
    file[60] = 3.0;
    let out = prior
        .read(&[1.0; READER_TAPE_LEN], &[1.0; READER_CONTEXT_LEN], &file)
        .unwrap();
    assert!(out.iter().all(|&v| v == 0.0));
}

#[test]
fn the_settings_hold_their_rules_and_the_blockers_want_two_readers() {
    let info = PaperTrail.info(&TestMatch::new(PaperTrail).env().clone());
    assert_eq!(info.seats.min, 2);
    assert_eq!(info.seats.max, 8);
    let presets: Vec<&str> = info.presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(presets, ["show", "demo", "quick_test"]);
    for preset in &info.presets {
        let rules = super::settings::Rules::read(
            &super::settings::check(&preset.settings).expect("presets pass their own check"),
        );
        let expected = match preset.id.as_str() {
            "show" => 3_660_000,
            "demo" => 450_000,
            _ => 55_000,
        };
        assert_eq!(rules.show_ms(), expected, "{}", preset.id);
    }
    let mut raw = info.presets[2].settings.clone();
    raw.insert("call_ms".into(), json!(1100));
    assert!(
        super::settings::check(&raw)
            .unwrap_err()
            .contains("multiple")
    );
    let mut raw = info.presets[2].settings.clone();
    raw.insert("choose_s".into(), json!(10));
    assert!(super::settings::check(&raw).unwrap_err().contains("half"));

    let one = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .loader(Runner::steady())
        .house("Prior", "prior")
        .empty_seat("Late");
    let blockers = one.blockers();
    assert!(
        blockers.iter().any(|b| b.contains("No reader yet: Late")),
        "{blockers:?}"
    );
    let alone = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .house("Prior", "prior");
    assert!(alone.blockers()[0].contains("two readers"));
}

// ---- Whole stages ---------------------------------------------------------------------------

#[test]
fn quick_test_plays_to_the_end() {
    let out = game("quick_test", 7).spectator("ada").spectator("bo").run();
    let stage = &out.stages[0];
    assert_eq!(
        stage.records_of("pt.round").len(),
        3,
        "warm-up and two rounds"
    );
    assert!(!stage.records_of("pt.tape").is_empty());
    assert_eq!(out.results[0].rows.len(), 5);
    assert_eq!(out.standings.len(), 5);
    ledger_held(stage);
    commitments_open(stage, 1);
    // A seat with the prior scores exactly zero every round.
    let prior = out.results[0]
        .rows
        .iter()
        .find(|r| r.seat_id == "s1")
        .unwrap();
    assert_eq!(prior.detail["round_scores"], json!([0.0, 0.0]));
    // Every case file is 1,024 bytes; every call is logged with its digests.
    for case in public_frames(stage, "pt.case") {
        for file in case["files"].as_object().unwrap().values() {
            assert_eq!(tape::unbase64(file.as_str().unwrap()).unwrap().len(), 1024);
        }
    }
    for call in public_frames(stage, "pt.call") {
        for calls in call["calls"].as_object().unwrap().values() {
            for c in calls.as_array().unwrap() {
                assert_eq!(c["status"], "ok");
                assert_eq!(c["input_sha256"].as_str().unwrap().len(), 64);
            }
        }
    }
    // The drawn are people first: one spectator per round, never the same twice running.
    let drawn: Vec<Value> = public_frames(stage, "pt.lottery_open")
        .iter()
        .map(|o| o["value"]["insiders"][0].clone())
        .collect();
    assert_eq!(drawn.len(), 2);
    assert!(drawn.iter().all(|d| d["kind"] == "person"));
    assert_ne!(drawn[0]["trader"], drawn[1]["trader"]);
    // Nobody chose, so both were chosen for.
    for commit in public_frames(stage, "pt.choice_commit") {
        assert_eq!(commit["by"], "auto");
    }
    let end = stage.events(&Viewer::Public);
    assert_eq!(end.last().unwrap().kind, "stage_ended");
    assert!(end.iter().any(|e| e.kind == "round_scored"));
    // The final screen is drawn from the document alone: it still holds the last round's
    // answers, and the sizes a tap may send.
    let public = stage.view(&Viewer::Public).public;
    assert_eq!(public["clock"]["phase"], "over");
    assert_eq!(public["reveal"]["round"], 2);
    assert_eq!(public["reveal"]["outcomes"].as_array().unwrap().len(), 6);
    assert_eq!(public["sizes"], json!([5.0, 20.0, 50.0]));
    // Numbers after the first word of a line are spelled in lower case.
    let texts: Vec<&str> = end.iter().map(|e| e.text.as_str()).collect();
    assert!(texts.contains(&"Five readers, six companies, two rounds."));
    assert!(texts.contains(&"Round 1: one insider drawn."));
}

#[test]
fn a_demo_with_a_crowd_busts_and_pays_the_pot() {
    // Seed found to bust a simulated insider; the test then checks what a bust does.
    let mut m = short_demo(3);
    for name in ["ada", "bo", "cy", "di", "ed", "flo"] {
        m = m.spectator(name);
    }
    // People trade now and then, so they are eligible and in line for the pot.
    for (i, id) in ["c1", "c2", "c3", "c4", "c5", "c6"].iter().enumerate() {
        for k in 0..12u64 {
            let at = 1000 + i as u64 * 700 + k * 6_000;
            let side = if (k + i as u64).is_multiple_of(2) {
                "buy"
            } else {
                "sell"
            };
            m = m.act(
                0,
                at,
                spectator(id),
                json!({"type": "trade", "company": COMPANY_LIST[(i + k as usize) % 6].ticker,
                       "side": side, "size": 5}),
            );
        }
    }
    let out = m.run();
    let stage = &out.stages[0];
    ledger_held(stage);
    commitments_open(stage, 2);
    let busts = public_frames(stage, "pt.bust");
    assert!(!busts.is_empty(), "seed 3 should bust somebody");
    let reveals = public_frames(stage, "pt.reveal");
    for bust in &busts {
        let reveal = reveals
            .iter()
            .find(|r| r["round"] == bust["round"])
            .unwrap();
        let c = bust["company"].as_u64().unwrap() as usize;
        // The jump is in fair value already: the close is fair_end, on the cent grid.
        assert_eq!(reveal["applied"][c], 0.0);
        let fair = reveal["fair_end"][c].as_f64().unwrap();
        assert_eq!(
            reveal["closes"][c].as_f64().unwrap(),
            (fair * 100.0).round() / 100.0
        );
        // The bust is the first tick at which the window reached the hold.
        let ticks = bust["ticks"].as_array().unwrap();
        let first = ticks[0][0].as_u64().unwrap();
        let last = ticks.last().unwrap()[0].as_u64().unwrap();
        assert_eq!(bust["at_ms"].as_u64().unwrap(), last);
        assert!(last - first >= 4000);
        assert!(last - first < 4000 + 2000);
        let threshold = super::settings::presets()
            .into_iter()
            .find(|p| p.id == "demo")
            .unwrap()
            .settings["bust_threshold"]
            .as_f64()
            .unwrap();
        for t in ticks {
            assert!(t[1].as_f64().unwrap() >= threshold);
        }
        // Its choice opened at the bust, before the reveal.
        let open = stage
            .records
            .iter()
            .find(|r| {
                r.kind == "pt.choice_open"
                    && r.body["round"] == bust["round"]
                    && r.body["slot"] == bust["slot"]
            })
            .unwrap();
        let reveal_at = stage
            .records
            .iter()
            .find(|r| r.kind == "pt.reveal" && r.body["round"] == bust["round"])
            .unwrap()
            .at_ms;
        assert!(open.at_ms < reveal_at);
    }
    // Forfeits went to the pot and the pot's shares recompute to the hundredth.
    let mut left = 0.0;
    for reveal in &reveals {
        let forfeited: f64 = reveal["forfeits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["forfeit"].as_f64().unwrap())
            .sum();
        let pot = &reveal["pot"];
        let to = pot["to"].as_u64().unwrap() as usize;
        let (each, rest) = score::pot_shares(left + forfeited, to);
        if to > 0 {
            assert_eq!(pot["each"].as_f64().unwrap(), each);
            assert_eq!(pot["left"].as_f64().unwrap(), rest);
        }
        left = pot["left"].as_f64().unwrap();
    }
    let events = stage.events(&Viewer::Public);
    let busted = events.iter().filter(|e| e.kind == "busted").count();
    assert_eq!(busted, busts.len());
    for e in events.iter().filter(|e| e.kind == "busted") {
        assert!(
            e.data.get("trader").is_none(),
            "a bust does not name the insider"
        );
    }
    let summary = &out.results[0].summary;
    assert_eq!(summary["insiders"]["busted"], busts.len());
    assert_eq!(summary["ledger_ok"], true);
}

#[test]
fn a_drawn_spectator_chooses_and_every_choose_error_is_named() {
    let mut m = game("quick_test", 11)
        .spectator("ada")
        .spectator("bo")
        .spectator("cy");
    for id in ["c1", "c2", "c3"] {
        // Round 1 starts at 5 s and the choice closes at 9 s.
        for c in COMPANY_LIST {
            m = m.act(
                0,
                5_500,
                spectator(id),
                json!({"type": "choose", "company": c.ticker, "event": "bogus"}),
            );
        }
        for c in COMPANY_LIST {
            m = m.act(
                0,
                6_000,
                spectator(id),
                json!({"type": "choose", "company": c.ticker, "event": "merger"}),
            );
        }
        m = m.act(
            0,
            6_100,
            spectator(id),
            json!({"type": "choose", "company": "ZZZZ", "event": "merger"}),
        );
        // Round 2 starts at 30 s; nobody chooses, and at 34 s it is too late; at 36 s, with the
        // choice made for it, it is still too late, not already chosen.
        for at in [34_000, 36_000] {
            m = m.act(
                0,
                at,
                spectator(id),
                json!({"type": "choose", "company": "HALO", "event": "recall"}),
            );
        }
    }
    let out = m.run();
    let stage = &out.stages[0];
    let opens = public_frames(stage, "pt.lottery_open");
    let code_of = |round: usize| {
        opens[round]["value"]["insiders"][0]["trader"]
            .as_u64()
            .unwrap()
    };
    let origins = stage.records_of("pt.origins");
    let spectator_of = |code: u64| {
        origins.iter().find(|o| o["trader"] == code).unwrap()["spectator_id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let first = spectator_of(code_of(0));
    let second = spectator_of(code_of(1));
    let mine = answers(stage, &spectator(&first), "choose");
    // Four off-list companies and two on it with a bad event; then the first on the list is
    // taken; then an unknown company after choosing, and in round 2 not an insider.
    let bad_events = mine[..6].iter().filter(|a| *a == "unknown_event").count();
    assert_eq!(bad_events, 2, "{mine:?}");
    assert_eq!(
        mine[..6]
            .iter()
            .filter(|a| *a == "not_on_shortlist")
            .count(),
        4
    );
    // Once chosen, every later choice is refused as already made, on the list or off it.
    let ok = mine[6..12]
        .iter()
        .position(|a| a == "ok")
        .expect("one choice is taken")
        + 6;
    assert!(
        mine[6..ok].iter().all(|a| a == "not_on_shortlist"),
        "{mine:?}"
    );
    assert!(
        mine[ok + 1..12].iter().all(|a| a == "already_chosen"),
        "{mine:?}"
    );
    assert_eq!(mine[12], "already_chosen");
    assert_eq!(mine[13], "not_insider");
    assert_eq!(mine[14], "not_insider");
    let theirs = answers(stage, &spectator(&second), "choose");
    assert_eq!(
        theirs[13..],
        ["choose_closed", "choose_closed"],
        "{theirs:?}"
    );
    assert!(theirs[..13].iter().all(|a| a == "not_insider"));
    let commits = public_frames(stage, "pt.choice_commit");
    assert_eq!(commits[0]["by"], "person");
    assert_eq!(commits[1]["by"], "auto");
    commitments_open(stage, 1);
    // The private event went to the drawn spectator alone.
    let told = stage.events(&Viewer::Spectator(first.clone()));
    assert!(
        told.iter()
            .any(|e| e.kind == "you_are_insider" && e.private)
    );
    let public = stage.events(&Viewer::Public);
    assert!(!public.iter().any(|e| e.kind == "you_are_insider"));
    assert_eq!(
        public.iter().filter(|e| e.kind == "insider_chosen").count(),
        2
    );
}

#[test]
fn a_copy_of_a_house_reader_ranks_below_it_whatever_the_seat_order() {
    // The copy sits first, so seat order would put it on top; it reads exactly as the house
    // seat does and ties it to the last decimal.
    let flow = super::house::house("flow_reader").unwrap().bytes;
    let out = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .seed(5)
        .loader(Runner::steady())
        .seat("Fixer", uploaded("flow_reader.onnx", flow.to_vec()))
        .house("Flow reader", "flow_reader")
        .house("Prior", "prior")
        .run();
    let rows = &out.results[0].rows;
    let row = |id: &str| rows.iter().find(|r| r.seat_id == id).unwrap();
    let (copy, house) = (row("s1"), row("s2"));
    assert_eq!(copy.score, house.score, "the copy plays the same file");
    assert_eq!(copy.rank.unwrap(), house.rank.unwrap() + 1, "{rows:?}");
    assert_eq!(copy.detail["tie"]["by"], "copy");
    assert_eq!(house.detail["tie"]["by"], "original");
    assert_eq!(copy.detail["tie"]["with"], json!(["s2"]));
    let events = out.stages[0].events(&Viewer::Public);
    let ruling = events
        .iter()
        .find(|e| e.kind == "ruling" && e.data["copies"] == json!(["s1"]))
        .expect("the tie is announced");
    assert!(ruling.text.contains("house's own file"), "{}", ruling.text);
    // The live board already shows them in that order.
    let board = out.stages[0].view(&Viewer::Public).public["board"].clone();
    let at = |id: &str| {
        board
            .as_array()
            .unwrap()
            .iter()
            .position(|b| b["seat_id"] == id)
    };
    assert!(at("s2") < at("s1"));
}

#[test]
fn ties_that_are_not_copies_are_drawn_and_shown() {
    // Two uploads of the same file with no house seat of it: neither copies a seated house
    // reader, so the draw decides, and both rows say so.
    let flow = super::house::house("flow_reader").unwrap().bytes;
    let out = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .seed(5)
        .loader(Runner::steady())
        .seat("First", uploaded("a.onnx", flow.to_vec()))
        .seat("Second", uploaded("b.onnx", flow.to_vec()))
        .house("Prior", "prior")
        .run();
    let rows = &out.results[0].rows;
    for id in ["s1", "s2"] {
        let r = rows.iter().find(|r| r.seat_id == id).unwrap();
        assert_eq!(r.detail["tie"]["by"], "draw", "{rows:?}");
    }
}

/// Every patch before a round's reveal, for every tier, carries nothing that names who was drawn,
/// a shortlist, a choice or a score, except to the insider.
#[test]
fn what_is_hidden_stays_hidden_until_the_reveal() {
    let mut m = game("quick_test", 5)
        .spectator("ada")
        .spectator("bo")
        .spectator("cy");
    for (i, id) in ["c1", "c2", "c3"].iter().enumerate() {
        for k in 0..8u64 {
            m = m.act(
                0,
                1000 + i as u64 * 300 + k * 2_500,
                spectator(id),
                json!({"type": "trade", "company": COMPANY_LIST[(k as usize + i) % 6].ticker,
                       "side": if k % 2 == 0 { "buy" } else { "sell" }, "size": 5}),
            );
        }
    }
    let out = m.run();
    let stage = &out.stages[0];
    let reveal_at: Vec<u64> = stage
        .records
        .iter()
        .filter(|r| r.kind == "pt.reveal")
        .map(|r| r.at_ms)
        .collect();
    let opens = public_frames(stage, "pt.lottery_open");
    let origins = stage.records_of("pt.origins");
    for (round, open) in opens.iter().enumerate() {
        let start = stage
            .records
            .iter()
            .filter(|r| r.kind == "pt.round")
            .nth(round + 1)
            .unwrap()
            .at_ms;
        let end = reveal_at[round];
        let code = open["value"]["insiders"][0]["trader"].as_u64().unwrap();
        let code_text = code_text(code as u32);
        let insider = origins
            .iter()
            .find(|o| o["trader"] == code)
            .map(|o| o["spectator_id"].as_str().unwrap().to_string());
        // Records written in the round before its reveal.
        for r in stage
            .records
            .iter()
            .filter(|r| r.at_ms >= start && r.at_ms < end && r.visibility == Visibility::Public)
        {
            match r.kind.as_str() {
                "pt.lottery_commit" => {
                    let keys: BTreeSet<&str> = r
                        .body
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(String::as_str)
                        .collect();
                    assert_eq!(keys, BTreeSet::from(["round", "commitment"]));
                }
                "pt.choice_commit" => {
                    assert!(r.body.get("company").is_none() && r.body.get("event").is_none());
                }
                "pt.score" | "pt.lottery_open" | "pt.bust" => {
                    panic!("{} before the reveal", r.kind)
                }
                "pt.tape" | "pt.call" | "pt.case" | "pt.round" => {}
                "doc_event" => {
                    assert!(!r.body.to_string().contains(&code_text), "{}", r.body);
                    let kind = r.body["event"]["kind"].as_str().unwrap_or("");
                    assert!(!["reveal", "round_scored", "you_are_insider"].contains(&kind));
                }
                "pt.choice_open" => panic!("a choice opened with no bust"),
                other => panic!("unexpected public frame {other}"),
            }
        }
        // Every tier's patches in the round before the reveal.
        for patch in stage
            .patches
            .iter()
            .filter(|p| p.clock_ms > start && p.clock_ms < end)
        {
            if let Some(update) = patch.cut(&Viewer::Public) {
                if let Some(public) = &update.public {
                    assert!(public["reveal"].is_null());
                    let mut without_tape = public.clone();
                    without_tape["tape"] = Value::Null;
                    let text = without_tape.to_string();
                    assert!(!text.contains(&code_text), "public names {code_text}");
                    for seat in public["seats"].as_array().unwrap() {
                        assert_eq!(seat["round_scores"].as_array().unwrap().len(), round);
                    }
                    let insiders: BTreeSet<&str> = public["insiders"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(String::as_str)
                        .collect();
                    assert_eq!(insiders, BTreeSet::from(["count", "chosen", "busted"]));
                }
                for event in update.events.iter().flatten() {
                    assert!(!event.text.contains(&code_text), "{}", event.text);
                    assert!(
                        !event
                            .data
                            .to_string()
                            .contains(&format!("\"trader\":{code}"))
                    );
                    assert!(!["reveal", "round_scored"].contains(&event.kind.as_str()));
                }
            }
            for id in ["c1", "c2", "c3"] {
                let Some(update) = patch.cut(&Viewer::Spectator(id.into())) else {
                    continue;
                };
                if let Some(mine) = &update.mine {
                    if insider.as_deref() == Some(id) {
                        assert!(mine["insider"].is_object());
                    } else {
                        assert!(mine["insider"].is_null(), "{id} is told of an insider");
                        assert!(!mine.to_string().contains(&code_text));
                    }
                }
                for event in update.events.iter().flatten() {
                    if insider.as_deref() != Some(id) {
                        assert_ne!(event.kind, "you_are_insider");
                    }
                }
            }
            for (seat, _) in HOUSES.iter().enumerate() {
                let id = format!("s{}", seat + 1);
                if let Some(update) = patch.cut(&Viewer::Seat(id.clone()))
                    && let Some(mine) = &update.mine
                {
                    let keys: BTreeSet<&str> = mine
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(String::as_str)
                        .collect();
                    assert_eq!(keys, BTreeSet::from(["seat_id", "timing", "last"]));
                }
            }
        }
    }
}

/// The frames of one kind as text, less the measured call times, which are the one thing a
/// machine is allowed to change.
fn frames_of(stage: &StageRun, kind: &str) -> Vec<String> {
    stage
        .records
        .iter()
        .filter(|r| r.kind == kind)
        .map(|r| {
            let mut body = r.body.clone();
            if let Some(calls) = body.get_mut("calls").and_then(Value::as_object_mut) {
                for list in calls.values_mut() {
                    for call in list.as_array_mut().into_iter().flatten() {
                        call.as_object_mut().map(|c| c.remove("micros"));
                    }
                }
            }
            body.to_string()
        })
        .collect()
}

fn scripted(seed: u64) -> TestMatch {
    let mut m = game("quick_test", seed).spectator("ada").spectator("bo");
    for k in 0..10u64 {
        m = m.act(
            0,
            700 + k * 4_100,
            spectator(if k % 2 == 0 { "c1" } else { "c2" }),
            json!({"type": "trade", "company": COMPANY_LIST[k as usize % 6].ticker,
                   "side": if k % 3 == 0 { "sell" } else { "buy" }, "size": 20}),
        );
    }
    m.act(
        0,
        6_000,
        spectator("c1"),
        json!({"type": "choose", "company": "HALO", "event": "ipo_filing"}),
    )
    .act(
        0,
        6_000,
        spectator("c2"),
        json!({"type": "choose", "company": "VOLT", "event": "recall"}),
    )
}

#[test]
fn a_match_is_determined_by_its_seed_entries_and_actions() {
    let a = scripted(21).run();
    let b = scripted(21).run();
    for kind in ["pt.tape", "pt.case", "pt.score", "pt.call", "pt.reveal"] {
        let (x, y) = (frames_of(&a.stages[0], kind), frames_of(&b.stages[0], kind));
        assert!(!x.is_empty(), "{kind}");
        assert_eq!(x, y, "{kind} differs between two runs");
    }
    let c = scripted(22).run();
    assert_ne!(
        frames_of(&a.stages[0], "pt.tape"),
        frames_of(&c.stages[0], "pt.tape")
    );
}

#[test]
fn a_pause_holds_the_clock_and_changes_nothing() {
    let plain = scripted(4).run();
    let paused = scripted(4).pause_at(0, 12_000).pause_at(0, 31_000).run();
    for kind in ["pt.tape", "pt.case", "pt.score"] {
        assert_eq!(
            frames_of(&plain.stages[0], kind),
            frames_of(&paused.stages[0], kind),
            "{kind}"
        );
    }
}

#[test]
fn a_cancelled_stage_is_voided_and_runs_again() {
    let out = game("quick_test", 8).cancel_at(0, 12_000).run();
    // The host runs it again after the cancel; the second run finishes.
    assert!(
        out.stages.iter().any(|s| s.end.is_none()),
        "a run was cancelled"
    );
    let finished = out.stages.iter().find(|s| s.end.is_some()).unwrap();
    assert_eq!(finished.records_of("pt.reveal").len(), 2);
    assert_eq!(out.results.iter().filter(|r| !r.voided).count(), 1);
}

#[test]
fn the_organizer_ends_a_round_forfeits_and_disqualifies() {
    // Codes are dealt at stage start, so a first run tells the second whose code to forfeit.
    let probe = game("quick_test", 13)
        .spectator("ada")
        .spectator("bo")
        .run();
    let code = probe.stages[0].records_of("pt.origins")[0]["trader"]
        .as_u64()
        .unwrap();
    let m = game("quick_test", 13)
        .spectator("ada")
        .spectator("bo")
        .act(
            0,
            1_000,
            spectator("c1"),
            json!({"type": "trade", "company": "HALO", "side": "buy", "size": 50}),
        )
        .act(0, 1_100, Actor::Organizer, json!({"type": "end_round"}))
        .act(
            0,
            1_200,
            Actor::Organizer,
            json!({"type": "forfeit", "trader": code, "reason": "x"}),
        )
        .act(
            0,
            1_300,
            Actor::Organizer,
            json!({"type": "forfeit", "trader": "#99999", "reason": "x"}),
        )
        .act(
            0,
            1_400,
            Actor::Organizer,
            json!({"type": "ruling", "text": "  "}),
        )
        .act(
            0,
            1_500,
            Actor::Organizer,
            json!({"type": "ruling", "text": "Play on.", "seat_id": "s2"}),
        )
        .act(
            0,
            1_600,
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s9", "reason": "x"}),
        )
        .act(
            0,
            6_000,
            spectator("c1"),
            json!({"type": "trade", "company": "HALO", "side": "buy", "size": 50}),
        )
        .act(
            0,
            6_100,
            Actor::Organizer,
            json!({"type": "forfeit", "trader": format!("#{code:04}"), "reason": "a known cheat"}),
        )
        .act(0, 8_000, Actor::Organizer, json!({"type": "end_round"}))
        .act(
            0,
            8_100,
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s4", "reason": "x"}),
        )
        .act(
            0,
            8_200,
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s4", "reason": "x"}),
        )
        .act(
            0,
            8_300,
            Actor::Seat("s1".into()),
            json!({"type": "trade", "company": "HALO", "side": "buy", "size": 5}),
        )
        .act(
            0,
            8_400,
            spectator("c2"),
            json!({"type": "ruling", "text": "mine"}),
        );
    let out = m.run();
    let stage = &out.stages[0];
    let names: Vec<String> = stage
        .replies
        .iter()
        .map(|r| match &r.result {
            Ok(_) => "ok".into(),
            Err((_, m)) => m.split(':').next().unwrap().to_string(),
        })
        .collect();
    assert_eq!(
        names,
        [
            "ok",
            "not_trading",
            "not_trading",
            "unknown_trader",
            "bad_text",
            "ok",
            "unknown_seat",
            "ok",
            "ok",
            "ok",
            "ok",
            "seat_out",
            "forbidden",
            "forbidden"
        ]
    );
    // end_round at 8 s ends round 1's trading there and then.
    let end_at = stage.replies[9].result.as_ref().unwrap()["at_ms"]
        .as_u64()
        .unwrap();
    assert_eq!(end_at, 8_000);
    let reveal = stage
        .records
        .iter()
        .find(|r| r.kind == "pt.reveal")
        .unwrap();
    assert_eq!(reveal.at_ms, end_at);
    let forfeits = reveal.body["forfeits"].as_array().unwrap();
    assert!(
        forfeits
            .iter()
            .any(|f| f["trader"] == code && f["by"] == "organizer")
    );
    // The disqualified seat is out of the pool and ranked last.
    let rows = &out.results[0].rows;
    assert_eq!(rows.last().unwrap().seat_id, "s4");
    assert!(rows.last().unwrap().eliminated);
    assert!(
        stage
            .events(&Viewer::Public)
            .iter()
            .any(|e| e.kind == "eliminated")
    );
    ledger_held(stage);
}

#[test]
fn trades_are_capped_rate_limited_and_refused_by_name() {
    let mut m = game("quick_test", 17)
        .spectator("ada")
        .spectator("bo")
        .spectator("cy");
    let trade = |company: &str, side: &str, size: u64| json!({"type": "trade", "company": company, "side": side, "size": size});
    m = m
        .act(0, 500, spectator("c1"), trade("ORCA", "buy", 50))
        .act(0, 600, spectator("c1"), trade("ORCA", "buy", 50))
        .act(0, 700, spectator("c1"), trade("NOPE", "buy", 5))
        .act(0, 800, spectator("c1"), trade("HALO", "buy", 7))
        .act(
            0,
            900,
            spectator("c1"),
            json!({"type": "close", "company": "KITE"}),
        )
        .act(
            0,
            1_000,
            spectator("c1"),
            json!({"type": "close", "company": "ORCA"}),
        )
        .act(0, 1_100, spectator("c2"), trade("VOLT", "buy", 50))
        .act(0, 1_200, spectator("c2"), trade("VOLT", "buy", 50))
        .act(0, 1_300, spectator("c2"), trade("ORCA", "buy", 50))
        .act(0, 26_000, spectator("c1"), trade("HALO", "buy", 5))
        .act(
            0,
            3_000,
            spectator("c3"),
            json!({"type": "opt_out", "out": true}),
        );
    for k in 0..11u64 {
        m = m.act(
            0,
            2_000 + k,
            spectator("c3"),
            trade("HALO", if k % 2 == 0 { "buy" } else { "sell" }, 5),
        );
    }
    let out = m.run();
    let stage = &out.stages[0];
    let c1 = answers(stage, &spectator("c1"), "trade");
    assert_eq!(
        c1,
        [
            "ok",
            "over_cap",
            "unknown_company",
            "bad_size",
            "market_closed"
        ]
    );
    assert_eq!(answers(stage, &spectator("c1"), "close"), ["flat", "ok"]);
    assert_eq!(
        answers(stage, &spectator("c2"), "trade"),
        ["ok", "ok", "insufficient"]
    );
    let c3 = answers(stage, &spectator("c3"), "trade");
    assert_eq!(c3.iter().filter(|a| *a == "ok").count(), 10);
    assert_eq!(c3.last().unwrap(), "rate_limited");
    assert_eq!(answers(stage, &spectator("c3"), "opt_out"), ["ok"]);
    // The refusals that carry data reach the spectator alone.
    let rejected: Vec<String> = stage
        .events(&Viewer::Spectator("c1".into()))
        .iter()
        .filter(|e| e.kind == "trade_rejected")
        .map(|e| e.data["reason"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(rejected, ["over_cap"]);
    let over = stage
        .events(&Viewer::Spectator("c1".into()))
        .into_iter()
        .find(|e| e.kind == "trade_rejected")
        .unwrap();
    assert_eq!(over.data["max_lots"], 33);
    let limited = stage
        .events(&Viewer::Spectator("c3".into()))
        .into_iter()
        .find(|e| e.kind == "trade_rejected")
        .unwrap();
    assert!(limited.data["retry_in_ms"].as_u64().unwrap() > 9_000);
    // The opted-out spectator is never drawn.
    let c3_code = stage.records_of("pt.origins")[2]["trader"].clone();
    for open in public_frames(stage, "pt.lottery_open") {
        for i in open["value"]["insiders"].as_array().unwrap() {
            assert_ne!(i["trader"], c3_code);
        }
    }
    assert_eq!(public_frames(stage, "pt.opt").len(), 1);
    ledger_held(stage);
}

#[test]
fn a_late_call_leaves_the_file_before_it_standing() {
    let m = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .seed(3)
        .loader(Runner::flaky(4))
        .house("Flow", "flow_reader")
        .house("Whale", "whale_watcher");
    let out = m.run();
    let stage = &out.stages[0];
    let calls = public_frames(stage, "pt.call");
    let cases = public_frames(stage, "pt.case");
    let mut late = 0;
    for (i, call) in calls.iter().enumerate() {
        for (seat, list) in call["calls"].as_object().unwrap() {
            let list = list.as_array().unwrap();
            if list.iter().all(|c| c["status"] == "late") && i > 0 {
                late += 1;
                assert_eq!(
                    cases[i]["files"][seat],
                    cases[i - 1]["files"][seat],
                    "tick {i}: a late call changed {seat}'s file"
                );
                assert!(list.iter().all(|c| c["output_sha256"].is_null()));
            }
        }
    }
    assert!(late > 0);
    let row = &out.results[0].rows[0];
    assert!(row.detail["late"].as_u64().unwrap() > 0);
    ledger_held(stage);
}

#[test]
fn a_reader_that_will_not_load_reads_the_prior_out_of_the_pool() {
    let out = TestMatch::new(PaperTrail)
        .preset("quick_test")
        .seed(2)
        .loader(Arc::new(WontLoad))
        .house("Flow", "flow_reader")
        .house("Prior", "prior")
        .run();
    let stage = &out.stages[0];
    let faults: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "model_fault")
        .collect();
    assert_eq!(faults.len(), 2);
    let entries = public_frames(stage, "pt.entries")[0];
    for seat in entries["seats"].as_array().unwrap() {
        assert_eq!(seat["dark"], true);
    }
    for row in &out.results[0].rows {
        assert_eq!(row.score, 0.0);
    }
}

#[test]
fn a_show_spreads_busts_getaways_and_false_alarms_over_its_six_rounds() {
    // The whole show preset with the house readers and the backfill alone: the drama must not
    // all land in one round. Whether the board stays open to the last round depends on the crowd
    // (`paper_trail_sim sweep --preset show --crowd 30`), which this host does not play.
    let out = game("show", 1).run();
    let stage = &out.stages[0];
    ledger_held(stage);
    let events = stage.events(&Viewer::Public);
    let at = |kind: &str, round: u64| {
        events
            .iter()
            .find(|e| e.kind == kind && e.data["round"].as_u64() == Some(round))
            .map(|e| e.at_ms)
            .unwrap()
    };
    let reveals = public_frames(stage, "pt.reveal");
    assert_eq!(reveals.len(), 6);
    let (mut with_bust, mut with_getaway, mut with_false_alarm) = (0, 0, 0);
    for reveal in &reveals {
        let round = reveal["round"].as_u64().unwrap();
        let insiders = reveal["insiders"].as_array().unwrap();
        let busted = insiders.iter().filter(|i| i["busted"] == true).count();
        with_bust += usize::from(busted > 0);
        with_getaway += usize::from(busted < insiders.len());
        let outcomes = reveal["outcomes"].as_array().unwrap();
        let (from, to) = (at("round_started", round), at("reveal", round));
        let false_alarms = events
            .iter()
            .filter(|e| e.kind == "line_crossed" && e.at_ms >= from && e.at_ms <= to)
            .filter(|e| outcomes[e.data["company"].as_u64().unwrap() as usize] != e.data["outcome"])
            .count();
        with_false_alarm += usize::from(false_alarms > 0);
    }
    assert!(with_bust >= 3, "busts in only {with_bust} rounds");
    assert!(with_getaway >= 3, "getaways in only {with_getaway} rounds");
    assert!(
        with_false_alarm >= 4,
        "false alarms in only {with_false_alarm} rounds"
    );
}
