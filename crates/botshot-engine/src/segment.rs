//! Running one segment: every arena on its own thread, all stepping on one clock.
//!
//! A segment is a heat, a leg or a sudden-death leg. Each arena has a worker thread that owns it
//! and blocks in its calls. The coordinator (the thread that calls [`run_segment`]) runs the
//! clock. One tick is:
//!
//! 1. every live arena observes, in parallel; a Trader policy, if the lane has one, decides on
//!    its worker right after the observation;
//! 2. the game's [`Referee`] turns those observations into orders, writing decisions to the
//!    record;
//! 3. the record is synced, then every arena acts and releases, in parallel;
//! 4. each arena's step is recorded and synced, then the tick and any events go to the [`Sink`];
//! 5. the coordinator waits out the rest of the step period, answering pause and cancel.
//!
//! A tick ends when every arena has finished its step and the step period has passed. An arena
//! that fails is marked failed and the rest carry on. A worker that does not answer within
//! [`ARENA_TOLERANCE`] is treated as failed and left behind.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use botshot_proto::arena::{
    Actor, ArenaFactory, ArenaInfo, ArenaReport, ArenaSpec, ForcedCloseReason, Observation, Orders,
    Receipt,
};
use botshot_proto::policy::{PolicyError, TraderAction, TraderPolicy};
use botshot_record::{Draft, Kind, Recorder};
use serde_json::json;

use crate::api::{
    ArenaLive, ArenaStatus, ArenaTick, DecisionData, LeaderRow, LiveEventKind, Series,
};
use crate::trader::TraderView;

/// How long a worker may take over one call before its arena is treated as failed. Far below
/// MTX's 120-second limit on an unanswered step.
pub const ARENA_TOLERANCE: Duration = Duration::from_secs(30);
/// How long an arena may take to start.
pub const START_TOLERANCE: Duration = Duration::from_secs(120);

/// What the control plane can ask of a running segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
    Cancel,
}

/// A Trader that decides on its arena's worker after every observation.
pub struct LanePolicy {
    pub policy: Box<dyn TraderPolicy>,
    /// The minimum-exposure share, for the observation's `idle_charge` flag.
    pub min_exposure: f64,
}

/// One arena of a segment.
pub struct LanePlan {
    pub id: String,
    pub seat_id: String,
    pub run: u32,
    pub group: String,
    pub pairing: Option<u32>,
    pub factory: Arc<dyn ArenaFactory>,
    pub spec: ArenaSpec,
    pub policy: Option<LanePolicy>,
}

/// One segment to run.
pub struct SegmentPlan {
    pub stage: u32,
    /// "heat", "leg1", "leg2", "sudden_death".
    pub segment: String,
    pub label: String,
    pub steps: u32,
    pub step_ms: u64,
    pub turns: Option<u32>,
    pub lanes: Vec<LanePlan>,
}

/// What a lane's policy said this step, and how long it took.
#[derive(Debug, Clone)]
pub struct PolicyOutcome {
    pub result: Result<TraderAction, PolicyError>,
    pub latency_us: u64,
}

/// A live lane at one step, as the referee sees it.
pub struct LaneView<'a> {
    pub info: &'a ArenaInfo,
    pub observation: &'a Observation,
    pub policy: Option<&'a PolicyOutcome>,
}

/// What the referee wants a lane to do this step.
#[derive(Debug, Clone, Default)]
pub struct LaneCommand {
    pub orders: Orders,
    /// Stop playing this world now, and mark the lane with this status (a knockout).
    pub end: Option<ArenaStatus>,
}

/// A live event before the control plane numbers and stamps it.
#[derive(Debug, Clone)]
pub struct EventDraft {
    pub stage: u32,
    pub segment: String,
    pub step: u32,
    pub kind: LiveEventKind,
    pub seat_id: Option<String>,
    pub arena_id: Option<String>,
    pub text: String,
    /// With `memo` and `raw` filled in; the feed removes them for tiers that may not see them.
    pub decision: Option<DecisionData>,
}

