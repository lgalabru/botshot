//! The live feed (`docs/api.md`, "The feed"): a match's live state, and the connections that
//! follow it.
//!
//! Messages are built once per change and shared by every connection; each connection's task
//! cuts them down to its tier and numbers them, so `seq` is per connection and nothing a tier
//! may not see is ever serialized for it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use botshot_engine::api::{
    AnyMatchView, ArenaLive, ErrorCode, FeedMessage, FeedTier, Live, LiveEvent, MatchAdminView,
    MatchView,
};
use botshot_engine::segment::{EventDraft, SegmentStart, TickData};
use botshot_engine::util::now_iso;
use tokio::sync::mpsc;

/// How many messages may wait for one connection before it is dropped as too slow.
pub const QUEUE: usize = 512;

/// How many recent events a snapshot carries.
pub const EVENTS_KEPT: usize = 500;

/// A change, as every connection receives it.
#[derive(Debug)]
pub enum Outgoing {
    Snapshot {
        public: Arc<MatchView>,
        admin: Arc<MatchAdminView>,
        live: Option<Arc<Live>>,
    },
    Match {
        public: Arc<MatchView>,
        admin: Arc<MatchAdminView>,
    },
    Tick(Arc<TickData>),
    Event(Arc<LiveEvent>),
    /// The match is gone; the connection closes.
    Closed(String),
}

/// Who a connection is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Viewer {
    Public,
    Seat(String),
    Admin,
}

impl Viewer {
    pub fn tier(&self) -> FeedTier {
        match self {
            Self::Public => FeedTier::Public,
            Self::Seat(_) => FeedTier::Seat,
            Self::Admin => FeedTier::Admin,
        }
    }

    fn seat_id(&self) -> Option<&str> {
        match self {
            Self::Seat(id) => Some(id),
            _ => None,
        }
    }

    /// An event as this viewer may see it: a decision's memo and raw answer go to its own seat
    /// and to organizers only.
    pub fn event(&self, event: &LiveEvent) -> LiveEvent {
        let sees_private = match self {
            Self::Admin => true,
            Self::Seat(id) => event.seat_id.as_deref() == Some(id),
            Self::Public => false,
        };
        let mut event = event.clone();
        if !sees_private {
            event.decision = event.decision.map(|decision| decision.public());
        }
        event
    }

    fn view(&self, public: &Arc<MatchView>, admin: &Arc<MatchAdminView>) -> AnyMatchView {
        match self {
            Self::Admin => AnyMatchView::Admin(Box::new((**admin).clone())),
            _ => AnyMatchView::Public(Box::new((**public).clone())),
        }
    }

    /// The message this viewer is sent for `outgoing`, numbered `seq`.
    pub fn message(&self, outgoing: &Outgoing, seq: u64) -> FeedMessage {
        match outgoing {
            Outgoing::Snapshot {
                public,
                admin,
                live,
            } => FeedMessage::Snapshot {
                seq,
                tier: self.tier(),
                seat_id: self.seat_id().map(str::to_string),
                match_view: self.view(public, admin),
                live: live.as_ref().map(|live| {
                    let mut live = (**live).clone();
                    live.events = live.events.iter().map(|e| self.event(e)).collect();
                    Box::new(live)
                }),
            },
            Outgoing::Match { public, admin } => FeedMessage::Match {
                seq,
                match_view: self.view(public, admin),
            },
            Outgoing::Tick(tick) => FeedMessage::Tick {
                seq,
                stage: tick.stage,
                segment: tick.segment.clone(),
                step: tick.step,
                turn: tick.turn,
                ticks: tick.ticks.clone(),
                leaderboard: tick.leaderboard.clone(),
            },
            Outgoing::Event(event) => FeedMessage::Event {
                seq,
                event: Box::new(self.event(event)),
            },
            Outgoing::Closed(message) => FeedMessage::Error {
                code: ErrorCode::NotFound,
                message: message.clone(),
            },
        }
    }
}

/// One connection, as the match holds it.
struct Subscriber {
    tx: mpsc::Sender<Arc<Outgoing>>,
    /// Set when the connection fell too far behind; its task then closes it with an error.
    behind: Arc<AtomicBool>,
}

