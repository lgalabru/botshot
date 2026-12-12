//! The live document (`docs/platform.md`, section 6): what a game writes, how it is cut per
//! viewer, and the state a host keeps to answer a snapshot.
//!
//! A game writes through a [`DocWriter`], which keeps what changed since the last publish as a
//! [`DocPatch`]. The host fans a patch out: [`DocPatch::cut`] gives each viewer only what its
//! tier may see, and [`DocState`] keeps the whole document so a new connection's snapshot can be
//! cut the same way.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::wire::{Doc, DocEvent};

/// How many events a snapshot carries.
pub const EVENTS_KEPT: usize = 500;
/// How many points of one series the host keeps for snapshots. A live client keeps appending.
pub const SERIES_KEPT: usize = 5000;

/// Who may see an event or a record frame.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "to", content = "id", rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Seat(String),
    Spectator(String),
    Admin,
}

impl Visibility {
    pub fn seen_by(&self, viewer: &Viewer) -> bool {
        match (self, viewer) {
            (Self::Public, _) | (_, Viewer::Admin) => true,
            (Self::Seat(id), Viewer::Seat(me)) | (Self::Spectator(id), Viewer::Spectator(me)) => {
                id == me
            }
            _ => false,
        }
    }
}

/// Who a feed connection is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Viewer {
    Public,
    Seat(String),
    Spectator(String),
    Admin,
}

/// An event as a game writes it. The host numbers it and stamps the show clock.
#[derive(Debug, Clone, PartialEq)]
pub struct DocEventDraft {
    pub kind: String,
    pub text: String,
    pub seat_id: Option<String>,
    pub data: Value,
    pub visibility: Visibility,
}

impl DocEventDraft {
    /// A public event. `kind` is the game's own word; `text` a plain sentence.
    pub fn new(kind: &str, text: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            text: text.into(),
            seat_id: None,
            data: Value::Null,
            visibility: Visibility::Public,
        }
    }

    /// The seat the event is about.
    pub fn seat(mut self, seat_id: &str) -> Self {
        self.seat_id = Some(seat_id.into());
        self
    }

    pub fn data(mut self, data: Value) -> Self {
        self.data = data;
        self
    }

    /// Who receives it. Public unless this is called.
    pub fn to(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }
}

/// A numbered event and who may see it.
#[derive(Debug, Clone, PartialEq)]
pub struct PostedEvent {
    /// `private` is false here; [`PostedEvent::for_viewer`] sets it.
    pub event: DocEvent,
    pub visibility: Visibility,
}

impl PostedEvent {
    pub fn for_viewer(&self, viewer: &Viewer) -> Option<DocEvent> {
        self.visibility.seen_by(viewer).then(|| DocEvent {
            private: self.visibility != Visibility::Public,
            ..self.event.clone()
        })
    }
}

/// What changed in the document since the last publish.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocPatch {
    pub stage: u32,
    pub clock_ms: u64,
    pub public: Option<Value>,
    pub seats: BTreeMap<String, Value>,
    pub spectators: BTreeMap<String, Value>,
    pub admin: Option<Value>,
    pub append: BTreeMap<String, Vec<Value>>,
    pub events: Vec<PostedEvent>,
}

/// One viewer's part of a patch: the fields of a `doc` feed message. A field left out did not
/// change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocUpdate {
    pub stage: u32,
    pub clock_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub append: Option<BTreeMap<String, Vec<Value>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<DocEvent>>,
}

impl DocPatch {
    pub fn is_empty(&self) -> bool {
        self.public.is_none()
            && self.seats.is_empty()
            && self.spectators.is_empty()
            && self.admin.is_none()
            && self.append.is_empty()
            && self.events.is_empty()
    }