/// Frames and events a referee produces during a step. Frames are appended and synced before
/// the step's orders are sent; events go out after that.
#[derive(Default)]
pub struct Outbox {
    pub frames: Vec<Draft>,
    pub events: Vec<EventDraft>,
}

/// The game's rules for one segment, called on the coordinator's thread.
pub trait Referee {
    /// Orders for every lane at `step`. `views[i]` is `None` for a lane that is no longer
    /// playing. The result has one command per lane; commands for lanes not playing are ignored.
    fn plan(
        &mut self,
        step: u32,
        views: &[Option<LaneView<'_>>],
        out: &mut Outbox,
    ) -> Vec<LaneCommand>;

    /// The running leaderboard after a step. `latest[i]` is lane i's most recent observation.
    fn leaderboard(&self, latest: &[Option<&Observation>]) -> Vec<LeaderRow>;

    /// The turn shown with a tick, for games that have turns.
    fn turn(&self, _step: u32) -> Option<u32> {
        None
    }
}

/// A tick as the feed carries it.
#[derive(Debug, Clone)]
pub struct TickData {
    pub stage: u32,
    pub segment: String,
    pub step: u32,
    pub turn: Option<u32>,
    pub ticks: Vec<ArenaTick>,
    pub leaderboard: Vec<LeaderRow>,
}

/// A segment as it starts: what the feed's `Live` begins from.
#[derive(Debug, Clone)]
pub struct SegmentStart {
    pub stage: u32,
    pub segment: String,
    pub label: String,
    pub steps: u32,
    pub step_ms: u64,
    pub turns: Option<u32>,
    /// When the segment is a break: when the next one starts.
    pub resumes_at: Option<String>,
    pub arenas: Vec<ArenaLive>,
}

/// Where a running segment reports to: the control plane's live state and feed.
pub trait Sink: Send + Sync {
    fn segment_started(&self, start: SegmentStart);
    fn tick(&self, tick: TickData);
    fn event(&self, event: EventDraft);
    /// The clock is held (true) or released (false).
    fn paused(&self, _paused: bool) {}
}

/// How a lane ended.
#[derive(Debug, Clone)]
pub struct LaneOutcome {
    pub status: ArenaStatus,
    pub info: Option<ArenaInfo>,
    pub report: Option<ArenaReport>,
    pub failure: Option<String>,
    /// The last observation the lane made.
    pub last: Option<Observation>,
}

#[derive(Debug)]
pub enum SegmentEnd {
    Completed(Vec<LaneOutcome>),
    Cancelled,
}

enum ToWorker {
    Observe,
    Act { orders: Orders, abandon: bool },
    Finish,
}

enum FromWorker {
    Started(Result<ArenaInfo, String>),
    Observed(Result<Option<(Observation, Option<PolicyOutcome>)>, String>),
    Acted(Result<Receipt, String>),
    Finished(Result<ArenaReport, String>),
}

struct Lane {
    id: String,
    seat_id: String,
    run: u32,
    group: String,
    pairing: Option<u32>,
    to: Option<Sender<ToWorker>>,
    status: ArenaStatus,
    info: Option<ArenaInfo>,
    failure: Option<String>,
    last: Option<Observation>,
    /// Observed and playing this tick.
    current: Option<(Observation, Option<PolicyOutcome>)>,
    /// Still to be observed: not ended, abandoned or failed.
    playing: bool,
    report: Option<ArenaReport>,
}

/// Everything a segment needs from the world around it.
pub struct Env<'a> {
    pub record: &'a Recorder,
    pub sink: &'a dyn Sink,
    pub control: &'a Receiver<Control>,
}

