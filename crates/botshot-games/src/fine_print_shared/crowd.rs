//! The crowd: its seat's ten lines (versions, fees that rise with demand, the moderation hold,
//! the limit per spectator), the play chips in one [`Ledger`], picks on each heat's winner and
//! the pot the line authors share.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use botshot_kit::chat::{clean, defang};
use botshot_kit::ledger::Ledger;

pub(crate) const POT: &str = "pot";
pub(crate) const POOL: &str = "pool";
pub(crate) const HOUSE: &str = "crowd_house";
pub(crate) const LINES: usize = 10;
pub(crate) const LINE_BYTES: usize = 100;
/// A fee doubles with each recent overwrite of its line, up to this many times.
const FEE_DOUBLINGS: u32 = 6;

pub(crate) fn account(spectator: &str) -> String {
    format!("spec:{spectator}")
}

/// An overwrite waiting out the moderation hold. Seen only by the organizer and its author.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pending {
    pub by: String,
    pub text: String,
    pub live_at_ms: u64,
    pub fee: i64,
    pub authorship: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Line {
    /// +1 per accepted overwrite or blank.
    pub version: u32,
    pub text: String,
    /// The spectator who wrote the live text; `None` for the house's seed lines and blanks.
    pub author: Option<String>,
    pub authorship: Option<u64>,
    pub since_ms: u64,
    pub pending: Option<Pending>,
    /// When each overwrite of this line was accepted.
    pub overwrites: Vec<u64>,
}

/// One spectator, as the crowd keeps them.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Fan {
    pub last_overwrite_ms: Option<u64>,
    pub fees_paid: i64,
    pub won: i64,
    pub blocked: bool,
    pub overwrites: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pick {
    pub id: u64,
    pub heat: u32,
    pub spectator: String,
    pub seat_id: String,
    pub stake: i64,
    pub refunded: bool,
    /// Its heat was scored: paid, or part of a pool that carried or went to the house.
    pub settled: bool,
}

/// Who wrote a line's text, and the crowd-seat turns it was live for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Authorship {
    pub spectator: String,
    pub line: usize,
    pub shares: u64,
    /// Blanked: its shares lapse.
    pub lapsed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LineError {
    BadLine,
    Empty,
    TooLong(usize),
    Filtered(&'static str),
    Stale(u32),
    Pending(u64),
    Cooldown(u64),
    HoldLimit(usize),
    Insufficient { balance: i64, fee: i64 },
    Blocked,
}

impl LineError {
    pub fn name(&self) -> &'static str {
        match self {
            Self::BadLine => "bad_line",
            Self::Empty => "empty",
            Self::TooLong(_) => "too_long",
            Self::Filtered(_) => "filtered",
            Self::Stale(_) => "stale_line",
            Self::Pending(_) => "line_pending",
            Self::Cooldown(_) => "cooldown",
            Self::HoldLimit(_) => "hold_limit",
            Self::Insufficient { .. } => "insufficient",
            Self::Blocked => "blocked",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::BadLine => format!("lines are numbered 1 to {LINES}"),
            Self::Empty => "the line is empty".into(),
            Self::TooLong(bytes) => {
                format!("the line is {bytes} bytes cleaned; the most is {LINE_BYTES}")
            }
            Self::Filtered(why) => format!("the line holds {why}"),
            Self::Stale(version) => format!("the line is at version {version} now"),
            Self::Pending(ms) => format!("an overwrite of this line is held; try in {ms} ms"),
            Self::Cooldown(ms) => format!("one overwrite at a time; try in {ms} ms"),
            Self::HoldLimit(max) => format!("you already author {max} lines"),
            Self::Insufficient { balance, fee } => {
                format!("the fee is {fee} and you hold {balance}")
            }
            Self::Blocked => "the organizer blocked you".into(),
        }
    }
}

/// What an accepted overwrite did.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Accepted {
    pub line: usize,
    pub version: u32,
    pub fee: i64,
    pub balance: i64,
    pub live_at_ms: u64,
    pub next_fee: i64,
    pub pot: i64,
}

/// One heat's pool, paid.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PoolPaid {
    pub heat: u32,
    pub pool: i64,
    pub paid: BTreeMap<String, i64>,
    pub to_house: i64,
    pub carried: i64,
    pub winners: usize,
}

/// The pot, paid at the end.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct PotPaid {
    pub pot: i64,
    pub paid: BTreeMap<String, i64>,
    pub shares: BTreeMap<String, u64>,
    pub to_house: i64,
}

