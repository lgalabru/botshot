//! Whole games of The Desk on the kit's test host, over many seeds, with the offline desk heads
//! and scripted consoles. Prints what the design page's checks need.
//!
//! `cargo run --release -p botshot-games --example desk_games [scenario] [seeds] [preset]`
//!
//! Scenarios: `houses` (eight seats: the six house desk heads and two team briefs), `nothing`
//! (a desk that hires nothing against one that places agents where its markets suit them),
//! `everything` (a desk that hires every slot everywhere), `before` (an agent deployed just
//! before a change, pulled at the warning or left), `scout` (a scout whose desk acts on its
//! reports, or ignores them), `agents` (each agent of a well-placing desk, by its market's
//! character).
//!
//! `SET=key=value,key=value` overrides the preset's settings, for tuning. `SHOW=1` prints every seed. `ALONE=1` seats two idle console desks in place of the two house
//! fillers, so no other desk trades the markets the scenario is about.

use std::collections::BTreeMap;

use botshot_games::the_desk::TheDesk;
use botshot_kit::testing::{MatchRun, TestMatch};
use botshot_kit::{Actor, EntryDraft, Viewer};
use serde_json::{Value, json};

const HOUSE: [(&str, &str); 6] = [
    ("Steady", "steady"),
    ("Chaser", "chaser"),
    ("Spymaster", "spymaster"),
    ("Quant", "quant"),
    ("Penny", "penny"),
    ("Swarm", "swarm"),
];

/// The preset with the overrides `SET` names.
fn game_for(preset: &str, seed: u64) -> TestMatch {
    let mut game = TestMatch::new(TheDesk).preset(preset).seed(seed);
    for pair in std::env::var("SET").unwrap_or_default().split(',') {
        if let Some((key, value)) = pair.split_once('=') {
            let value: Value = serde_json::from_str(value).unwrap_or_else(|_| value.into());
            game = game.setting(key, value);
        }
    }
    game
}

fn worth(run: &MatchRun, stage: usize, seat: &str) -> f64 {
    run.stages[stage]
        .end
        .as_ref()
        .and_then(|e| e.rows.iter().find(|r| r.seat_id == seat))
        .map_or(f64::NAN, |r| r.score)
}

fn houses(seeds: u64, preset: &str) {
    let mut wins: BTreeMap<String, u32> = BTreeMap::new();
    let mut worths: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut stats: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut roles: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    let mut placed: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for seed in 1..=seeds {
        let mut game = game_for(preset, seed);
        for (name, id) in HOUSE {
            game = game.house(name, id);
        }
        let mut fast = EntryDraft::text("Only pairs and makers; pull everything before a halt.");
        fast.options.insert("pace".into(), json!("fast"));
        let run = game
            .seat("Team", EntryDraft::text("Makers on calm markets, trend agents on movers, a scout where the money is. Act on every warning."))
            .seat("Fast", fast)
            .run();
        let names: BTreeMap<String, String> = run
            .seats
            .iter()
            .map(|s| (s.id.clone(), s.name.clone()))
            .collect();
        if let Some(first) = run.standings.first() {
            *wins.entry(names[&first.seat_id].clone()).or_default() += 1;
        }
        for (k, stage) in run.stages.iter().enumerate() {
            let Some(end) = &stage.end else { continue };
            placements(stage, &mut placed);
            for (role, v) in end.summary["by_role"].as_object().unwrap() {
                let e = roles.entry(role.clone()).or_default();
                e.0 += v["agents"].as_f64().unwrap_or(0.0);
                e.1 += v["pnl"].as_f64().unwrap_or(0.0);
                e.2 += v["wages"].as_f64().unwrap_or(0.0);
            }
            for row in &end.rows {
                let name = names[&row.seat_id].clone();
                worths.entry(name.clone()).or_default().push(row.score);
                let d = &row.detail;
                stats.entry(name).or_default().push(json!({
                    "stage": k, "hires": d["hires"], "recalls": d["recalls"], "moves": d["moves"],
                    "wages": d["wages"], "fees": d["fees"], "trading": d["trading_pnl"],
                    "blown": d["blown_out"], "walk": d["walkouts"],
                }));
            }
        }
    }
    for (role, (n, pnl, wages)) in &roles {
        println!(
            "{role}: agents {n}, trading per agent {:+.0}, wages per agent {:.0}",
            pnl / n,
            wages / n
        );
    }
    if std::env::var("PLACED").is_ok() {
        for (k, v) in &placed {
            println!(
                "placed {k}: n {} mean pnl {:+.0}",
                v.len(),
                v.iter().sum::<f64>() / v.len() as f64
            );
        }
    }
    println!(
        "| Desk head | wins | stages | mean worth | min | max | hires | recalls | moves | wages | fees | trading |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for (name, ws) in &worths {
        let n = ws.len() as f64;
        let mean = ws.iter().sum::<f64>() / n;
        let min = ws.iter().copied().fold(f64::INFINITY, f64::min);
        let max = ws.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let s = &stats[name];
        let avg = |k: &str| s.iter().map(|v| v[k].as_f64().unwrap_or(0.0)).sum::<f64>() / n;
        println!(
            "| {name} | {} | {} | {mean:.0} | {min:.0} | {max:.0} | {:.1} | {:.1} | {:.1} | {:.0} | {:.0} | {:+.0} |",
            wins.get(name).copied().unwrap_or(0),
            ws.len(),
            avg("hires"),
            avg("recalls"),
            avg("moves"),
            avg("wages"),
            avg("fees"),
            avg("trading"),
        );
    }
}