/// Runs a segment to its end, or until it is cancelled.
pub fn run_segment(plan: SegmentPlan, referee: &mut dyn Referee, env: &Env<'_>) -> SegmentEnd {
    let (reply_tx, reply_rx) = mpsc::channel::<(usize, FromWorker)>();
    let mut lanes: Vec<Lane> = Vec::with_capacity(plan.lanes.len());
    for (index, lane) in plan.lanes.into_iter().enumerate() {
        let (to_tx, to_rx) = mpsc::channel();
        let reply = reply_tx.clone();
        let factory = lane.factory.clone();
        let spec = lane.spec.clone();
        let policy = lane.policy;
        let spawned = thread::Builder::new()
            .name(format!("arena {}", lane.id))
            .spawn(move || worker(index, factory, spec, policy, to_rx, reply));
        let failure = spawned
            .err()
            .map(|error| format!("could not start a thread for the arena: {error}"));
        lanes.push(Lane {
            id: lane.id,
            seat_id: lane.seat_id,
            run: lane.run,
            group: lane.group,
            pairing: lane.pairing,
            to: failure.is_none().then_some(to_tx),
            status: if failure.is_some() {
                ArenaStatus::Failed
            } else {
                ArenaStatus::Starting
            },
            info: None,
            failure,
            last: None,
            current: None,
            playing: false,
            report: None,
        });
    }
    drop(reply_tx);

    let mut out = Outbox::default();
    // Starting can take seconds per arena on a real simulator; the workers start in parallel.
    let starting: Vec<usize> = (0..lanes.len())
        .filter(|i| lanes[*i].status == ArenaStatus::Starting)
        .collect();
    collect(&reply_rx, &starting, START_TOLERANCE, |index, reply| {
        if let FromWorker::Started(result) = reply {
            match result {
                Ok(info) => {
                    lanes[index].info = Some(info);
                    lanes[index].status = ArenaStatus::Running;
                    lanes[index].playing = true;
                }
                Err(error) => lanes[index].failure = Some(error),
            }
        }
    });
    let meta = plan_meta(&plan.stage, &plan.segment);
    for lane in &mut lanes {
        if lane.status == ArenaStatus::Starting && lane.failure.is_none() {
            lane.failure = Some("the arena did not start in time".into());
        }
        if lane.failure.is_some() && lane.status != ArenaStatus::Running {
            fail_lane(lane, &meta, 0, &mut out);
        }
    }

    let arenas = lanes.iter().map(arena_live).collect();
    out.frames.insert(
        0,
        Draft::new(
            Kind::SegmentStarted,
            &json!({
                "segment": plan.segment,
                "steps": plan.steps,
                "step_ms": plan.step_ms,
                "arenas": lanes.iter().map(|lane| json!({
                    "arena": lane.id,
                    "seat": lane.seat_id,
                    "run": lane.run,
                    "group": lane.group,
                    "info": lane.info,
                    "failure": lane.failure,
                })).collect::<Vec<_>>(),
            }),
        )
        .stage(plan.stage),
    );
    if let Err(error) = flush(env.record, &mut out.frames) {
        tracing::error!(%error, "could not write the record; the segment stops");
        stop_all(&mut lanes);
        return SegmentEnd::Cancelled;
    }
    env.sink.segment_started(SegmentStart {
        stage: plan.stage,
        segment: plan.segment.clone(),
        label: plan.label.clone(),
        steps: plan.steps,
        step_ms: plan.step_ms,
        turns: plan.turns,
        resumes_at: None,
        arenas,
    });
    env.sink.event(EventDraft {
        stage: plan.stage,
        segment: plan.segment.clone(),
        step: 0,
        kind: LiveEventKind::SegmentStarted,
        seat_id: None,
        arena_id: None,
        text: format!("{} started", plan.label),
        decision: None,
    });
    for event in out.events.drain(..) {
        env.sink.event(event);
    }

    let step_period = Duration::from_millis(plan.step_ms);
    // A guard against a simulator that runs past the length it was asked for.
    let last_step = plan.steps.saturating_add(8);
    let mut step = 0u32;
    let mut cancelled = false;
    while step <= last_step {
        let tick_started = Instant::now();

        let observing: Vec<usize> = (0..lanes.len()).filter(|i| lanes[*i].playing).collect();
        if observing.is_empty() {
            break;
        }
        for &index in &observing {
            send(&mut lanes[index], ToWorker::Observe);
        }
        let mut replied = Vec::new();
        collect(&reply_rx, &observing, ARENA_TOLERANCE, |index, reply| {
            replied.push(index);
            let lane = &mut lanes[index];
            match reply {
                FromWorker::Observed(Ok(Some(current))) => lane.current = Some(current),
                FromWorker::Observed(Ok(None)) => {
                    lane.playing = false;
                    if lane.status == ArenaStatus::Running {
                        lane.status = ArenaStatus::Done;
                    }
                }
                FromWorker::Observed(Err(error)) => lane.failure = Some(error),
                _ => {}
            }
        });
        for &index in &observing {
            if !replied.contains(&index) {
                lanes[index].failure = Some(format!(
                    "the arena did not answer within {} s",
                    ARENA_TOLERANCE.as_secs()
                ));
            }
            if lanes[index].failure.is_some() && lanes[index].status != ArenaStatus::Failed {
                fail_lane(&mut lanes[index], &meta, step, &mut out);
            }
        }
        if lanes.iter().all(|lane| lane.current.is_none()) {
            break;
        }

        let commands = {
            let views: Vec<Option<LaneView<'_>>> = lanes
                .iter()
                .map(|lane| match (&lane.current, &lane.info) {
                    (Some((observation, policy)), Some(info)) => Some(LaneView {
                        info,
                        observation,
                        policy: policy.as_ref(),
                    }),
                    _ => None,
                })
                .collect();
            referee.plan(step, &views, &mut out)
        };
        // Decisions are on disk before any order that follows from them is sent.
        if let Err(error) = flush(env.record, &mut out.frames) {
            tracing::error!(%error, "could not write the record; the segment stops");
            stop_all(&mut lanes);
            return SegmentEnd::Cancelled;
        }

        let acting: Vec<usize> = (0..lanes.len())
            .filter(|i| lanes[*i].current.is_some())
            .collect();
        for &index in &acting {
            let command = commands.get(index).cloned().unwrap_or_default();
            let abandon = command.end.is_some();
            if let Some(status) = command.end {
                lanes[index].status = status;
                lanes[index].playing = false;
            }
            send(
                &mut lanes[index],
                ToWorker::Act {
                    orders: command.orders,
                    abandon,
                },
            );
        }
        let mut receipts: Vec<Option<Receipt>> = vec![None; lanes.len()];
        let mut replied = Vec::new();
        collect(&reply_rx, &acting, ARENA_TOLERANCE, |index, reply| {
            replied.push(index);
            match reply {
                FromWorker::Acted(Ok(receipt)) => receipts[index] = Some(receipt),
                FromWorker::Acted(Err(error)) => lanes[index].failure = Some(error),
                _ => {}
            }
        });
        let tick_ms = tick_started.elapsed().as_millis() as u64;
        let mut ticks = Vec::with_capacity(acting.len());
        for &index in &acting {
            if !replied.contains(&index) && lanes[index].failure.is_none() {
                lanes[index].failure = Some(format!(
                    "the arena did not answer within {} s",
                    ARENA_TOLERANCE.as_secs()
                ));
            }
            let (observation, policy) = lanes[index].current.take().expect("an acting lane");
            if lanes[index].failure.is_some() {
                fail_lane(&mut lanes[index], &meta, step, &mut out);
            }
            let command = commands.get(index).cloned().unwrap_or_default();
            out.frames.push(step_frame(
                &lanes[index],
                &observation,
                &command,
                policy.as_ref(),
                receipts[index].as_ref(),
                tick_ms,
                plan.stage,
            ));
            ticks.push(arena_tick(&lanes[index], &observation));
            lanes[index].last = Some(observation);
        }
        if let Err(error) = flush(env.record, &mut out.frames) {
            tracing::error!(%error, "could not write the record; the segment stops");
            stop_all(&mut lanes);
            return SegmentEnd::Cancelled;
        }
        for event in out.events.drain(..) {
            env.sink.event(event);
        }
        let latest: Vec<Option<&Observation>> =
            lanes.iter().map(|lane| lane.last.as_ref()).collect();
        env.sink.tick(TickData {
            stage: plan.stage,
            segment: plan.segment.clone(),
            step,
            turn: referee.turn(step),
            ticks,
            leaderboard: referee.leaderboard(&latest),
        });

        step += 1;
        match hold(
            env,
            step_period.saturating_sub(tick_started.elapsed()),
            &meta,
            step,
        ) {
            Hold::Go => {}
            Hold::Cancel => {
                cancelled = true;
                break;
            }
        }
    }

    if cancelled {
        stop_all(&mut lanes);
        return SegmentEnd::Cancelled;
    }

    let finishing: Vec<usize> = (0..lanes.len())
        .filter(|i| lanes[*i].to.is_some() && lanes[*i].status != ArenaStatus::Failed)
        .collect();
    for &index in &finishing {
        send(&mut lanes[index], ToWorker::Finish);
    }
    collect(&reply_rx, &finishing, START_TOLERANCE, |index, reply| {
        if let FromWorker::Finished(result) = reply {
            match result {
                Ok(report) => lanes[index].report = Some(report),
                Err(error) => lanes[index].failure = Some(error),
            }
        }
    });
    let end_step = step.saturating_sub(1);
    for &index in &finishing {
        let lane = &mut lanes[index];
        if lane.report.is_none() && lane.failure.is_none() {
            lane.failure = Some("the arena did not report its results in time".into());
        }
        if lane.failure.is_some() {
            fail_lane(lane, &meta, end_step, &mut out);
            continue;
        }
        if lane.status == ArenaStatus::Done
            && let Some(report) = &lane.report
            && report
                .forced_closes
                .iter()
                .any(|close| close.reason == ForcedCloseReason::StopOut)
        {
            lane.status = ArenaStatus::StoppedOut;
            out.events.push(EventDraft {
                stage: plan.stage,
                segment: plan.segment.clone(),
                step: end_step,
                kind: LiveEventKind::StopOut,
                seat_id: Some(lane.seat_id.clone()),
                arena_id: Some(lane.id.clone()),
                text: format!("{}: stopped out by the scenario's drawdown limit", lane.id),
                decision: None,
            });
        }
        lane.to = None;
    }
    out.frames.push(
        Draft::new(
            Kind::SegmentEnded,
            &json!({
                "segment": plan.segment,
                "steps_run": step,
                "arenas": lanes.iter().map(|lane| json!({
                    "arena": lane.id,
                    "status": lane.status,
                    "report": lane.report,
                    "failure": lane.failure,
                })).collect::<Vec<_>>(),
            }),
        )
        .stage(plan.stage)
        .step(end_step),
    );
    if let Err(error) = flush(env.record, &mut out.frames) {
        tracing::error!(%error, "could not write the end of a segment to the record");
    }
    for event in out.events.drain(..) {
        env.sink.event(event);
    }
    env.sink.event(EventDraft {
        stage: plan.stage,
        segment: plan.segment.clone(),
        step: end_step,
        kind: LiveEventKind::SegmentEnded,
        seat_id: None,
        arena_id: None,
        text: format!("{} ended", plan.label),
        decision: None,
    });

    SegmentEnd::Completed(
        lanes
            .into_iter()
            .map(|lane| LaneOutcome {
                status: lane.status,
                info: lane.info,
                report: lane.report,
                failure: lane.failure,
                last: lane.last,
            })
            .collect(),
    )
}

