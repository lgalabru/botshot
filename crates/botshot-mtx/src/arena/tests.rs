//! Tests that run real MTX sessions and need to see MTX's own report beside botshot's.
//!
//! They need MTX's data (see [`super::data`]) and fail, saying where they looked, without it.

use std::time::{Duration, Instant};

use botshot_proto::arena::{Actor, Arena, ArenaSpec, Intent, Orders, Urgency};
use mtx_grader::scenario::Scenario;
use mtx_grader::session::SLOTS_PER_STEP;

use super::catalog::CATALOG;
use super::{MtxData, MtxFactory};

fn data() -> MtxData {
    MtxData::locate().unwrap_or_else(|error| {
        panic!(
            "these tests run real MTX sessions and need MTX's data: {error}. Set {} to a \
             checkout of MTX at {}.",
            super::MTX_ROOT_VAR,
            crate::MTX_REV
        )
    })
}

fn spec(scenario: &str, seed: u64) -> ArenaSpec {
    ArenaSpec {
        scenario: scenario.into(),
        seed,
        steps: None,
        start: None,
    }
}

fn target(position: f64, urgency: Urgency) -> Orders {
    Orders {
        intents: vec![Intent::Target { position, urgency }],
    }
}

#[test]
fn every_catalogued_scenario_loads_with_its_listed_length() {
    let data = data();
    for entry in CATALOG {
        let scenario = Scenario::load(&data.scenario(entry.scenario))
            .unwrap_or_else(|e| panic!("{}: {e}", entry.id));
        assert_eq!(
            scenario.duration_slots.div_ceil(SLOTS_PER_STEP),
            u64::from(entry.steps),
            "{}",
            entry.id
        );
        assert!(
            data.snapshot(entry.snapshot)
                .join("surfnet.json.gz")
                .exists(),
            "{}",
            entry.id
        );
    }
}

/// The figures an observation shows are the ones MTX records for the same step: the same
/// meter, read at the same moment, before the turn.
#[test]
fn observations_show_what_mtx_records_at_each_step() {
    let factory = MtxFactory::new(data());
    let mut arena = factory.start_session(&spec("mtx-spcx-dip-5", 7)).unwrap();
    let sheets = [
        target(0.5, Urgency::Aggressive),
        target(0.5, Urgency::Aggressive),
        target(-0.2, Urgency::Normal),
        target(-0.2, Urgency::Normal),
    ];
    let mut seen = Vec::new();
    while let Some(observation) = arena.observe().unwrap() {
        let orders = sheets
            .get(observation.step as usize)
            .cloned()
            .unwrap_or_default();
        arena.act(Actor::Principal, &orders).unwrap();
        arena.release().unwrap();
        seen.push(observation);
    }
    let (report, mtx) = arena.finish_session().unwrap();
    assert_eq!(seen.len(), 5);
    assert_eq!(mtx.timeline.steps.len(), 5);
    assert_eq!(report.info.start_equity, mtx.start_value_usd);
    for (observation, record) in seen.iter().zip(&mtx.timeline.steps) {
        assert_eq!(u64::from(observation.step), record.k);
        assert_eq!(
            observation.market.mark, record.mark_usd,
            "step {}",
            record.k
        );
        assert_eq!(
            observation.account.position, record.position,
            "step {}",
            record.k
        );
        assert_eq!(
            observation.account.equity, record.value_usd,
            "step {}",
            record.k
        );
        assert_eq!(record.answered, Some(true));
    }
    // The trades went through: long at step 1, short by the last step's observation.
    assert_eq!(seen[1].account.position, 35.0);
    assert!(seen[4].account.position < 0.0, "{:?}", seen[4].account);
    assert!(report.audit.passed(), "{:?}", report.audit);
    assert_eq!(report.final_equity, mtx.end_value_usd);
}