    /// What `viewer` is sent for this patch, or `None` when nothing in it is theirs to see.
    pub fn cut(&self, viewer: &Viewer) -> Option<DocUpdate> {
        let mine = match viewer {
            Viewer::Seat(id) => self.seats.get(id).cloned(),
            Viewer::Spectator(id) => self.spectators.get(id).cloned(),
            _ => None,
        };
        let admin = match viewer {
            Viewer::Admin => self.admin.clone(),
            _ => None,
        };
        let events: Vec<DocEvent> = self
            .events
            .iter()
            .filter_map(|posted| posted.for_viewer(viewer))
            .collect();
        let update = DocUpdate {
            stage: self.stage,
            clock_ms: self.clock_ms,
            public: self.public.clone(),
            mine,
            admin,
            append: (!self.append.is_empty()).then(|| self.append.clone()),
            events: (!events.is_empty()).then_some(events),
        };
        let empty = update.public.is_none()
            && update.mine.is_none()
            && update.admin.is_none()
            && update.append.is_none()
            && update.events.is_none();
        (!empty).then_some(update)
    }
}

/// The whole document of the stage in progress, as a host keeps it for snapshots.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocState {
    pub stage: u32,
    pub clock_ms: u64,
    pub public: Value,
    pub seats: BTreeMap<String, Value>,
    pub spectators: BTreeMap<String, Value>,
    pub admin: Value,
    pub series: BTreeMap<String, Vec<Value>>,
    /// Every viewer's events, newest last. Enough are kept that each viewer's last
    /// [`EVENTS_KEPT`] are almost always here.
    pub events: VecDeque<PostedEvent>,
}

impl DocState {
    /// An empty document for a stage about to start.
    pub fn new(stage: u32) -> Self {
        Self {
            stage,
            ..Self::default()
        }
    }

    pub fn apply(&mut self, patch: &DocPatch) {
        self.stage = patch.stage;
        self.clock_ms = patch.clock_ms;
        if let Some(public) = &patch.public {
            self.public = public.clone();
        }
        for (id, value) in &patch.seats {
            self.seats.insert(id.clone(), value.clone());
        }
        for (id, value) in &patch.spectators {
            self.spectators.insert(id.clone(), value.clone());
        }
        if let Some(admin) = &patch.admin {
            self.admin = admin.clone();
        }
        for (name, points) in &patch.append {
            let series = self.series.entry(name.clone()).or_default();
            series.extend(points.iter().cloned());
            if series.len() > SERIES_KEPT {
                let extra = series.len() - SERIES_KEPT;
                series.drain(..extra);
            }
        }
        self.events.extend(patch.events.iter().cloned());
        while self.events.len() > EVENTS_KEPT * 4 {
            self.events.pop_front();
        }
    }

    /// The document as `viewer` holds it.
    pub fn snapshot(&self, viewer: &Viewer) -> Doc {
        let mut events: Vec<DocEvent> = self
            .events
            .iter()
            .filter_map(|posted| posted.for_viewer(viewer))
            .collect();
        if events.len() > EVENTS_KEPT {
            events.drain(..events.len() - EVENTS_KEPT);
        }
        Doc {
            stage: self.stage,
            clock_ms: self.clock_ms,
            public: self.public.clone(),
            mine: match viewer {
                Viewer::Seat(id) => self.seats.get(id).cloned().unwrap_or(Value::Null),
                Viewer::Spectator(id) => self.spectators.get(id).cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            },
            admin: match viewer {
                Viewer::Admin => self.admin.clone(),
                _ => Value::Null,
            },
            series: self.series.clone(),
            events,
        }
    }
}

/// What a redacted line reads as in a public replay.
pub const REMOVED: &str = "[removed]";

/// The record frame kind [`crate::StageCtx::redact`] writes: `{ "text": … }`, organizers only.
pub const REDACTION_KIND: &str = "redaction";

/// Replaces, in every string of `value`, each whole line equal to one of `texts` with
/// [`REMOVED`]. A line is bounded by the string's ends or a line feed, so a redacted crowd line
/// goes wherever it was shown whole and a longer sentence that merely contains the same words is
/// left alone. Returns how many lines were replaced.
pub fn redact(value: &mut Value, texts: &[String]) -> usize {
    let texts: Vec<&str> = texts
        .iter()
        .map(String::as_str)
        .filter(|text| !text.is_empty())
        .collect();
    if texts.is_empty() {
        return 0;
    }
    redact_in(value, &texts)
}