/// What the connection's task holds.
pub struct Subscription {
    pub rx: mpsc::Receiver<Arc<Outgoing>>,
    pub behind: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Feed {
    live: Option<Live>,
    subscribers: Vec<Subscriber>,
    next_event_id: u64,
}

impl Feed {
    pub fn live(&self) -> Option<Arc<Live>> {
        self.live.clone().map(Arc::new)
    }

    /// Adds a connection. The caller sends it a snapshot through [`Feed::send_to_last`]
    /// before releasing the lock, so nothing can arrive ahead of it.
    pub fn subscribe(&mut self) -> Subscription {
        let (tx, rx) = mpsc::channel(QUEUE);
        let behind = Arc::new(AtomicBool::new(false));
        self.subscribers.push(Subscriber {
            tx,
            behind: behind.clone(),
        });
        Subscription { rx, behind }
    }

    pub fn send_to_last(&mut self, outgoing: Outgoing) {
        if let Some(subscriber) = self.subscribers.last() {
            let _ = subscriber.tx.try_send(Arc::new(outgoing));
        }
    }

    /// Sends to every connection. A connection whose queue is full is dropped: it is told why
    /// and can reconnect for a fresh snapshot.
    pub fn broadcast(&mut self, outgoing: Outgoing) {
        let outgoing = Arc::new(outgoing);
        self.subscribers.retain(
            |subscriber| match subscriber.tx.try_send(outgoing.clone()) {
                Ok(()) => true,
                Err(mpsc::error::TrySendError::Full(_)) => {
                    subscriber.behind.store(true, Ordering::Release);
                    false
                }
                Err(mpsc::error::TrySendError::Closed(_)) => false,
            },
        );
    }

    #[cfg(test)]
    fn subscribers(&self) -> usize {
        self.subscribers.len()
    }

    /// Ends every connection, for a match that was deleted.
    pub fn close(&mut self, message: &str) {
        self.broadcast(Outgoing::Closed(message.into()));
        self.subscribers.clear();
    }

    pub fn segment_started(&mut self, start: SegmentStart) {
        let events = self
            .live
            .take()
            .filter(|live| live.stage == start.stage)
            .map(|live| live.events)
            .unwrap_or_default();
        self.live = Some(Live {
            stage: start.stage,
            segment: start.segment,
            segment_label: start.label,
            step: 0,
            steps: start.steps,
            turn: None,
            turns: start.turns,
            step_ms: start.step_ms,
            resumes_at: start.resumes_at,
            arenas: start.arenas,
            leaderboard: Vec::new(),
            events,
        });
    }

    pub fn tick(&mut self, tick: TickData) {
        if let Some(live) = self.live.as_mut()
            && live.stage == tick.stage
            && live.segment == tick.segment
        {
            live.step = tick.step;
            live.turn = tick.turn;
            live.leaderboard = tick.leaderboard.clone();
            for arena_tick in &tick.ticks {
                if let Some(arena) = live
                    .arenas
                    .iter_mut()
                    .find(|arena: &&mut ArenaLive| arena.id == arena_tick.arena_id)
                {
                    arena.status = arena_tick.status;
                    arena.series.push(arena_tick);
                }
            }
        }
        self.broadcast(Outgoing::Tick(Arc::new(tick)));
    }

    pub fn event(&mut self, draft: EventDraft) {
        self.next_event_id += 1;
        let event = LiveEvent {
            id: self.next_event_id,
            at: now_iso(),
            stage: draft.stage,
            segment: draft.segment,
            step: draft.step,
            kind: draft.kind,
            seat_id: draft.seat_id,
            arena_id: draft.arena_id,
            text: draft.text,
            decision: draft.decision,
        };
        if let Some(live) = self.live.as_mut() {
            live.events.push(event.clone());
            if live.events.len() > EVENTS_KEPT {
                let extra = live.events.len() - EVENTS_KEPT;
                live.events.drain(..extra);
            }
        }
        self.broadcast(Outgoing::Event(Arc::new(event)));
    }

    /// The stage is over or void: nothing is live.
    pub fn clear(&mut self) {
        self.live = None;
    }
}

#[cfg(test)]
mod tests {
    use botshot_engine::api::{Action, DecisionData, LiveEventKind};

    use super::*;