/// MTX waits at most 120 seconds for a turn, and for the hello. Run with
/// `cargo test -p botshot-mtx --lib -- --ignored --nocapture held_past`.
#[test]
#[ignore = "waits out MTX's 120-second turn limit: about 2.5 minutes"]
fn held_past_mtxs_limit() {
    let factory = MtxFactory::new(data());
    // A turn held for 125 seconds.
    let mut arena = factory.start_session(&spec("mtx-spcx-dip-5", 1)).unwrap();
    let first = arena.observe().unwrap().unwrap();
    arena.act(Actor::Principal, &Orders::default()).unwrap();
    std::thread::sleep(Duration::from_secs(125));
    arena.release().unwrap();
    let mut steps = vec![first.step];
    while let Some(observation) = arena.observe().unwrap() {
        // Orders sent after the overrun: does MTX take them?
        let receipt = arena
            .act(Actor::Principal, &target(0.1, Urgency::Aggressive))
            .unwrap();
        println!("step {}: {receipt:?}", observation.step);
        arena.release().unwrap();
        steps.push(observation.step);
    }
    let (report, mtx) = arena.finish_session().unwrap();
    println!("held turn: steps observed {steps:?}");
    println!("held turn: MTX's turns {:?}", mtx.turns);
    for record in &mtx.timeline.steps {
        println!(
            "held turn: step {} answered {:?} turn_ms {:?} position {}",
            record.k, record.answered, record.turn_ms, record.position
        );
    }
    println!(
        "held turn: audit {:?}, refused calls {:?}",
        report.audit, mtx.refused_calls
    );
}

/// What a host that answers the hello after MTX's 120 seconds sees.
#[test]
#[ignore = "waits out MTX's 120-second hello limit: about 2.5 minutes"]
fn hello_answered_late() {
    let data = data();
    let entry = super::catalog::find("mtx-spcx-dip-5").unwrap();
    let events = super::session::launch(super::session::Launch {
        scenario: Scenario::load(&data.scenario(entry.scenario)).unwrap(),
        snapshot_dir: data.snapshot(entry.snapshot),
        keys: super::session_keys(1),
    })
    .unwrap();
    let started = Instant::now();
    let stream = match events.recv().unwrap() {
        super::session::Event::Connected(stream, _) => stream,
        super::session::Event::Finished(result) => panic!("{:?}", result.err()),
    };
    std::thread::sleep(Duration::from_secs(125));
    let (mut turns, hello) =
        super::turns::TurnStream::open(stream, Duration::from_secs(5)).unwrap();
    println!("late hello: read after {:?}: {hello:?}", started.elapsed());
    let mut messages = 0;
    while let super::turns::Next::Step(step) = turns.next().unwrap() {
        messages += 1;
        turns.done(step.k).unwrap();
    }
    let report = loop {
        if let super::session::Event::Finished(result) = events.recv().unwrap() {
            break (*result).unwrap();
        }
    };
    println!(
        "late hello: {messages} steps reached the host; MTX's turns {:?}; session took {:?}",
        report.turns,
        started.elapsed()
    );
}

/// The process's peak and current resident memory, in MiB, and the CPU time it has used, in
/// seconds, from `/proc/self`.
fn usage() -> (f64, f64, f64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let kib = |field: &str| -> f64 {
        status
            .lines()
            .find(|line| line.starts_with(field))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|n| n.parse::<f64>().ok())
            .unwrap()
            / 1024.0
    };
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    // Fields after the command name, which is in parentheses: utime and stime are the 12th
    // and 13th, in clock ticks of 1/100 s.
    let after = &stat[stat.rfind(')').unwrap() + 2..];
    let fields: Vec<&str> = after.split_whitespace().collect();
    let ticks: f64 = fields[11].parse::<f64>().unwrap() + fields[12].parse::<f64>().unwrap();
    (kib("VmHWM:"), kib("VmRSS:"), ticks / 100.0)
}

/// Orders that depend on the step alone: a target every step, a quote now and then.
fn busy(step: u32) -> Orders {
    match step % 10 {
        3 => Orders {
            intents: vec![Intent::Quote {
                bid_bps: 20.0,
                ask_bps: 20.0,
                size: 0.1,
            }],
        },
        6 => Orders {
            intents: vec![
                Intent::CancelAll,
                Intent::Target {
                    position: -0.3,
                    urgency: Urgency::Normal,
                },
            ],
        },
        k if k < 6 => target(0.5, Urgency::Normal),
        _ => target(-0.3, Urgency::Normal),
    }
}

struct Timed {
    start: Duration,
    total: Duration,
    observe: Duration,
    act: Duration,
    steps: u32,
    mtx: mtx_grader::session::SessionReport,
}

fn timed(factory: &MtxFactory, scenario: &str, trade: bool) -> Timed {
    let began = Instant::now();
    let mut arena = factory.start_session(&spec(scenario, 1)).unwrap();
    let start = began.elapsed();
    let (mut observe, mut act, mut steps) = (Duration::ZERO, Duration::ZERO, 0);
    loop {
        let at = Instant::now();
        let Some(observation) = arena.observe().unwrap() else {
            break;
        };
        observe += at.elapsed();
        let at = Instant::now();
        if trade {
            arena
                .act(Actor::Principal, &busy(observation.step))
                .unwrap();
        }
        act += at.elapsed();
        arena.release().unwrap();
        steps += 1;
    }
    let (_, mtx) = arena.finish_session().unwrap();
    Timed {
        start,
        total: began.elapsed(),
        observe,
        act,
        steps,
        mtx,
    }
}

