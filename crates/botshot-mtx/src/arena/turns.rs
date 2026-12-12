//! The bot's side of MTX's turn protocol (`mtx-turn-1`), split so the engine can hold a step.
//!
//! MTX's own `Turns::next` answers `done` for the previous step and waits for the next one in a
//! single call. The arena needs the two apart: `observe` waits for a step, and `release`,
//! which may come much later, answers `done`. The messages are MTX's own public type.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use mtx_core::turns::{Hello, Message, PROTOCOL, Step};

/// The arena's end of the turn socket.
pub(crate) struct TurnStream {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

/// What the world sent next.
pub(crate) enum Next {
    Step(Step),
    /// MTX said the session is over, or closed its end.
    End,
}

impl TurnStream {
    /// Reads MTX's hello and answers `ready`. `wait` bounds the read: MTX sends the hello as
    /// soon as `connect` returns.
    pub(crate) fn open(stream: UnixStream, wait: Duration) -> Result<(Self, Hello), String> {
        let writer = stream
            .try_clone()
            .map_err(|e| format!("the turn socket: {e}"))?;
        let mut turns = Self {
            reader: BufReader::new(stream),
            writer,
        };
        turns.set_wait(Some(wait))?;
        let hello = match turns.read()? {
            Some(Message::Hello(hello)) if hello.protocol == PROTOCOL => hello,
            Some(Message::Hello(hello)) => {
                return Err(format!(
                    "MTX speaks turn protocol {}, not {PROTOCOL}",
                    hello.protocol
                ));
            }
            other => return Err(format!("expected MTX's hello, got {other:?}")),
        };
        turns.write(&Message::Ready)?;
        Ok((turns, hello))
    }

    /// How long a read may wait before it fails. `None` waits for ever.
    pub(crate) fn set_wait(&mut self, wait: Option<Duration>) -> Result<(), String> {
        self.reader
            .get_ref()
            .set_read_timeout(wait)
            .map_err(|e| format!("the turn socket: {e}"))
    }

    /// Blocks until MTX hands over the next step, or ends the session.
    pub(crate) fn next(&mut self) -> Result<Next, String> {
        loop {
            match self.read()? {
                Some(Message::Step(step)) => return Ok(Next::Step(step)),
                Some(Message::End) | None => return Ok(Next::End),
                Some(_) => continue,
            }
        }
    }

    /// Lets the world move on from step `k`.
    pub(crate) fn done(&mut self, k: u64) -> Result<(), String> {
        self.write(&Message::Done { k })
    }

    fn read(&mut self) -> Result<Option<Message>, String> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => Ok(None),
            Ok(_) => serde_json::from_str(&line)
                .map(Some)
                .map_err(|e| format!("a turn message MTX sent does not parse: {e}")),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Err("MTX sent nothing within the wait".to_string())
            }
            // MTX closing its end mid-read is the end of the session, as a clean close is.
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => Ok(None),
            Err(e) => Err(format!("the turn socket: {e}")),
        }
    }

    fn write(&mut self, message: &Message) -> Result<(), String> {
        let mut line = serde_json::to_string(message).map_err(|e| e.to_string())?;
        line.push('\n');
        match self.writer.write_all(line.as_bytes()) {
            // MTX has already ended the session and closed its end: nobody is left to tell.
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
            other => other.map_err(|e| format!("the turn socket: {e}")),
        }
    }

    /// Closes both directions. MTX then fails every remaining turn at once and runs the
    /// session to its end.
    pub(crate) fn close(self) {
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(stream: &mut UnixStream, message: &Message) {
        let mut line = serde_json::to_string(message).unwrap();
        line.push('\n');
        stream.write_all(line.as_bytes()).unwrap();
    }

    fn receive(reader: &mut BufReader<UnixStream>) -> Message {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn hello() -> Hello {
        Hello {
            protocol: PROTOCOL.into(),
            steps: 2,
            slots_per_step: 2,
            start_slot: 10,
            end_slot: 14,
            turn_wall_ms: 120_000,
            reports: None,
            seed: None,
        }
    }

    #[test]
    fn a_step_is_answered_only_when_released() {
        let (mut mtx, ours) = UnixStream::pair().unwrap();
        send(&mut mtx, &Message::Hello(hello()));
        let (mut turns, got) = TurnStream::open(ours, Duration::from_secs(5)).unwrap();
        assert_eq!(got.steps, 2);
        let mut from_arena = BufReader::new(mtx.try_clone().unwrap());
        assert_eq!(receive(&mut from_arena), Message::Ready);

        send(&mut mtx, &Message::Step(Step::new(0, 12, false)));
        let Next::Step(step) = turns.next().unwrap() else {
            panic!("expected a step");
        };
        assert_eq!(step.k, 0);
        // Nothing reaches MTX until the arena releases the step.
        mtx.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let mut probe = String::new();
        assert!(from_arena.read_line(&mut probe).is_err());
        turns.done(0).unwrap();
        mtx.set_read_timeout(None).unwrap();
        assert_eq!(receive(&mut from_arena), Message::Done { k: 0 });

        send(&mut mtx, &Message::End);
        assert!(matches!(turns.next().unwrap(), Next::End));
    }

    #[test]
    fn a_closed_socket_ends_the_session_and_a_silent_one_times_out() {
        let (mtx, ours) = UnixStream::pair().unwrap();
        let error = TurnStream::open(ours, Duration::from_millis(50))
            .err()
            .expect("no hello within the wait");
        assert!(error.contains("within the wait"), "{error}");
        drop(mtx);

        let (mut mtx, ours) = UnixStream::pair().unwrap();
        send(&mut mtx, &Message::Hello(hello()));
        let (mut turns, _) = TurnStream::open(ours, Duration::from_secs(5)).unwrap();
        drop(mtx);
        assert!(matches!(turns.next().unwrap(), Next::End));
    }

    #[test]
    fn another_protocol_is_refused() {
        let (mut mtx, ours) = UnixStream::pair().unwrap();
        send(
            &mut mtx,
            &Message::Hello(Hello {
                protocol: "mtx-turn-2".into(),
                ..hello()
            }),
        );
        let error = TurnStream::open(ours, Duration::from_secs(5))
            .err()
            .expect("refused");
        assert!(error.contains("mtx-turn-2"), "{error}");
    }
}