/// Each agent's trading result by its role and its market's true character when it was hired.
fn placements(stage: &botshot_kit::testing::StageRun, out: &mut BTreeMap<String, Vec<f64>>) {
    let Some(opened) = stage
        .records_of("desk.schedule_open")
        .first()
        .map(|v| v["value"].clone())
    else {
        return;
    };
    let events = stage.events(&Viewer::Public);
    let mut pnl: BTreeMap<String, f64> = BTreeMap::new();
    for e in &events {
        if e.kind == "agent_gone" {
            pnl.insert(
                e.data["agent_id"].as_str().unwrap_or("").into(),
                e.data["pnl"].as_f64().unwrap_or(0.0),
            );
        }
    }
    let public = stage.view(&Viewer::Public).public;
    for d in public["desks"].as_array().into_iter().flatten() {
        for a in d["agents"].as_array().into_iter().flatten() {
            if a["status"] != "gone" {
                pnl.insert(
                    a["agent_id"].as_str().unwrap_or("").into(),
                    a["pnl"].as_f64().unwrap_or(0.0),
                );
            }
        }
    }
    for e in &events {
        if e.kind != "hired" {
            continue;
        }
        let role = e.data["role"].as_str().unwrap_or("");
        let target = e.data["target"].as_str().unwrap_or("");
        let mut c = opened["characters"][target]
            .as_str()
            .unwrap_or("?")
            .to_string();
        for ch in opened["changes"].as_array().into_iter().flatten() {
            if ch["target"] != target || ch["at_ms"].as_u64().unwrap_or(0) > e.at_ms {
                continue;
            }
            match ch["kind"].as_str().unwrap_or("") {
                "trend_turn" => c = ch["detail"]["to"].as_str().unwrap_or("").into(),
                "listing" => c = format!("trend {}", ch["detail"]["dir"].as_str().unwrap_or("")),
                "vol_shift" => {
                    c = if ch["detail"]["factor"].as_f64().unwrap_or(1.0) > 1.0 {
                        format!("{} ×3", c.replace(" ×3", ""))
                    } else {
                        c.replace(" ×3", "")
                    }
                }
                _ => {}
            }
        }
        let kind = c.split(' ').next().unwrap_or("").to_string()
            + if c.contains('×') { " ×3" } else { "" };
        if let Some(p) = pnl.get(e.data["agent_id"].as_str().unwrap_or("")) {
            if show_on() && role == "trend" {
                let gone = events
                    .iter()
                    .find(|g| {
                        g.kind == "agent_gone"
                            && g.data["agent_id"] == e.data["agent_id"]
                            && g.data["desk"] == e.data["desk"]
                    })
                    .map(|g| (g.at_ms, g.data["why"].clone()));
                println!(
                    "  {} {} {target} {c} hired {} gone {gone:?} amount {} pnl {p:.0}",
                    e.data["desk"], e.data["agent_id"], e.at_ms, e.data["amount"]
                );
            }
            out.entry(format!("{role} on {kind}")).or_default().push(*p);
        }
    }
}

