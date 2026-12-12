//! The MTX arena through the seam the match engine uses: real MTX sessions.
//!
//! These need MTX's data: a checkout of MTX at the pinned revision, named by
//! `BOTSHOT_MTX_ROOT`, or cargo's own checkout of the pin. Without it they fail and say where
//! they looked. The slow ones are `#[ignore]`d; each says how to run it.

use std::time::Duration;

use botshot_mtx::arena::{MTX_ROOT_VAR, MtxData, MtxFactory};
use botshot_proto::arena::{
    Actor, ArenaError, ArenaFactory, ArenaReport, ArenaSpec, Intent, MarketKind, Observation,
    Orders, Side, StartPosition, Urgency,
};

fn factory() -> MtxFactory {
    MtxFactory::new(MtxData::locate().unwrap_or_else(|error| {
        panic!(
            "these tests run real MTX sessions and need MTX's data: {error}. Set \
             {MTX_ROOT_VAR} to a checkout of MTX at {}.",
            botshot_mtx::MTX_REV
        )
    }))
}

fn spec(scenario: &str, seed: u64) -> ArenaSpec {
    ArenaSpec {
        scenario: scenario.into(),
        seed,
        steps: None,
        start: None,
    }
}

fn target(position: f64, urgency: Urgency) -> Intent {
    Intent::Target { position, urgency }
}

/// A fixed script: the orders depend on the step number alone, so two runs send the same
/// orders at the same steps whatever the market does.
fn script(step: u32) -> Orders {
    let intents = match step % 12 {
        0 => vec![target(0.6, Urgency::Aggressive)],
        1 | 2 => vec![target(0.6, Urgency::Aggressive)],
        3 => vec![Intent::Quote {
            bid_bps: 20.0,
            ask_bps: 25.0,
            size: 0.15,
        }],
        4 | 5 => vec![],
        6 => vec![Intent::CancelAll, target(-0.4, Urgency::Normal)],
        7..=9 => vec![target(-0.4, Urgency::Normal)],
        _ => vec![target(0.0, Urgency::Passive)],
    };
    Orders { intents }
}

/// Plays a whole session with `orders`, holding each step for `hold` before releasing it.
fn play(
    factory: &MtxFactory,
    spec: &ArenaSpec,
    orders: impl Fn(u32) -> Orders,
    hold: Duration,
) -> (Vec<Observation>, ArenaReport) {
    let mut arena = factory.start(spec).unwrap();
    let mut seen = Vec::new();
    while let Some(observation) = arena.observe().unwrap() {
        let receipt = arena
            .act(Actor::Principal, &orders(observation.step))
            .unwrap();
        assert!(
            receipt.notes.is_empty(),
            "step {}: {receipt:?}",
            observation.step
        );
        std::thread::sleep(hold);
        arena.release().unwrap();
        seen.push(observation);
    }
    (seen, arena.finish().unwrap())
}

#[test]
fn the_factory_lists_only_scenarios_it_runs() {
    let factory = factory();
    assert_eq!(factory.kind(), MarketKind::Mtx);
    let scenarios = factory.scenarios();
    assert!(!scenarios.is_empty());
    for scenario in &scenarios {
        assert!(scenario.max_steps.is_some(), "{scenario:?}");
        assert!(scenario.fixed_steps, "{scenario:?}");
        // No MTX scenario here runs a liquidation keeper, so none can knock an account out.
        assert!(!scenario.has_margin, "{scenario:?}");
    }
}