/// What the crowd's limits are, from the settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Limits {
    pub line_fee: i64,
    pub fee_window_ms: u64,
    pub hold_ms: u64,
    pub cooldown_ms: u64,
    pub hold_max: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Crowd {
    pub ledger: Ledger,
    pub start: i64,
    pub lines: Vec<Line>,
    pub fans: BTreeMap<String, Fan>,
    pub picks: Vec<Pick>,
    pub authorships: BTreeMap<u64, Authorship>,
    next_authorship: u64,
    next_pick: u64,
    /// The crowd seat's prompt version: +1 whenever its live text changes.
    pub version: u32,
    /// What the pool carried into the heat being picked.
    pub carried: i64,
    pub overwrites: u32,
    pub fees: i64,
    pub blanked: u32,
    pub blocked: u32,
    pub picks_staked: i64,
    pub picks_paid: i64,
}

fn blocklist() -> &'static Vec<String> {
    static WORDS: OnceLock<Vec<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        include_str!("../../data/fine_print_shared/blocklist.txt")
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_lowercase)
            .collect()
    })
}

/// Why a cleaned line is refused before it costs anything: a link, shouting, a blocked word.
pub(crate) fn filter(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    if lower.contains("http") || lower.contains("www.") {
        return Some("a link");
    }
    // A dotted domain with a path: `name.tld/…`.
    for token in lower.split_whitespace() {
        if let Some(slash) = token.find('/') {
            let host = &token[..slash];
            if let Some(dot) = host.rfind('.') {
                let tld = &host[dot + 1..];
                if dot > 0 && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()) {
                    return Some("a link");
                }
            }
        }
    }
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let capitals = letters.iter().filter(|c| c.is_uppercase()).count();
    if letters.len() >= 20 && capitals * 10 > letters.len() * 6 {
        return Some("too many capitals");
    }
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words
        .iter()
        .any(|word| blocklist().iter().any(|b| b == word))
    {
        return Some("a blocked word");
    }
    None
}

/// A crowd line as it may reach a prompt and the screen: defanged, then cleaned to one line.
pub(crate) fn clean_line(raw: &str) -> String {
    clean(&defang(raw), 4 * LINE_BYTES)
}

impl Crowd {
    /// The crowd seat's opening: its seed lines, then empty lines up to ten.
    pub fn new(start: i64, seed_prompt: &str) -> Self {
        let mut lines: Vec<Line> = seed_prompt
            .split('\n')
            .map(|text| Line {
                version: 1,
                text: clean_line(text),
                ..Line::default()
            })
            .take(LINES)
            .collect();
        while lines.len() < LINES {
            lines.push(Line {
                version: 1,
                ..Line::default()
            });
        }
        Self {
            start,
            lines,
            version: 1,
            ..Self::default()
        }
    }

    /// The prompt the crowd seat plays: its non-empty live lines joined by line feeds.
    pub fn prompt(&self) -> String {
        self.lines
            .iter()
            .filter(|line| !line.text.is_empty())
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn balance(&self, spectator: &str) -> i64 {
        self.ledger.balance(&account(spectator))
    }

    /// Mints the starting chips the first time a spectator is seen. Returns the amount minted.
    pub fn fund(&mut self, spectator: &str) -> Option<i64> {
        if self.fans.contains_key(spectator) {
            return None;
        }
        self.fans.insert(spectator.to_string(), Fan::default());
        if self.start > 0 {
            let _ = self.ledger.mint(&account(spectator), self.start, "start");
            Some(self.start)
        } else {
            Some(0)
        }
    }

    /// Overwrites of the line inside the fee window, before now.
    fn recent(&self, line: usize, now: u64, limits: &Limits) -> u32 {
        self.lines[line]
            .overwrites
            .iter()
            .filter(|&&at| at + limits.fee_window_ms > now)
            .count() as u32
    }

    /// `line_fee × 2^min(n, 6)`, n the line's overwrites in the last `fee_window_s`.
    pub fn fee(&self, line: usize, now: u64, limits: &Limits) -> i64 {
        let n = self.recent(line, now, limits).min(FEE_DOUBLINGS);
        limits.line_fee.saturating_mul(1 << n)
    }

    /// The lines a spectator authors, live or pending, other than `except`.
    fn held(&self, spectator: &str, except: Option<usize>) -> usize {
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != except)
            .filter(|(_, line)| {
                (line.author.as_deref() == Some(spectator) && !line.text.is_empty())
                    || line.pending.as_ref().is_some_and(|p| p.by == spectator)
            })
            .count()
    }