/// The characters and the schedule a stage drew, from the opened commitment.
fn admin(run: &MatchRun) -> Value {
    let opened = run.stages[0].records_of("desk.schedule_open");
    opened.first().map_or(Value::Null, |v| v["value"].clone())
}

/// Scripted console actions for seat `seat`: take the desk, keep it, and send `orders` at
/// their times.
fn console(mut game: TestMatch, seat: &str, end_ms: u64, orders: &[(u64, Value)]) -> TestMatch {
    let who = || Actor::Seat(seat.to_string());
    game = game.act(0, 0, who(), json!({"type": "take_desk"}));
    let mut t = 5_000;
    while t < end_ms {
        game = game.act(0, t, who(), json!({"type": "hold_desk"}));
        t += 5_000;
    }
    for (at, order) in orders {
        game = game.act(0, *at, who(), order.clone());
    }
    game
}

fn two_desks(preset: &str, seed: u64) -> TestMatch {
    let game = game_for(preset, seed)
        .seat("Console", EntryDraft::text(""))
        .seat("Other", EntryDraft::text(""));
    if std::env::var("ALONE").is_ok() {
        let end = 4_000_000;
        let game = game
            .seat("Idle C", EntryDraft::text(""))
            .seat("Idle D", EntryDraft::text(""));
        let game = console(game, "s3", end, &[]);
        console(game, "s4", end, &[])
    } else {
        game
    }
}

fn settings_ms(preset: &str) -> (u64, u64) {
    let game = two_desks(preset, 1);
    let s = game.settings();
    let setup = s["setup_s"].as_u64().unwrap_or(0) * 1000;
    let trading = s["final_s"].as_u64().unwrap_or(0) * 1000;
    (setup, trading)
}

/// A desk that places agents where each market's character suits the role (makers on ranging
/// markets, thin books first; trend agents on trending ones) and keeps them there as the
/// public picture changes: it pulls agents at a halt's warning and moves a maker off a market
/// once it turns or gets volatile. It reads the starting characters from the opened schedule,
/// as a desk that read its markets perfectly would; after that it uses only public news.
fn placing(opened: &Value, letter: &str, capital: i64, lead_ms: u64) -> Vec<(u64, Value)> {
    placing_with(opened, letter, capital, lead_ms, &React::default())
}

/// How a scripted desk hears news: public news `delay_ms` late (a desk head is asked on a
/// cadence), and, with a scout on `sector` whose reports it acts on, `scout_lead_ms` early.
#[derive(Default)]
struct React {
    delay_ms: u64,
    scout: bool,
    act_on_reports: bool,
    scout_lead_ms: u64,
    /// The sector it works first and scouts: a desk with a scout keeps its agents where the
    /// scout can see.
    focus: Option<&'static str>,
    /// How long after a turn it waits before putting a trend agent back on the new trend.
    rehire_ms: u64,
}

fn sector(sym: &str) -> &'static str {
    match sym {
        "OIL" | "GAS" | "SUN" | "OIL/GAS" => "energy",
        "ORE" | "CUP" | "TIN" | "CUP/TIN" => "metals",
        "CRN" | "WHT" | "SOY" => "farm",
        _ => "tech",
    }
}