struct Meta {
    stage: u32,
    segment: String,
}

fn plan_meta(stage: &u32, segment: &str) -> Meta {
    Meta {
        stage: *stage,
        segment: segment.to_string(),
    }
}

enum Hold {
    Go,
    Cancel,
}

/// Waits out the rest of a tick. A pause holds the clock until resume or cancel; both are
/// rulings in the record.
fn hold(env: &Env<'_>, wait: Duration, meta: &Meta, step: u32) -> Hold {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match env.control.recv_timeout(left) {
            Err(RecvTimeoutError::Timeout) => return Hold::Go,
            // The control plane went away: nothing can resume or cancel this segment, so it
            // runs to its end on its own clock.
            Err(RecvTimeoutError::Disconnected) => {
                thread::sleep(left);
                return Hold::Go;
            }
            Ok(Control::Cancel) => return Hold::Cancel,
            Ok(Control::Resume) => {}
            Ok(Control::Pause) => {
                ruling(env, meta, step, "pause", "The organizer paused the clock");
                env.sink.paused(true);
                let held = Instant::now();
                loop {
                    match env.control.recv() {
                        Ok(Control::Resume) => break,
                        Ok(Control::Pause) => {}
                        Ok(Control::Cancel) | Err(_) => return Hold::Cancel,
                    }
                }
                env.sink.paused(false);
                ruling(
                    env,
                    meta,
                    step,
                    "resume",
                    &format!(
                        "The organizer resumed the clock after {:.1} s",
                        held.elapsed().as_secs_f64()
                    ),
                );
                return Hold::Go;
            }
        }
    }
}