#[test]
fn specs_it_cannot_run_are_refused_before_a_session_starts() {
    let factory = factory();
    let unsupported = |spec: ArenaSpec| match factory.start(&spec) {
        Err(ArenaError::Unsupported(detail)) => detail,
        Err(other) => panic!("{spec:?}: {other}"),
        Ok(_) => panic!("{spec:?} started"),
    };
    assert!(unsupported(spec("no-such-scenario", 1)).contains("no-such-scenario"));
    let wrong_length = unsupported(ArenaSpec {
        steps: Some(4),
        ..spec("mtx-spcx-dip-5", 1)
    });
    assert!(wrong_length.contains("5 steps"), "{wrong_length}");
    unsupported(ArenaSpec {
        start: Some(StartPosition {
            leverage: 3.0,
            long: true,
        }),
        ..spec("mtx-spcx-dip-5", 1)
    });
    // Its own length is not a change.
    let mut arena = factory
        .start(&ArenaSpec {
            steps: Some(5),
            ..spec("mtx-spcx-dip-5", 1)
        })
        .unwrap();
    assert_eq!(arena.info().steps, 5);
    arena.abandon().unwrap();
}

#[test]
fn a_session_trades_through_the_seam() {
    let factory = factory();
    let mut arena = factory.start(&spec("mtx-spcx-dip-5", 3)).unwrap();
    let info = arena.info().clone();
    assert_eq!(info.market, MarketKind::Mtx);
    assert_eq!(info.instrument, "SPCX-PERP");
    assert_eq!(info.steps, 5);
    assert_eq!(info.max_position, 70.0);
    assert!(info.start_equity > 0.0);

    // Calls out of turn are refused, and refusing them changes nothing.
    assert!(matches!(
        arena.act(Actor::Principal, &Orders::default()),
        Err(ArenaError::OutOfTurn(_))
    ));
    assert!(matches!(arena.release(), Err(ArenaError::OutOfTurn(_))));

    let first = arena.observe().unwrap().unwrap();
    assert_eq!(first.step, 0);
    assert_eq!(first.account.position, 0.0);
    assert_eq!(first.account.equity, info.start_equity);
    assert!(first.market.bid <= first.market.ask);
    assert!(first.market.bid_size > 0.0 || first.market.ask_size > 0.0);
    assert!(matches!(arena.observe(), Err(ArenaError::OutOfTurn(_))));
    assert!(matches!(
        arena.act(Actor::Guest, &Orders::default()),
        Err(ArenaError::Unsupported(_))
    ));
    // Long half the cap, now. A target past the cap is aimed at the cap, with a note.
    let receipt = arena
        .act(
            Actor::Principal,
            &Orders {
                intents: vec![target(0.5, Urgency::Aggressive)],
            },
        )
        .unwrap();
    assert!(receipt.sent > 0 && receipt.notes.is_empty(), "{receipt:?}");
    assert_eq!(receipt.signatures.len(), receipt.sent as usize);
    arena.release().unwrap();

    let second = arena.observe().unwrap().unwrap();
    assert_eq!(second.step, 1);
    assert_eq!(second.account.position, 35.0);
    assert_ne!(second.account.equity, first.account.equity);
    assert!(!second.account.liquidated);
    let margin = second.account.margin.unwrap();
    assert!(margin.maintenance > 0.0 && margin.equity > margin.maintenance);
    assert!(!margin.liquidatable);
    // Rest a bid and an ask a little way out; they show on the next step.
    let receipt = arena
        .act(
            Actor::Principal,
            &Orders {
                intents: vec![Intent::Quote {
                    bid_bps: 30.0,
                    ask_bps: 30.0,
                    size: 0.2,
                }],
            },
        )
        .unwrap();
    assert!(receipt.notes.is_empty(), "{receipt:?}");
    arena.release().unwrap();

    let third = arena.observe().unwrap().unwrap();
    let mark = second.market.mark;
    let mut resting = third.account.resting.clone();
    resting.sort_by(|a, b| a.price.total_cmp(&b.price));
    assert_eq!(resting.len(), 2, "{resting:?}");
    assert_eq!(resting[0].side, Side::Bid);
    assert_eq!(resting[0].size, 14.0);
    assert!(
        (resting[0].price - mark * 0.997).abs() < 0.02,
        "{resting:?}"
    );
    assert_eq!(resting[1].side, Side::Ask);
    assert!(
        (resting[1].price - mark * 1.003).abs() < 0.02,
        "{resting:?}"
    );
    // Asking twice in a step plans the second sheet against what the first did.
    let cancel = arena
        .act(
            Actor::Principal,
            &Orders {
                intents: vec![Intent::CancelAll],
            },
        )
        .unwrap();
    assert_eq!(cancel.sent, 1, "{cancel:?}");
    let past_cap = arena
        .act(
            Actor::Principal,
            &Orders {
                intents: vec![target(1.5, Urgency::Aggressive)],
            },
        )
        .unwrap();
    assert_eq!(
        past_cap.notes,
        ["target 1.5 is outside -1 to 1: aiming at 1"],
        "{past_cap:?}"
    );
    arena.release().unwrap();

    let fourth = arena.observe().unwrap().unwrap();
    assert!(fourth.account.resting.is_empty(), "{:?}", fourth.account);
    assert_eq!(fourth.account.position, 70.0);
    arena.act(Actor::Principal, &Orders::default()).unwrap();
    arena.release().unwrap();
    let last = arena.observe().unwrap().unwrap();
    assert_eq!(last.step, 4);
    arena.release().unwrap();

    assert_eq!(arena.observe().unwrap(), None);
    assert_eq!(arena.observe().unwrap(), None);
    assert!(matches!(
        arena.act(Actor::Principal, &Orders::default()),
        Err(ArenaError::OutOfTurn(_))
    ));
    let report = arena.finish().unwrap();
    assert_eq!(report.info, info);
    assert_eq!(report.steps_run, 5);
    assert!(report.fills > 0);
    assert!(report.forced_closes.is_empty());
    assert!(report.audit.passed(), "{:?}", report.audit);
    assert_eq!(report.digest.len(), 64);
}

