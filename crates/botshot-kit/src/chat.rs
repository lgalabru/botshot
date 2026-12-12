//! A chat room for seats, models and the crowd (`docs/platform.md`, section 9): a length cap, a
//! per-sender rate limit on the show clock, text cleaned for the screen, and a bounded history
//! that can be rendered as plain text for a model's context.

use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: u64,
    pub at_ms: u64,
    pub from: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatError {
    /// Nothing was left after cleaning.
    Empty,
    /// The sender spoke too recently; they may speak again at this show-clock time.
    TooSoon { next_at_ms: u64 },
}

impl std::fmt::Display for ChatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "the message is empty"),
            Self::TooSoon { next_at_ms } => write!(f, "too soon; try again at {next_at_ms} ms"),
        }
    }
}

impl std::error::Error for ChatError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRoom {
    /// The most bytes a message may hold after cleaning.
    pub max_bytes: usize,
    /// The least time between two messages from one sender, on the show clock.
    pub min_gap_ms: u64,
    /// How many messages are kept.
    pub history: usize,
    messages: VecDeque<ChatMessage>,
    next_id: u64,
    last_by_sender: HashMap<String, u64>,
}

impl ChatRoom {
    pub fn new(max_bytes: usize, min_gap_ms: u64, history: usize) -> Self {
        Self {
            max_bytes,
            min_gap_ms,
            history: history.max(1),
            messages: VecDeque::new(),
            next_id: 0,
            last_by_sender: HashMap::new(),
        }
    }

    /// Cleans and posts a message, or says why not. A refused message does not count against
    /// the sender's rate limit.
    pub fn post(&mut self, from: &str, text: &str, at_ms: u64) -> Result<&ChatMessage, ChatError> {
        if let Some(&last) = self.last_by_sender.get(from) {
            let next_at_ms = last.saturating_add(self.min_gap_ms);
            if at_ms < next_at_ms {
                return Err(ChatError::TooSoon { next_at_ms });
            }
        }
        let text = clean(text, self.max_bytes);
        if text.is_empty() {
            return Err(ChatError::Empty);
        }
        self.last_by_sender.insert(from.to_string(), at_ms);
        let message = ChatMessage {
            id: self.next_id,
            at_ms,
            from: clean(from, 64),
            text,
        };
        self.next_id += 1;
        self.messages.push_back(message);
        while self.messages.len() > self.history {
            self.messages.pop_front();
        }
        Ok(self.messages.back().expect("just pushed"))
    }

    /// The kept messages, oldest first.
    pub fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.iter()
    }

    /// Messages with an id at or after `id`, for sending only what is new.
    pub fn since(&self, id: u64) -> impl Iterator<Item = &ChatMessage> {
        self.messages.iter().filter(move |message| message.id >= id)
    }

    /// The last `n` messages as plain text, one per line, oldest first: `[12.3s] name: text`.
    pub fn render(&self, n: usize) -> String {
        let skip = self.messages.len().saturating_sub(n);
        self.messages
            .iter()
            .skip(skip)
            .map(|message| {
                format!(
                    "[{}.{}s] {}: {}",
                    message.at_ms / 1000,
                    (message.at_ms % 1000) / 100,
                    message.from,
                    message.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Text made safe for the screen: control and formatting characters removed, runs of
/// whitespace collapsed to one space, trimmed, and cut to `max_bytes` on a character boundary.
pub fn clean(text: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max_bytes));
    let mut pending_space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if c.is_control() || is_invisible(c) {
            continue;
        }
        let extra = c.len_utf8() + usize::from(pending_space);
        if out.len() + extra > max_bytes {
            break;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(c);
    }
    out
}

/// Characters that change how text is laid out without being visible: bidirectional overrides
/// and zero-width marks, which could make a message read differently from what it contains.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cleaned_for_the_screen() {
        assert_eq!(clean("  hello \n\t world\u{0007}  ", 100), "hello world");
        assert_eq!(clean("a\u{202E}b\u{200B}c", 100), "abc");
        assert_eq!(clean("\n\n", 100), "");
        // Cut on a character boundary: "é" is two bytes.
        assert_eq!(clean("héllo", 2), "h");
        assert_eq!(clean("héllo", 3), "hé");
        assert_eq!(clean("ab cd", 3), "ab", "no trailing space at the cut");
    }

    #[test]
    fn senders_are_rate_limited_on_the_show_clock() {
        let mut room = ChatRoom::new(20, 1000, 10);
        room.post("ana", "first", 0).unwrap();
        assert_eq!(
            room.post("ana", "again", 500),
            Err(ChatError::TooSoon { next_at_ms: 1000 })
        );
        room.post("bo", "hi", 500).unwrap();
        room.post("ana", "again", 1000).unwrap();
        assert_eq!(room.post("bo", "   ", 5000), Err(ChatError::Empty));
        // The empty message did not use up bo's turn.
        room.post("bo", "ok", 5000).unwrap();
        let long = room.post("cy", &"x".repeat(50), 6000).unwrap();
        assert_eq!(long.text.len(), 20);
    }

    #[test]
    fn history_is_bounded_and_rendered_for_a_model() {
        let mut room = ChatRoom::new(100, 0, 3);
        for (index, name) in ["a", "b", "c", "d"].iter().enumerate() {
            room.post(name, &format!("msg {index}"), index as u64 * 1500)
                .unwrap();
        }
        let kept: Vec<u64> = room.messages().map(|message| message.id).collect();
        assert_eq!(kept, vec![1, 2, 3]);
        assert_eq!(room.since(3).count(), 1);
        assert_eq!(room.render(2), "[3.0s] c: msg 2\n[4.5s] d: msg 3");
        assert_eq!(room.render(10).lines().count(), 3);
    }
}
