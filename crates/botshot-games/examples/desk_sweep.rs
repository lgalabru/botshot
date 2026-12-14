//! The Desk's offline sweep: every role in every market condition over twenty seeds, alone and
//! four together, printed as the table the design page carries.
//!
//! `cargo run --release -p botshot-games --example desk_sweep [seeds] [key=value …]`
//!
//! A `key=value` overrides one of the `show` preset's settings, for tuning.

fn main() {
    let mut seeds = 20;
    let mut overrides = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.split_once('=') {
            Some((key, value)) => {
                let value: serde_json::Value =
                    serde_json::from_str(value).unwrap_or_else(|_| value.into());
                overrides.push((key.to_string(), value));
            }
            None => seeds = arg.parse().expect("the number of seeds"),
        }
    }
    let overrides: Vec<(&str, serde_json::Value)> = overrides
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    let rules = botshot_games::the_desk::sweep::rules_with(&overrides).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    print!("{}", botshot_games::the_desk::sweep::table(seeds, &rules));
}