fn ruling(env: &Env<'_>, meta: &Meta, step: u32, cause: &str, text: &str) {
    let frame = Draft::new(Kind::Ruling, &json!({"ruling": cause, "text": text}))
        .stage(meta.stage)
        .step(step);
    if let Err(error) = env.record.append(&frame) {
        tracing::error!(%error, "could not record a ruling");
    }
    env.sink.event(EventDraft {
        stage: meta.stage,
        segment: meta.segment.clone(),
        step,
        kind: LiveEventKind::Ruling,
        seat_id: None,
        arena_id: None,
        text: text.into(),
        decision: None,
    });
}

fn fail_lane(lane: &mut Lane, meta: &Meta, step: u32, out: &mut Outbox) {
    lane.status = ArenaStatus::Failed;
    lane.playing = false;
    lane.current = None;
    // Dropping the sender lets the worker see the channel close and end its thread.
    lane.to = None;
    let reason = lane.failure.clone().unwrap_or_default();
    out.frames.push(
        Draft::new(
            Kind::Ruling,
            &json!({"ruling": "arena_failed", "arena": lane.id, "reason": reason}),
        )
        .stage(meta.stage)
        .step(step),
    );
    out.events.push(EventDraft {
        stage: meta.stage,
        segment: meta.segment.clone(),
        step,
        kind: LiveEventKind::ArenaFailed,
        seat_id: Some(lane.seat_id.clone()),
        arena_id: Some(lane.id.clone()),
        text: format!("{} failed and has no result: {reason}", lane.id),
        decision: None,
    });
}