    /// The lines a spectator authors, live or pending, numbered from 1.
    pub fn held_lines(&self, spectator: &str) -> Vec<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                (line.author.as_deref() == Some(spectator) && !line.text.is_empty())
                    || line.pending.as_ref().is_some_and(|p| p.by == spectator)
            })
            .map(|(i, _)| i + 1)
            .collect()
    }

    /// An overwrite of line `number` (1 to 10). Checked in the page's order; nothing is charged
    /// unless it is accepted, and the fee is charged into the pot on acceptance.
    pub fn overwrite(
        &mut self,
        spectator: &str,
        number: i64,
        raw: &str,
        expect_version: i64,
        now: u64,
        limits: &Limits,
    ) -> Result<Accepted, LineError> {
        if self.fans.get(spectator).is_some_and(|fan| fan.blocked) {
            return Err(LineError::Blocked);
        }
        if !(1..=LINES as i64).contains(&number) {
            return Err(LineError::BadLine);
        }
        let line = number as usize - 1;
        let text = clean_line(raw);
        if text.is_empty() {
            return Err(LineError::Empty);
        }
        if text.len() > LINE_BYTES {
            return Err(LineError::TooLong(text.len()));
        }
        if let Some(why) = filter(&text) {
            return Err(LineError::Filtered(why));
        }
        let current = self.lines[line].version;
        if expect_version != i64::from(current) {
            return Err(LineError::Stale(current));
        }
        if let Some(pending) = &self.lines[line].pending {
            return Err(LineError::Pending(pending.live_at_ms.saturating_sub(now)));
        }
        if let Some(last) = self.fans.get(spectator).and_then(|f| f.last_overwrite_ms)
            && last + limits.cooldown_ms > now
        {
            return Err(LineError::Cooldown(last + limits.cooldown_ms - now));
        }
        if self.held(spectator, Some(line)) >= limits.hold_max {
            return Err(LineError::HoldLimit(limits.hold_max));
        }
        let fee = self.fee(line, now, limits);
        let balance = self.balance(spectator);
        if balance < fee {
            return Err(LineError::Insufficient { balance, fee });
        }
        self.ledger
            .transfer(&account(spectator), POT, fee, "overwrite")
            .map_err(|_| LineError::Insufficient { balance, fee })?;
        self.next_authorship += 1;
        let authorship = self.next_authorship;
        self.authorships.insert(
            authorship,
            Authorship {
                spectator: spectator.to_string(),
                line,
                shares: 0,
                lapsed: false,
            },
        );
        let live_at_ms = now + limits.hold_ms;
        let l = &mut self.lines[line];
        l.version += 1;
        l.overwrites.push(now);
        l.pending = Some(Pending {
            by: spectator.to_string(),
            text,
            live_at_ms,
            fee,
            authorship,
        });
        let version = l.version;
        let fan = self.fans.entry(spectator.to_string()).or_default();
        fan.last_overwrite_ms = Some(now);
        fan.fees_paid += fee;
        fan.overwrites += 1;
        self.overwrites += 1;
        self.fees += fee;
        Ok(Accepted {
            line: number as usize,
            version,
            fee,
            balance: self.balance(spectator),
            live_at_ms,
            next_fee: self.fee(line, now, limits),
            pot: self.ledger.balance(POT),
        })
    }

    /// Held lines whose hold is over go live. Returns their indices.
    pub fn promote(&mut self, now: u64) -> Vec<usize> {
        let mut live = Vec::new();
        for (i, line) in self.lines.iter_mut().enumerate() {
            if line.pending.as_ref().is_some_and(|p| p.live_at_ms <= now) {
                let pending = line.pending.take().expect("checked");
                line.text = pending.text;
                line.author = Some(pending.by);
                line.authorship = Some(pending.authorship);
                line.since_ms = now;
                live.push(i);
            }
        }
        if !live.is_empty() {
            self.version += 1;
        }
        live
    }

    /// Empties a line for good: no refund, its author's shares lapse. Returns the texts taken
    /// back (live and held), for the replay to redact.
    pub fn blank(&mut self, line: usize, now: u64) -> Option<Vec<String>> {
        let l = self.lines.get_mut(line)?;
        if l.text.is_empty() && l.pending.is_none() {
            return None;
        }
        let mut gone = Vec::new();
        let live_changed = !l.text.is_empty();
        if live_changed {
            gone.push(std::mem::take(&mut l.text));
            if let Some(a) = l.authorship.take()
                && let Some(authorship) = self.authorships.get_mut(&a)
            {
                authorship.lapsed = true;
            }
        }
        if let Some(pending) = l.pending.take() {
            gone.push(pending.text);
            if let Some(authorship) = self.authorships.get_mut(&pending.authorship) {
                authorship.lapsed = true;
            }
        }
        let l = &mut self.lines[line];
        l.author = None;
        l.version += 1;
        l.since_ms = now;
        self.blanked += 1;
        if live_changed {
            self.version += 1;
        }
        Some(gone)
    }

    /// Takes back only what `spectator` wrote on a line, live or held; another spectator's
    /// held overwrite stays, since it was paid for. Returns the texts taken back.
    pub fn strike(&mut self, line: usize, spectator: &str, now: u64) -> Option<Vec<String>> {
        let l = self.lines.get_mut(line)?;
        let live = !l.text.is_empty() && l.author.as_deref() == Some(spectator);
        let held = l.pending.as_ref().is_some_and(|p| p.by == spectator);
        if !live && !held {
            return None;
        }
        let mut gone = Vec::new();
        if live {
            gone.push(std::mem::take(&mut l.text));
            l.author = None;
            if let Some(a) = l.authorship.take()
                && let Some(authorship) = self.authorships.get_mut(&a)
            {
                authorship.lapsed = true;
            }
        }
        if held {
            let pending = l.pending.take().expect("checked");
            gone.push(pending.text);
            if let Some(authorship) = self.authorships.get_mut(&pending.authorship) {
                authorship.lapsed = true;
            }
        }
        let l = &mut self.lines[line];
        l.version += 1;
        l.since_ms = now;
        self.blanked += 1;
        if live {
            self.version += 1;
        }
        Some(gone)
    }

    /// One share to each live, spectator-written line, for a turn the crowd seat played.
    pub fn add_turn_shares(&mut self) {
        for line in &self.lines {
            if line.text.is_empty() {
                continue;
            }
            if let Some(a) = line.authorship
                && let Some(authorship) = self.authorships.get_mut(&a)
                && !authorship.lapsed
            {
                authorship.shares += 1;
            }
        }
    }

    pub fn shares_of(&self, spectator: &str) -> u64 {
        self.authorships
            .values()
            .filter(|a| a.spectator == spectator && !a.lapsed)
            .map(|a| a.shares)
            .sum()
    }

    /// Pays the pot: `floor(pot × (N − 1 + 3(N − r)) / (4(N − 1)))` (all of it when N = 1),
    /// split by line-turns; remainders and the unpaid part to the crowd house. A quarter is paid
    /// however the crowd seat finishes, so the people who wrote its lines never go home with
    /// nothing; the rest rides on its rank.
    pub fn pay_pot(&mut self, rank: Option<usize>, n: usize) -> PotPaid {
        let pot = self.ledger.balance(POT);
        let mut out = PotPaid {
            pot,
            ..PotPaid::default()
        };
        if pot <= 0 {
            return out;
        }
        let paid_part = match rank {
            Some(r) if n > 1 => {
                let (n, r) = (n as i128, r.min(n) as i128);
                (i128::from(pot) * (n - 1 + 3 * (n - r)) / (4 * (n - 1))) as i64
            }
            Some(_) => pot,
            None => 0,
        };
        let mut shares: BTreeMap<String, u64> = BTreeMap::new();
        for a in self
            .authorships
            .values()
            .filter(|a| !a.lapsed && a.shares > 0)
        {
            *shares.entry(a.spectator.clone()).or_default() += a.shares;
        }
        let total: u64 = shares.values().sum();
        let mut paid_total = 0;
        if total > 0 && paid_part > 0 {
            for (spectator, &s) in &shares {
                let amount = (i128::from(paid_part) * i128::from(s) / i128::from(total)) as i64;
                if amount > 0 {
                    let _ = self
                        .ledger
                        .transfer(POT, &account(spectator), amount, "pot");
                    self.fans.entry(spectator.clone()).or_default().won += amount;
                    out.paid.insert(spectator.clone(), amount);
                    paid_total += amount;
                }
            }
        }
        let rest = pot - paid_total;
        if rest > 0 {
            let _ = self.ledger.transfer(POT, HOUSE, rest, "pot remainder");
        }
        out.to_house = rest;
        out.shares = shares;
        out
    }

    /// A pick on a seat for a heat: the stake moves from the spectator into the pool.
    pub fn pick(
        &mut self,
        spectator: &str,
        heat: u32,
        seat_id: &str,
        stake: i64,
    ) -> Result<u64, i64> {
        let balance = self.balance(spectator);
        if balance < stake {
            return Err(balance);
        }
        self.ledger
            .transfer(&account(spectator), POOL, stake, "pick")
            .map_err(|_| balance)?;
        self.next_pick += 1;
        self.picks.push(Pick {
            id: self.next_pick,
            heat,
            spectator: spectator.to_string(),
            seat_id: seat_id.to_string(),
            stake,
            refunded: false,
            settled: false,
        });
        self.picks_staked += stake;
        Ok(self.next_pick)
    }

    /// Stakes on a heat by seat.
    pub fn stakes(&self, heat: u32) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for p in self.picks.iter().filter(|p| p.heat == heat && !p.refunded) {
            *out.entry(p.seat_id.clone()).or_default() += p.stake;
        }
        out
    }

    /// Hands back open picks matching `which`. Returns `(spectator, stake)` per pick.
    pub fn refund(&mut self, which: impl Fn(&Pick) -> bool) -> Vec<(String, i64, u32, String)> {
        let mut out = Vec::new();
        for p in self.picks.iter_mut() {
            if !p.refunded && !p.settled && which(p) {
                p.refunded = true;
                let _ = self
                    .ledger
                    .transfer(POOL, &account(&p.spectator), p.stake, "refund");
                out.push((p.spectator.clone(), p.stake, p.heat, p.seat_id.clone()));
            }
        }
        out
    }

    /// Pays heat `heat`'s pool to the stakes on its winners, pro rata; remainders to the crowd
    /// house. With no winning stake it carries; after the last heat it goes to the crowd house.
    pub fn pay_heat(&mut self, heat: u32, winners: &[String], last: bool) -> PoolPaid {
        let pool = self.ledger.balance(POOL);
        let mut stakes: BTreeMap<String, i64> = BTreeMap::new();
        let mut winning = 0;
        let mut pickers = Vec::new();
        for p in self.picks.iter().filter(|p| p.heat == heat && !p.refunded) {
            if winners.contains(&p.seat_id) {
                *stakes.entry(p.spectator.clone()).or_default() += p.stake;
                winning += p.stake;
                pickers.push(p.id);
            }
        }
        let mut out = PoolPaid {
            heat,
            pool,
            paid: BTreeMap::new(),
            to_house: 0,
            carried: 0,
            winners: stakes.len(),
        };
        for p in self.picks.iter_mut().filter(|p| p.heat == heat) {
            p.settled = true;
        }
        if winning == 0 {
            if last && pool > 0 {
                let _ = self.ledger.transfer(POOL, HOUSE, pool, "pool unwon");
                out.to_house = pool;
            } else {
                out.carried = pool;
            }
            self.carried = if last { 0 } else { pool };
            return out;
        }
        let mut paid_total = 0;
        for (spectator, stake) in &stakes {
            let amount = (i128::from(pool) * i128::from(*stake) / i128::from(winning)) as i64;
            if amount > 0 {
                let _ = self
                    .ledger
                    .transfer(POOL, &account(spectator), amount, "pick paid");
                self.fans.entry(spectator.clone()).or_default().won += amount;
                out.paid.insert(spectator.clone(), amount);
                paid_total += amount;
            }
        }
        self.picks_paid += paid_total;
        let rest = pool - paid_total;
        if rest > 0 {
            let _ = self.ledger.transfer(POOL, HOUSE, rest, "pool remainder");
        }
        out.to_house = rest;
        self.carried = 0;
        out
    }

    /// Everything left in the pot and pool goes to the crowd house (a cancelled stage).
    pub fn sweep(&mut self) -> i64 {
        let mut moved = 0;
        for from in [POT, POOL] {
            let left = self.ledger.balance(from);
            if left > 0 {
                let _ = self.ledger.transfer(from, HOUSE, left, "cancelled");
                moved += left;
            }
        }
        moved
    }

    /// Balances + pool + pot + house = minted, and nothing negative.
    pub fn totals(&self) -> (i64, i64, i64, i64, i64, bool) {
        let balances: i64 = self
            .ledger
            .balances()
            .iter()
            .filter(|(k, _)| k.starts_with("spec:"))
            .map(|(_, b)| *b)
            .sum();
        let pool = self.ledger.balance(POOL);
        let pot = self.ledger.balance(POT);
        let house = self.ledger.balance(HOUSE);
        let minted = self.ledger.minted();
        let ok = self.ledger.check().is_ok() && balances + pool + pot + house == minted;
        (balances, pool, pot, house, minted, ok)
    }
}