#[test]
fn an_abandoned_session_runs_to_its_end_unattended() {
    let factory = factory();
    let mut arena = factory.start(&spec("mtx-spcx-dip-5", 1)).unwrap();
    arena.observe().unwrap().unwrap();
    arena
        .act(
            Actor::Principal,
            &Orders {
                intents: vec![target(0.3, Urgency::Aggressive)],
            },
        )
        .unwrap();
    arena.abandon().unwrap();
    assert_eq!(arena.observe().unwrap(), None);
    assert!(matches!(arena.release(), Err(ArenaError::OutOfTurn(_))));
    let report = arena.finish().unwrap();
    assert_eq!(report.steps_run, 5);
    // The position taken before abandoning is held to the end.
    assert_ne!(report.final_equity, report.info.start_equity);
}

/// The same spec and the same orders at the same steps, run twice, give the same report,
/// however long each step is held.
#[test]
fn a_replay_gives_the_same_digest() {
    let factory = factory();
    let spec = spec("mtx-spcx-dip-5", 11);
    let (seen_a, a) = play(&factory, &spec, script, Duration::ZERO);
    let (seen_b, b) = play(&factory, &spec, script, Duration::from_millis(300));
    assert_eq!(seen_a, seen_b);
    assert_eq!(a, b);
    // A different script is a different session.
    let (_, c) = play(&factory, &spec, |step| script(step + 1), Duration::ZERO);
    assert_ne!(a.digest, c.digest);
}

/// The replay test on a scenario with simulated traders, whose draws come from the seed. Run
/// with `cargo test -p botshot-mtx --test arena -- --ignored replay_with_simulated_traders`.
#[test]
#[ignore = "three 60-step sessions"]
fn a_replay_with_simulated_traders_gives_the_same_digest() {
    let factory = factory();
    let (seen_a, a) = play(
        &factory,
        &spec("mtx-spcx-impact-60", 5),
        script,
        Duration::ZERO,
    );
    let (seen_b, b) = play(
        &factory,
        &spec("mtx-spcx-impact-60", 5),
        script,
        Duration::ZERO,
    );
    assert_eq!(seen_a, seen_b);
    assert_eq!(a, b);
    let (_, other_seed) = play(
        &factory,
        &spec("mtx-spcx-impact-60", 6),
        script,
        Duration::ZERO,
    );
    assert_ne!(a.digest, other_seed.digest);
}