fn stop_all(lanes: &mut [Lane]) {
    for lane in lanes {
        lane.to = None;
    }
}

fn send(lane: &mut Lane, message: ToWorker) {
    if let Some(to) = &lane.to
        && to.send(message).is_err()
    {
        lane.failure = Some("the arena's thread ended unexpectedly".into());
    }
}

fn flush(record: &Recorder, frames: &mut Vec<Draft>) -> std::io::Result<()> {
    if frames.is_empty() {
        return Ok(());
    }
    let result = record.append_all(frames).map(|_| ());
    frames.clear();
    result
}

/// Waits for one reply from each of `expected`, or until `tolerance` has passed.
fn collect(
    replies: &Receiver<(usize, FromWorker)>,
    expected: &[usize],
    tolerance: Duration,
    mut handle: impl FnMut(usize, FromWorker),
) {
    let deadline = Instant::now() + tolerance;
    let mut waiting: Vec<usize> = expected.to_vec();
    while !waiting.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        match replies.recv_timeout(left) {
            Ok((index, reply)) => {
                // A late reply from a lane already given up on is dropped.
                if let Some(position) = waiting.iter().position(|i| *i == index) {
                    waiting.swap_remove(position);
                    handle(index, reply);
                }
            }
            Err(_) => return,
        }
    }
}