/// A measurement only counts if the arena played every step and MTX took every turn as
/// answered in time.
fn played_whole(t: &Timed, steps: u32) {
    assert_eq!(t.steps, steps);
    assert_eq!(t.mtx.timeline.steps.len(), steps as usize);
    assert!(
        t.mtx
            .timeline
            .steps
            .iter()
            .all(|record| record.answered == Some(true)),
        "{:?}",
        t.mtx.turns
    );
}

/// Start-up and step times for every catalogued scenario, idle and trading. Run with
/// `cargo test --release -p botshot-mtx --lib -- --ignored --nocapture measure_steps`.
#[test]
#[ignore = "runs every catalogued scenario twice: minutes"]
fn measure_steps() {
    let factory = MtxFactory::new(data());
    let only = std::env::var("MEASURE_SCENARIO").ok();
    for entry in CATALOG
        .iter()
        .filter(|entry| only.as_deref().is_none_or(|id| id == entry.id))
    {
        for trade in [false, true] {
            let t = timed(&factory, entry.id, trade);
            played_whole(&t, entry.steps);
            let per = |d: Duration| d.as_secs_f64() * 1000.0 / f64::from(t.steps);
            // MTX's own clock: its whole session, and the part of it spent waiting on turns.
            let world_ms = (t.mtx.wall_ms - t.mtx.turns.wall_ms) as f64 / f64::from(t.steps);
            println!(
                "measure: {:<26} {:<7} steps {:>3}  start {:>6.2} s  total {:>7.2} s  per step: \
                 {:>7.1} ms all, {:>6.1} ms MTX moving the world, {:>6.1} ms observe, {:>6.1} ms act",
                entry.id,
                if trade { "trading" } else { "idle" },
                t.steps,
                t.start.as_secs_f64(),
                t.total.as_secs_f64(),
                per(t.total - t.start),
                world_ms,
                per(t.observe),
                per(t.act),
            );
        }
    }
    let (peak, now, cpu) = usage();
    println!("measure: process peak RSS {peak:.0} MiB, RSS now {now:.0} MiB, CPU {cpu:.1} s");
}

/// `ARENAS` arenas (default 4) on `ARENA_SCENARIO` (default the 60-step one), started at once
/// and played to the end, trading. Run in a process of its own, for its memory figure:
/// `ARENAS=8 cargo test --release -p botshot-mtx --lib -- --ignored --nocapture measure_concurrent`.
#[test]
#[ignore = "runs several sessions at once: minutes"]
fn measure_concurrent() {
    let arenas: usize = std::env::var("ARENAS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(4);
    let scenario =
        std::env::var("ARENA_SCENARIO").unwrap_or_else(|_| "mtx-spcx-impact-60".to_string());
    let factory = std::sync::Arc::new(MtxFactory::new(data()));
    let (_, rss_before, cpu_before) = usage();
    let began = Instant::now();
    let runs: Vec<_> = (0..arenas)
        .map(|_| {
            let (factory, scenario) = (factory.clone(), scenario.clone());
            std::thread::spawn(move || timed(&factory, &scenario, true))
        })
        .collect();
    let runs: Vec<Timed> = runs.into_iter().map(|run| run.join().unwrap()).collect();
    let wall = began.elapsed();
    let length = super::catalog::find(&scenario).unwrap().steps;
    for t in &runs {
        played_whole(t, length);
    }
    let (peak, _, cpu) = usage();
    let starts: Vec<String> = runs
        .iter()
        .map(|t| format!("{:.1}", t.start.as_secs_f64()))
        .collect();
    let steps: u32 = runs.iter().map(|t| t.steps).sum();
    let slowest = runs.iter().map(|t| t.total).max().unwrap();
    println!(
        "concurrent: {arenas} x {scenario}: wall {:.1} s, slowest arena {:.1} s, starts (s) [{}], \
         {:.0} ms per step per arena, process peak RSS {peak:.0} MiB (from {rss_before:.0}), \
         CPU {:.1} s = {:.2} cores on average",
        wall.as_secs_f64(),
        slowest.as_secs_f64(),
        starts.join(", "),
        runs.iter()
            .map(|t| (t.total - t.start).as_secs_f64() * 1000.0)
            .sum::<f64>()
            / f64::from(steps),
        cpu - cpu_before,
        (cpu - cpu_before) / wall.as_secs_f64(),
    );
}