fn redact_in(value: &mut Value, texts: &[&str]) -> usize {
    match value {
        Value::String(string) => {
            let (out, n) = redact_lines(string, texts);
            if n > 0 {
                *string = out;
            }
            n
        }
        Value::Array(items) => items.iter_mut().map(|item| redact_in(item, texts)).sum(),
        Value::Object(map) => map.values_mut().map(|item| redact_in(item, texts)).sum(),
        _ => 0,
    }
}

/// `string` with each whole-line occurrence of a text replaced. A text may itself hold line
/// feeds; an occurrence counts when it starts at the string's start or after a line feed and
/// ends at the string's end or before one.
fn redact_lines(string: &str, texts: &[&str]) -> (String, usize) {
    let mut out = String::with_capacity(string.len());
    let mut n = 0;
    let mut at = 0;
    'scan: while at <= string.len() {
        let rest = &string[at..];
        for text in texts {
            if rest.starts_with(text) {
                let end = at + text.len();
                if end == string.len() || string.as_bytes()[end] == b'\n' {
                    out.push_str(REMOVED);
                    n += 1;
                    at = end;
                    if at == string.len() {
                        break 'scan;
                    }
                    continue 'scan;
                }
            }
        }
        // Not at a redacted line: copy up to and including the next line feed.
        match rest.find('\n') {
            Some(lf) => {
                out.push_str(&rest[..=lf]);
                at += lf + 1;
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    (out, n)
}

/// What a game writes its document through. Each setter records the change only when the value
/// differs from what was last set, so a game can set its whole state on every tick and only
/// changes go out.
#[derive(Debug, Default)]
pub struct DocWriter {
    public: Value,
    seats: BTreeMap<String, Value>,
    spectators: BTreeMap<String, Value>,
    admin: Value,
    pending: DocPatch,
    next_event: u64,
    /// The show clock, kept current by the stage context, for stamping events.
    pub(crate) now_ms: u64,
}

impl DocWriter {
    /// Replaces the public part. Keep it small: it is sent whole on every change.
    pub fn set_public(&mut self, value: Value) {
        if value != self.public {
            self.public = value.clone();
            self.pending.public = Some(value);
        }
    }

    /// Replaces one seat's private part, its `mine`.
    pub fn set_seat(&mut self, seat_id: &str, value: Value) {
        if self.seats.get(seat_id) != Some(&value) {
            self.seats.insert(seat_id.into(), value.clone());
            self.pending.seats.insert(seat_id.into(), value);
        }
    }

    /// Replaces one spectator's private part, its `mine`.
    pub fn set_spectator(&mut self, spectator_id: &str, value: Value) {
        if self.spectators.get(spectator_id) != Some(&value) {
            self.spectators.insert(spectator_id.into(), value.clone());
            self.pending.spectators.insert(spectator_id.into(), value);
        }
    }

    /// Replaces the organizers' part: everything, including what is hidden from players.
    pub fn set_admin(&mut self, value: Value) {
        if value != self.admin {
            self.admin = value.clone();
            self.pending.admin = Some(value);
        }
    }

    /// Adds one point to a series. Points are short arrays: `[clock_ms, value]`.
    pub fn append(&mut self, series: &str, point: Value) {
        self.pending
            .append
            .entry(series.into())
            .or_default()
            .push(point);
    }

    /// Adds an event to the timeline, stamped with the show clock. Returns its id.
    pub fn event(&mut self, draft: DocEventDraft) -> u64 {
        self.next_event += 1;
        self.pending.events.push(PostedEvent {
            event: DocEvent {
                id: self.next_event,
                at_ms: self.now_ms,
                kind: draft.kind,
                text: draft.text,
                seat_id: draft.seat_id,
                data: draft.data,
                private: false,
            },
            visibility: draft.visibility,
        });
        self.next_event
    }

    pub fn public(&self) -> &Value {
        &self.public
    }

    pub fn seat(&self, seat_id: &str) -> Option<&Value> {
        self.seats.get(seat_id)
    }

    pub fn admin(&self) -> &Value {
        &self.admin
    }

    /// Whether anything changed since the last publish.
    pub fn is_dirty(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Takes what changed, for publishing.
    pub(crate) fn take(&mut self) -> DocPatch {
        std::mem::take(&mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn patch() -> DocPatch {
        let mut writer = DocWriter::default();
        writer.set_public(json!({"round": 1}));
        writer.set_seat("s1", json!({"stack": 10}));
        writer.set_spectator("c1", json!({"chips": 5}));
        writer.set_admin(json!({"coin": "heads"}));
        writer.append("pot", json!([0, 3]));
        writer.event(DocEventDraft::new("chat", "hi"));
        writer.event(DocEventDraft::new("tip", "psst").to(Visibility::Seat("s1".into())));
        let mut patch = writer.take();
        patch.stage = 0;
        patch.clock_ms = 100;
        patch
    }

    #[test]
    fn redaction_replaces_whole_lines_only() {
        let texts = vec!["Buy every dip".to_string()];
        let mut value = json!({
            "lines": [{"text": "Buy every dip"}, {"text": "Buy every dip now"}],
            "prompt": "Follow the trend.\nBuy every dip\nNever hold more than half.",
            "tail": "Hold.\nBuy every dip",
            "say": "I said Buy every dip",
            "n": 3,
        });
        assert_eq!(redact(&mut value, &texts), 3);
        assert_eq!(value["lines"][0]["text"], REMOVED);
        assert_eq!(value["lines"][1]["text"], "Buy every dip now");
        assert_eq!(
            value["prompt"],
            "Follow the trend.\n[removed]\nNever hold more than half."
        );
        assert_eq!(value["tail"], "Hold.\n[removed]");
        assert_eq!(value["say"], "I said Buy every dip");
        assert_eq!(redact(&mut value, &[String::new()]), 0);
    }

    #[test]
    fn each_tier_gets_only_its_part() {
        let patch = patch();
        let public = patch.cut(&Viewer::Public).unwrap();
        assert!(public.mine.is_none() && public.admin.is_none());
        assert_eq!(public.events.as_ref().unwrap().len(), 1);
        let seat = patch.cut(&Viewer::Seat("s1".into())).unwrap();
        assert_eq!(seat.mine, Some(json!({"stack": 10})));
        let events = seat.events.unwrap();
        assert_eq!(events.len(), 2);
        assert!(events[1].private && !events[0].private);
        let other = patch.cut(&Viewer::Seat("s2".into())).unwrap();
        assert!(other.mine.is_none());
        let fan = patch.cut(&Viewer::Spectator("c1".into())).unwrap();
        assert_eq!(fan.mine, Some(json!({"chips": 5})));
        let admin = patch.cut(&Viewer::Admin).unwrap();
        assert_eq!(admin.admin, Some(json!({"coin": "heads"})));
        assert_eq!(admin.events.unwrap().len(), 2);
        let text = serde_json::to_string(&patch.cut(&Viewer::Public).unwrap()).unwrap();
        assert!(
            !text.contains("\"mine\"") && !text.contains("heads"),
            "{text}"
        );
    }

    #[test]
    fn unchanged_values_are_not_sent_again_and_a_patch_for_someone_else_is_nothing() {
        let mut writer = DocWriter::default();
        writer.set_public(json!(1));
        writer.take();
        writer.set_public(json!(1));
        assert!(!writer.is_dirty());
        writer.set_seat("s1", json!(2));
        let mut patch = writer.take();
        patch.clock_ms = 5;
        assert!(patch.cut(&Viewer::Public).is_none());
        assert!(patch.cut(&Viewer::Seat("s1".into())).is_some());
    }

    #[test]
    fn a_snapshot_is_the_sum_of_the_patches_as_the_viewer_sees_it() {
        let mut state = DocState::new(0);
        state.apply(&patch());
        let mut more = DocPatch {
            clock_ms: 200,
            ..DocPatch::default()
        };
        more.append.insert("pot".into(), vec![json!([100, 4])]);
        state.apply(&more);
        let seat = state.snapshot(&Viewer::Seat("s1".into()));
        assert_eq!(seat.clock_ms, 200);
        assert_eq!(seat.series["pot"].len(), 2);
        assert_eq!(seat.mine, json!({"stack": 10}));
        assert_eq!(seat.admin, Value::Null);
        let public = state.snapshot(&Viewer::Public);
        assert_eq!(public.events.len(), 1);
        assert_eq!(public.mine, Value::Null);
    }
}