fn worker(
    index: usize,
    factory: Arc<dyn ArenaFactory>,
    spec: ArenaSpec,
    mut policy: Option<LanePolicy>,
    commands: Receiver<ToWorker>,
    replies: Sender<(usize, FromWorker)>,
) {
    let mut arena = match factory.start(&spec) {
        Ok(arena) => arena,
        Err(error) => {
            let _ = replies.send((index, FromWorker::Started(Err(error.to_string()))));
            return;
        }
    };
    let info = arena.info().clone();
    if replies
        .send((index, FromWorker::Started(Ok(info.clone()))))
        .is_err()
    {
        return;
    }
    if let Some(lane_policy) = policy.as_mut() {
        lane_policy.policy.reset();
    }
    let mut view = policy
        .as_ref()
        .map(|lane_policy| TraderView::new(&info, lane_policy.min_exposure));
    while let Ok(command) = commands.recv() {
        let reply = match command {
            ToWorker::Observe => FromWorker::Observed(
                arena
                    .observe()
                    .map(|observed| {
                        observed.map(|observation| {
                            let outcome = match (policy.as_mut(), view.as_mut()) {
                                (Some(lane_policy), Some(view)) => {
                                    let vector = view.observe(&observation);
                                    let started = Instant::now();
                                    let result = lane_policy.policy.decide(&vector);
                                    Some(PolicyOutcome {
                                        result,
                                        latency_us: started.elapsed().as_micros() as u64,
                                    })
                                }
                                _ => None,
                            };
                            (observation, outcome)
                        })
                    })
                    .map_err(|error| error.to_string()),
            ),
            ToWorker::Act { orders, abandon } => {
                let result = if abandon {
                    arena.abandon().map(|()| Receipt::default())
                } else {
                    arena
                        .act(Actor::Principal, &orders)
                        .and_then(|receipt| arena.release().map(|()| receipt))
                };
                FromWorker::Acted(result.map_err(|error| error.to_string()))
            }
            ToWorker::Finish => {
                let report = arena.finish().map_err(|error| error.to_string());
                let _ = replies.send((index, FromWorker::Finished(report)));
                return;
            }
        };
        if replies.send((index, reply)).is_err() {
            return;
        }
    }
    // The coordinator dropped this lane (cancelled, or failed): the arena is dropped here,
    // which ends its session.
}

fn margin_ratio(observation: &Observation) -> Option<f64> {
    // A ratio past 100 says the same as 100 on a health bar and keeps the JSON finite.
    observation
        .account
        .margin
        .map(|margin| margin.ratio().clamp(0.0, 100.0))
}

fn arena_tick(lane: &Lane, observation: &Observation) -> ArenaTick {
    ArenaTick {
        arena_id: lane.id.clone(),
        step: observation.step,
        status: lane.status,
        mark: observation.market.mark,
        bid: observation.market.bid,
        ask: observation.market.ask,
        equity: observation.account.equity,
        position: observation.account.position,
        margin_ratio: margin_ratio(observation),
        resting: observation.account.resting.len() as u32,
    }
}

fn arena_live(lane: &Lane) -> ArenaLive {
    ArenaLive {
        id: lane.id.clone(),
        seat_id: lane.seat_id.clone(),
        run: lane.run,
        group: lane.group.clone(),
        pairing: lane.pairing,
        status: lane.status,
        start_equity: lane.info.as_ref().map_or(0.0, |info| info.start_equity),
        max_position: lane.info.as_ref().map_or(0.0, |info| info.max_position),
        series: Series::default(),
    }
}

fn step_frame(
    lane: &Lane,
    observation: &Observation,
    command: &LaneCommand,
    policy: Option<&PolicyOutcome>,
    receipt: Option<&Receipt>,
    tick_ms: u64,
    stage: u32,
) -> Draft {
    let policy = policy.map(|outcome| match &outcome.result {
        Ok(action) => json!({
            "target": action.target,
            "urgency": action.urgency,
            "latency_us": outcome.latency_us,
        }),
        Err(error) => json!({"error": error.to_string(), "latency_us": outcome.latency_us}),
    });
    Draft::new(
        Kind::StepApplied,
        &json!({
            "arena": lane.id,
            "status": lane.status,
            "market": observation.market,
            "account": observation.account,
            "policy": policy,
            "orders": command.orders,
            "abandoned": command.end.is_some(),
            "receipt": receipt,
            "tick_ms": tick_ms,
        }),
    )
    .stage(stage)
    .step(observation.step)
}