fn placing_with(
    opened: &Value,
    letter: &str,
    capital: i64,
    lead_ms: u64,
    react: &React,
) -> Vec<(u64, Value)> {
    let mut chars: BTreeMap<String, String> = opened["characters"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
        .collect();
    let thin = ["CUP", "WHT", "SOY"];
    let free = ["OIL", "ORE", "CUP", "CRN", "WHT", "SOY", "CHP", "NET"];
    let mut out = Vec::new();
    // (agent id, role, target, working)
    let mut agents: Vec<(String, &str, String, bool)> = Vec::new();
    let mut at = 1_000;
    let mut order: Vec<&str> = free.to_vec();
    order.sort_by_key(|sym| !thin.contains(sym));
    if let Some(focus) = react.focus {
        order.sort_by_key(|sym| sector(sym) != focus);
    }
    let hire = |agents: &mut Vec<(String, &'static str, String, bool)>,
                out: &mut Vec<(u64, Value)>,
                at: u64,
                role: &'static str,
                sym: &str| {
        agents.push((
            format!("{letter}{}", agents.len() + 1),
            role,
            sym.to_string(),
            true,
        ));
        out.push((
            at,
            json!({"type": "hire", "role": role, "target": sym, "capital": capital}),
        ));
    };
    for sym in &order {
        let c = chars[*sym].clone();
        let makers = agents.iter().filter(|a| a.1 == "maker").count();
        let trends = agents.iter().filter(|a| a.1 == "trend").count();
        if agents.len() >= 4 {
            break;
        }
        if c == "range" && makers < 3 {
            hire(&mut agents, &mut out, at, "maker", sym);
        } else if c.starts_with("trend") && !c.contains('×') && trends < 3 {
            hire(&mut agents, &mut out, at, "trend", sym);
        } else {
            continue;
        }
        at += 600;
    }
    let mut scouted: Option<&str> = None;
    if react.scout {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for a in &agents {
            *counts.entry(sector(&a.2)).or_default() += 1;
        }
        let best = react.focus.unwrap_or_else(|| {
            counts
                .iter()
                .max_by_key(|(_, n)| **n)
                .map(|(s, _)| *s)
                .unwrap_or("farm")
        });
        out.push((at, json!({"type": "hire", "role": "scout", "target": best})));
        agents.push((
            format!("{letter}{}", agents.len() + 1),
            "scout",
            best.to_string(),
            true,
        ));
        scouted = Some(best);
    }
    let rehire_ms = react.rehire_ms;
    for c in opened["changes"].as_array().unwrap() {
        let kind = c["kind"].as_str().unwrap_or("");
        let target = c["target"].as_str().unwrap_or("").to_string();
        let lands = c["at_ms"].as_u64().unwrap_or(0);
        match kind {
            "trend_turn" => {
                chars.insert(
                    target.clone(),
                    c["detail"]["to"].as_str().unwrap_or("").to_string(),
                );
            }
            "vol_shift" => {
                let up = c["detail"]["factor"].as_f64().unwrap_or(1.0) > 1.0;
                let base = chars[&target].replace(" ×3", "");
                chars.insert(target.clone(), if up { format!("{base} ×3") } else { base });
            }
            _ => {}
        }
        let early = react.act_on_reports && scouted == Some(sector(&target));
        let react = match kind {
            _ if early => lands.saturating_sub(5_000.min(react.scout_lead_ms)),
            "halt" => lands.saturating_sub(lead_ms) + 1_000 + react.delay_ms,
            _ => lands + 1_500 + react.delay_ms,
        };
        let here: Vec<usize> = agents
            .iter()
            .enumerate()
            .filter(|(_, a)| a.3 && a.2 == target)
            .map(|(i, _)| i)
            .collect();
        for i in here {
            let (id, role) = (agents[i].0.clone(), agents[i].1);
            let gap = c["detail"]["gap_pct"].as_f64().unwrap_or(0.0);
            let with_gap = (chars[&target].starts_with("trend up") && gap > 0.0)
                || (chars[&target].starts_with("trend down") && gap < 0.0);
            let bad = match (kind, role) {
                // Told the gap's direction, a desk keeps a trend agent the gap will pay.
                ("halt", "trend") if early => !with_gap,
                ("halt", _) => true,
                // Told a trend is about to turn, it gets out before its agent is caught.
                ("trend_turn", "trend") if early => true,
                ("trend_turn" | "vol_shift", "maker") => chars[&target] != "range",
                ("vol_shift", "trend") => chars[&target].contains('×'),
                _ => false,
            };
            if !bad {
                continue;
            }
            let calm = free
                .iter()
                .find(|sym| chars[**sym] == "range" && !agents.iter().any(|a| a.3 && a.2 == **sym));
            match (kind, role, calm) {
                ("trend_turn" | "vol_shift", "maker", Some(sym)) => {
                    out.push((
                        react,
                        json!({"type": "move", "agent_id": id, "target": sym}),
                    ));
                    agents[i].2 = sym.to_string();
                }
                _ => {
                    out.push((react, json!({"type": "recall", "agent_id": id})));
                    agents[i].3 = false;
                    // Back in once a halt has reopened, or once a turn's new trend shows, if
                    // the market still suits the role.
                    if kind == "halt" || (kind == "trend_turn" && early) {
                        let halt_s = c["detail"]["halt_s"].as_u64().unwrap_or(0);
                        let back = if kind == "halt" {
                            lands + halt_s * 1000 + 3_000
                        } else {
                            lands + rehire_ms
                        };
                        let suits = match role {
                            "maker" => chars[&target] == "range",
                            _ => chars[&target].starts_with("trend"),
                        };
                        if suits {
                            agents.push((
                                format!("{letter}{}", agents.len() + 1),
                                role,
                                target.clone(),
                                true,
                            ));
                            out.push((back, json!({"type": "hire", "role": role, "target": target, "capital": capital})));
                        }
                    }
                }
            }
        }
    }
    out
}

fn probe_lead(preset: &str) -> u64 {
    two_desks(preset, 1).settings()["public_lead_s"]
        .as_u64()
        .unwrap_or(0)
        * 1000
}

fn nothing(seeds: u64, preset: &str) {
    let (setup, trading) = settings_ms(preset);
    let end = setup + trading;
    let mut rows = Vec::new();
    for seed in 1..=seeds {
        let probe = two_desks(preset, seed).run();
        let opened = admin(&probe);
        let lead = probe_lead(preset);
        let game = two_desks(preset, seed);
        let game = console(game, "s1", end, &[]);
        let game = console(game, "s2", end, &placing(&opened, "B", 24_000, lead));
        let run = game.run();
        if std::env::var("SHOW").is_ok() {
            let public = run.stages[0].view(&Viewer::Public).public;
            for d in public["desks"].as_array().unwrap() {
                println!(
                    "seed {seed} {} worth {} tsy {} wages {} fees {} pnl {}",
                    d["desk"],
                    d["worth"],
                    d["treasury"],
                    d["wages_paid"],
                    d["fees_paid"],
                    d["trading_pnl"]
                );
                for a in d["agents"].as_array().unwrap() {
                    println!(
                        "   {} {} {} {} cap {} eq {} pnl {}",
                        a["agent_id"],
                        a["role"],
                        a["target"],
                        a["status"],
                        a["capital"],
                        a["equity"],
                        a["pnl"]
                    );
                }
            }
        }
        rows.push((worth(&run, 0, "s1"), worth(&run, 0, "s2")));
    }
    let wins = rows.iter().filter(|(a, b)| b > a).count();
    let mean = |f: fn(&(f64, f64)) -> f64| rows.iter().map(f).sum::<f64>() / rows.len() as f64;
    println!(
        "hire nothing: mean {:.0}; places well: mean {:.0}, ahead in {wins}/{} seeds, min {:.0}",
        mean(|r| r.0),
        mean(|r| r.1),
        rows.len(),
        rows.iter().map(|r| r.1).fold(f64::INFINITY, f64::min)
    );
}

fn everything(seeds: u64, preset: &str) {
    let (setup, trading) = settings_ms(preset);
    let end = setup + trading;
    let mut rows = Vec::new();
    for seed in 1..=seeds {
        let probe = two_desks(preset, seed).run();
        let opened = admin(&probe);
        let lead = probe_lead(preset);
        let mut all = Vec::new();
        let mut at = 1_000;
        let targets = ["OIL", "ORE", "CUP", "CRN", "WHT", "SOY", "CHP", "NET"];
        for (k, sym) in targets.iter().enumerate() {
            let role = if k % 2 == 0 { "maker" } else { "trend" };
            all.push((
                at,
                json!({"type": "hire", "role": role, "target": sym, "capital": 8_000}),
            ));
            at += 600;
        }
        for sector in ["energy", "metals", "farm", "tech"] {
            all.push((
                at,
                json!({"type": "hire", "role": "scout", "target": sector}),
            ));
            at += 600;
        }
        for pair in ["OIL/GAS", "CUP/TIN"] {
            all.push((
                at,
                json!({"type": "hire", "role": "arb", "target": pair, "capital": 8_000}),
            ));
            at += 600;
        }
        let game = two_desks(preset, seed);
        let game = console(game, "s1", end, &all);
        let game = console(game, "s2", end, &placing(&opened, "B", 24_000, lead));
        let run = game.run();
        let d = &run.stages[0].end.as_ref().unwrap().rows;
        let s1 = d.iter().find(|r| r.seat_id == "s1").unwrap();
        rows.push((
            s1.score,
            worth(&run, 0, "s2"),
            s1.detail["wages"].as_f64().unwrap_or(0.0),
            s1.detail["trading_pnl"].as_f64().unwrap_or(0.0),
        ));
    }
    let n = rows.len() as f64;
    println!(
        "hire everything: mean worth {:.0} (wages {:.0}, trading {:+.0}), below start in {}/{}; places well: mean {:.0}",
        rows.iter().map(|r| r.0).sum::<f64>() / n,
        rows.iter().map(|r| r.2).sum::<f64>() / n,
        rows.iter().map(|r| r.3).sum::<f64>() / n,
        rows.iter().filter(|r| r.0 < 100_000.0).count(),
        rows.len(),
        rows.iter().map(|r| r.1).sum::<f64>() / n,
    );
}

/// The first change of a kind that hits a market an agent can work, with its time.
fn first_change(schedule: &Value, kinds: &[&str]) -> Option<(String, String, u64, Value)> {
    schedule.as_array()?.iter().find_map(|c| {
        let kind = c["kind"].as_str()?;
        let target = c["target"].as_str()?;
        (kinds.contains(&kind) && !target.contains('/') && !["GAS", "TIN"].contains(&target)).then(
            || {
                (
                    kind.to_string(),
                    target.to_string(),
                    c["at_ms"].as_u64().unwrap_or(0),
                    c["detail"].clone(),
                )
            },
        )
    })
}

fn before(seeds: u64, preset: &str) {
    let (setup, trading) = settings_ms(preset);
    let end = setup + trading;
    let mut rows = Vec::new();
    for seed in 1..=seeds {
        let probe = two_desks(preset, seed).run();
        let a = admin(&probe);
        let Some((kind, target, at, _)) =
            first_change(&a["changes"], &["halt", "trend_turn", "vol_shift"])
        else {
            continue;
        };
        let character = a["characters"][&target].as_str().unwrap_or("").to_string();
        let role = if character.starts_with("trend") {
            "trend"
        } else {
            "maker"
        };
        let hire_at = at.saturating_sub(20_000).max(500);
        let hire = json!({"type": "hire", "role": role, "target": target, "capital": 25_000});
        let warn = at.saturating_sub(6_000).max(hire_at + 1_000);
        let game = two_desks(preset, seed);
        let game = console(game, "s1", end, &[(hire_at, hire.clone())]);
        let game = console(
            game,
            "s2",
            end,
            &[
                (hire_at, hire),
                (warn, json!({"type": "recall", "agent_id": "B1"})),
            ],
        );
        let run = game.run();
        rows.push((kind, role, worth(&run, 0, "s1"), worth(&run, 0, "s2")));
    }
    let n = rows.len() as f64;
    for (kind, role, left, pulled) in &rows {
        println!("{kind:>10} {role:>6}: left {left:.0}, pulled at the warning {pulled:.0}");
    }
    println!(
        "left: mean {:.0}, below start in {}/{}; pulled: mean {:.0}, ahead of left in {}/{}",
        rows.iter().map(|r| r.2).sum::<f64>() / n,
        rows.iter().filter(|r| r.2 < 100_000.0).count(),
        rows.len(),
        rows.iter().map(|r| r.3).sum::<f64>() / n,
        rows.iter().filter(|r| r.3 > r.2).count(),
        rows.len()
    );
}

fn scout(seeds: u64, preset: &str) {
    let (setup, trading) = settings_ms(preset);
    let end = setup + trading;
    let settings = two_desks(preset, 1).settings();
    let think = settings["think_s"].as_u64().unwrap_or(0) * 1000;
    let scout_lead = settings["scout_lead_s"].as_u64().unwrap_or(0) * 1000;
    let lead = probe_lead(preset);
    let mut rows = Vec::new();
    for seed in 1..=seeds {
        let opened = admin(&two_desks(preset, seed).run());
        // The sector with the most markets whose character suits a maker or a trend agent.
        let focus = ["energy", "metals", "farm", "tech"]
            .into_iter()
            .max_by_key(|s| {
                opened["characters"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .filter(|(sym, c)| {
                        sector(sym) == *s
                            && !["GAS", "TIN"].contains(&sym.as_str())
                            && c.as_str()
                                .is_some_and(|c| c == "range" || c.starts_with("trend"))
                    })
                    .count()
            });
        let mut worths = Vec::new();
        for (scout, act) in [(false, false), (true, false), (true, true)] {
            let react = React {
                delay_ms: think / 2,
                scout,
                act_on_reports: act,
                scout_lead_ms: scout_lead,
                focus,
                rehire_ms: (60_000.0 / settings["tempo"].as_f64().unwrap_or(1.0)) as u64,
            };
            let orders = placing_with(&opened, "B", 24_000, lead, &react);
            let game = console(two_desks(preset, seed), "s1", end, &[]);
            let game = console(game, "s2", end, &orders);
            let run = game.run();
            if std::env::var("SHOW").is_ok() {
                println!(
                    "seed {seed} scout {scout} act {act}: worth {}",
                    worth(&run, 0, "s2")
                );
                for r in &run.stages[0].replies {
                    if r.action["type"] != "hold_desk" && r.actor == Actor::Seat("s2".into()) {
                        println!(
                            "  {} {} -> {:?}",
                            r.at_ms,
                            r.action,
                            r.result.as_ref().map(|_| "ok").map_err(|e| e.1.clone())
                        );
                    }
                }
            }
            worths.push(worth(&run, 0, "s2"));
        }
        rows.push((worths[0], worths[1], worths[2]));
    }
    let n = rows.len() as f64;
    println!(
        "no scout: mean {:.0}; scout ignored: mean {:.0} (below no scout in {}/{}); scout acted on: mean {:.0} (ahead of no scout in {}/{})",
        rows.iter().map(|r| r.0).sum::<f64>() / n,
        rows.iter().map(|r| r.1).sum::<f64>() / n,
        rows.iter().filter(|r| r.1 < r.0).count(),
        rows.len(),
        rows.iter().map(|r| r.2).sum::<f64>() / n,
        rows.iter().filter(|r| r.2 > r.0).count(),
        rows.len()
    );
}

/// Each agent of a well-placing desk, with its market's character at the start and the changes
/// that hit it.
fn agents(seeds: u64, preset: &str) {
    let (setup, trading) = settings_ms(preset);
    let end = setup + trading;
    let mut by: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for seed in 1..=seeds {
        let probe = two_desks(preset, seed).run();
        let a = admin(&probe);
        let chars = a["characters"].clone();
        let game = two_desks(preset, seed);
        let game = console(
            game,
            "s2",
            end,
            &placing(&a, "B", 24_000, probe_lead(preset)),
        );
        let run = game.run();
        let public = run.stages[0].view(&Viewer::Public).public;
        for agent in public["desks"][1]["agents"].as_array().unwrap() {
            let target = agent["target"].as_str().unwrap();
            let hits: Vec<String> = a["changes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["target"] == target)
                .map(|c| c["kind"].as_str().unwrap().to_string())
                .collect();
            let c = chars[target].as_str().unwrap_or("");
            let key = format!(
                "{} {} {}",
                agent["role"].as_str().unwrap(),
                c.split(' ').next().unwrap_or(""),
                if ["CUP", "WHT", "SOY"].contains(&target) {
                    "thin"
                } else {
                    "thick"
                }
            );
            by.entry(key)
                .or_default()
                .push(agent["pnl"].as_f64().unwrap());
            if seeds <= 3 || std::env::var("SHOW").is_ok() {
                println!(
                    "seed {seed} {} {target} {c}: pnl {} wages {} hits {hits:?}",
                    agent["role"], agent["pnl"], agent["wages_paid"]
                );
            }
        }
    }
    for (k, v) in by {
        let n = v.len() as f64;
        println!(
            "{k}: n {} mean pnl {:.0} positive {}",
            v.len(),
            v.iter().sum::<f64>() / n,
            v.iter().filter(|x| **x > 0.0).count()
        );
    }
}

/// Each market's look at the bell against its true character then.
fn looks(seeds: u64, preset: &str) {
    let mut table: BTreeMap<(String, String), u32> = BTreeMap::new();
    for seed in 1..=seeds {
        let run = two_desks(preset, seed).run();
        let a = admin(&run);
        let public = run.stages[0].view(&Viewer::Public).public;
        let mut chars: BTreeMap<String, String> = a["characters"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
            .collect();
        for c in a["changes"].as_array().unwrap() {
            let t = c["target"].as_str().unwrap_or("").to_string();
            match c["kind"].as_str().unwrap_or("") {
                "trend_turn" => {
                    chars.insert(t, c["detail"]["to"].as_str().unwrap_or("").into());
                }
                "listing" => {
                    chars.insert(t, "trend".into());
                }
                "vol_shift" => {
                    let up = c["detail"]["factor"].as_f64().unwrap_or(1.0) > 1.0;
                    let base = chars
                        .get(&t)
                        .cloned()
                        .unwrap_or_default()
                        .replace(" ×3", "");
                    chars.insert(t, if up { format!("{base} ×3") } else { base });
                }
                _ => {}
            }
        }
        for m in public["markets"].as_array().unwrap() {
            let sym = m["sym"].as_str().unwrap();
            let c = chars.get(sym).cloned().unwrap_or_default();
            let c = c.split(' ').next().unwrap_or("").to_string()
                + if c.contains('×') { " ×3" } else { "" };
            if show_on() {
                println!(
                    "seed {seed} {sym} {c}: {} vol {} 5m {}",
                    m["look"], m["vol_60s"], m["change_5m"]
                );
            }
            *table
                .entry((c, m["look"].as_str().unwrap_or("").to_string()))
                .or_default() += 1;
        }
    }
    for ((c, look), n) in table {
        println!("{c} looks {look}: {n}");
    }
}

fn show_on() -> bool {
    std::env::var("SHOW").is_ok()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scenario = args.first().map_or("houses", String::as_str);
    let seeds = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let preset = args.get(2).map_or("demo", String::as_str);
    match scenario {
        "houses" => houses(seeds, preset),
        "nothing" => nothing(seeds, preset),
        "everything" => everything(seeds, preset),
        "before" => before(seeds, preset),
        "scout" => scout(seeds, preset),
        "agents" => agents(seeds, preset),
        "looks" => looks(seeds, preset),
        other => eprintln!("no scenario {other:?}"),
    }
}