    fn decision_event(seat: &str) -> LiveEvent {
        LiveEvent {
            id: 1,
            at: now_iso(),
            stage: 0,
            segment: "heat".into(),
            step: 3,
            kind: LiveEventKind::Decision,
            seat_id: Some(seat.into()),
            arena_id: Some("h1.s1.r1".into()),
            text: "decided".into(),
            decision: Some(DecisionData {
                turn: 1,
                run: 1,
                actions: vec![Action::CancelAll],
                say: Some("hi".into()),
                effective_step: Some(5),
                latency_ms: Some(10),
                reason: None,
                memo: Some(Some("secret plan".into())),
                raw: Some(None),
            }),
        }
    }

    fn json(viewer: &Viewer, event: &LiveEvent) -> String {
        serde_json::to_string(&viewer.event(event)).unwrap()
    }

    #[test]
    fn memo_and_raw_reach_only_their_seat_and_organizers() {
        let event = decision_event("s1");
        let public = json(&Viewer::Public, &event);
        assert!(
            !public.contains("memo") && !public.contains("raw"),
            "{public}"
        );
        assert!(public.contains("\"say\":\"hi\""));
        let other = json(&Viewer::Seat("s2".into()), &event);
        assert!(!other.contains("secret plan") && !other.contains("\"raw\""));
        let own = json(&Viewer::Seat("s1".into()), &event);
        assert!(own.contains("\"memo\":\"secret plan\"") && own.contains("\"raw\":null"));
        let admin = json(&Viewer::Admin, &event);
        assert!(admin.contains("secret plan"));
    }

    #[test]
    fn a_connection_that_falls_behind_is_dropped_and_told() {
        let mut feed = Feed::default();
        let slow = feed.subscribe();
        let mut fast = feed.subscribe();
        for _ in 0..QUEUE {
            feed.event(EventDraft {
                stage: 0,
                segment: "heat".into(),
                step: 0,
                kind: LiveEventKind::Ruling,
                seat_id: None,
                arena_id: None,
                text: String::new(),
                decision: None,
            });
            // The fast connection keeps up.
            assert!(fast.rx.try_recv().is_ok());
        }
        assert_eq!(feed.subscribers(), 2);
        assert!(!slow.behind.load(Ordering::Acquire));
        feed.event(EventDraft {
            stage: 0,
            segment: "heat".into(),
            step: 0,
            kind: LiveEventKind::Ruling,
            seat_id: None,
            arena_id: None,
            text: String::new(),
            decision: None,
        });
        assert_eq!(
            feed.subscribers(),
            1,
            "the full queue's connection is dropped"
        );
        assert!(slow.behind.load(Ordering::Acquire));
    }

    #[test]
    fn live_state_follows_segments_and_ticks_and_caps_events() {
        let mut feed = Feed::default();
        feed.segment_started(SegmentStart {
            stage: 0,
            segment: "heat".into(),
            label: "Heat 1".into(),
            steps: 10,
            step_ms: 5,
            turns: Some(2),
            resumes_at: None,
            arenas: vec![ArenaLive {
                id: "a".into(),
                seat_id: "s1".into(),
                run: 1,
                group: "run 1".into(),
                pairing: None,
                status: botshot_engine::api::ArenaStatus::Starting,
                start_equity: 1000.0,
                max_position: 10.0,
                series: Default::default(),
            }],
        });
        feed.tick(TickData {
            stage: 0,
            segment: "heat".into(),
            step: 1,
            turn: Some(1),
            ticks: vec![botshot_engine::api::ArenaTick {
                arena_id: "a".into(),
                step: 1,
                status: botshot_engine::api::ArenaStatus::Running,
                mark: 100.0,
                bid: 99.0,
                ask: 101.0,
                equity: 1000.0,
                position: 0.0,
                margin_ratio: None,
                resting: 0,
            }],
            leaderboard: Vec::new(),
        });
        for _ in 0..EVENTS_KEPT + 5 {
            feed.event(EventDraft {
                stage: 0,
                segment: "heat".into(),
                step: 1,
                kind: LiveEventKind::Ruling,
                seat_id: None,
                arena_id: None,
                text: String::new(),
                decision: None,
            });
        }
        let live = feed.live().unwrap();
        assert_eq!(live.step, 1);
        assert_eq!(live.turn, Some(1));
        assert_eq!(live.arenas[0].series.mark, vec![100.0]);
        assert_eq!(live.events.len(), EVENTS_KEPT);
        assert_eq!(live.events.last().unwrap().id, (EVENTS_KEPT + 5) as u64);
        feed.clear();
        assert!(feed.live().is_none());
    }
}
