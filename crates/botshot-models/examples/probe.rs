//! Makes schema-constrained calls against the configured endpoint and prints how they went.
//!
//! ```text
//! cargo run -p botshot-models --example probe -- small fast
//! cargo run -p botshot-models --example probe -- --burst 40 --deadline-ms 10000 fast
//! ```
//!
//! Reads the same environment as the server (`BOTSHOT_LLM_URL`, `BOTSHOT_LLM_API_KEY`,
//! `BOTSHOT_LLM_MENU`). Prints statuses, latency, tokens and cost; never the key.

use std::time::{Duration, Instant};

use botshot_kit::models::{CallSpec, CallStatus, CallTag, Message, Models, Role};
use botshot_models::Gateway;
use serde_json::json;

fn main() {
    let mut burst = 1usize;
    let mut deadline_ms = 30_000u64;
    let mut ids = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--burst" => burst = args.next().and_then(|n| n.parse().ok()).expect("--burst N"),
            "--deadline-ms" => {
                deadline_ms = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .expect("--deadline-ms N")
            }
            _ => ids.push(arg),
        }
    }
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
    let gateway = Gateway::from_env(runtime.handle().clone());
    gateway.wait_for_catalog(Duration::from_secs(6));
    if ids.is_empty() {
        ids = gateway.menu().into_iter().map(|option| option.id).collect();
    }
    for option in gateway.menu() {
        println!(
            "menu {:<10} {:<32} available={} in=${:?}/M out=${:?}/M {}",
            option.id,
            option.provider_model.unwrap_or_default(),
            option.available,
            option.input_price,
            option.output_price,
            option.note.unwrap_or_default()
        );
    }

    let schema = json!({
        "type": "object",
        "properties": {
            "action": {"type": "string", "enum": ["buy", "sell", "hold"]},
            "size": {"type": "integer", "minimum": 0, "maximum": 10},
            "say": {"type": "string", "maxLength": 80}
        },
        "required": ["action", "size", "say"],
        "additionalProperties": false
    });
    let mut total_cost = 0.0;
    for id in ids {
        let started = Instant::now();
        let pendings: Vec<_> = (0..burst)
            .map(|index| {
                gateway.start(CallSpec {
                    model: id.clone(),
                    system: "You are a trader in a live game. Answer with JSON only.".into(),
                    messages: vec![Message {
                        role: Role::User,
                        content: format!(
                            "Round {index}. The price went from 100 to 103 in a minute and volume \
                             doubled. Decide: action, size from 0 to 10, and one short sentence \
                             for the crowd."
                        ),
                    }],
                    schema: Some(schema.clone()),
                    schema_name: "decision".into(),
                    max_tokens: 1000,
                    temperature: 0.7,
                    seed: index as u64,
                    deadline: Duration::from_millis(deadline_ms),
                    offline: None,
                    tag: CallTag {
                        seat_id: None,
                        purpose: "probe".into(),
                    },
                })
            })
            .collect();
        let mut latencies = Vec::new();
        let mut statuses = std::collections::BTreeMap::<String, usize>::new();
        let mut cost = 0.0;
        for (index, mut pending) in pendings.into_iter().enumerate() {
            let result = pending
                .wait(Duration::from_millis(deadline_ms + 2000))
                .expect("a result is always delivered");
            latencies.push(result.latency_ms);
            *statuses.entry(format!("{:?}", result.status)).or_default() += 1;
            cost += result.usage.cost_usd.unwrap_or(0.0);
            if burst == 1 || result.status != CallStatus::Ok {
                println!(
                    "{id} #{index}: {:?} {} ms, tokens in={} out={} reasoning={}, cost ${:.6}{}{}",
                    result.status,
                    result.latency_ms,
                    result.usage.prompt_tokens,
                    result.usage.completion_tokens,
                    result.usage.reasoning_tokens,
                    result.usage.cost_usd.unwrap_or(0.0),
                    result
                        .json
                        .map(|json| format!(", answer {json}"))
                        .unwrap_or_default(),
                    result
                        .error
                        .map(|error| format!(", error: {error}"))
                        .unwrap_or_default(),
                );
            }
        }
        latencies.sort_unstable();
        let at = |q: f64| latencies[((latencies.len() as f64 - 1.0) * q).round() as usize];
        println!(
            "{id}: {burst} calls in {} ms; statuses {statuses:?}; latency p50 {} ms, p90 {} ms, \
             max {} ms; cost ${cost:.6}",
            started.elapsed().as_millis(),
            at(0.5),
            at(0.9),
            at(1.0),
        );
        if let Some(provider) = gateway
            .menu()
            .into_iter()
            .find(|option| option.id == id)
            .and_then(|option| option.provider_model)
        {
            let dropped = gateway.dropped_parameters(&provider);
            if !dropped.is_empty() {
                println!("{id}: parameters dropped: {dropped:?}");
            }
        }
        total_cost += cost;
    }
    println!("total cost ${total_cost:.6}");
}
