//! **Secret Ingredient** (`secret_ingredient`, number 5 in `Games.md`): a market nobody has
//! seen is revealed with a dataset; teams train on their own machines and upload model files
//! while a hidden validation stream opens a slice a minute; at the buzzer each seat's latest
//! passing upload is locked, and the locked models trade one market for profit, with one pit
//! stop each to retrain on what service has shown. One stage.
//!
//! The design page `docs/games/secret-ingredient.md` is the specification.
//!
//! - `mod.rs` (this file): the [`Game`] the host calls, and the card.
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `check.rs`: the entry and
//!   the check every file passes. `house.rs`: the five built-in kitchens.
//! - `ingredient.rs`, `data.rs`, `market.rs`: the drawn market, what is made before the reveal,
//!   the exchange, observations and the action-to-order rule. `taste.rs`: paper trading on a
//!   slice. `learn.rs`: the house's learners. These are public for the
//!   `secret_ingredient_market` example.
//! - `scorer.rs`: the work done off the stage thread. `stage.rs`: the reveal, training and the
//!   lock. `service.rs`: service and the pit stop. `actions.rs`: what people do. `crowd.rs`: the
//!   backing pool. `doc.rs`: the live document. `results.rs`: results and standings.

mod actions;
mod check;
mod crowd;
pub mod data;
mod doc;
mod entry;
pub mod house;
pub mod ingredient;
pub mod learn;
pub mod market;
mod results;
mod scorer;
mod service;
mod settings;
mod stage;
pub mod taste;
#[cfg(test)]
mod tests;

use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};
use serde_json::{Value, json};

use data::Recipe;
use ingredient::Ingredient;

/// A seed from text, as the `seed` setting and the kit's `--seed` read it.
pub fn seed_from_text(text: &str) -> u64 {
    let digest = data::digest(text.as_bytes());
    u64::from_str_radix(&digest[..16], 16).unwrap_or(0)
}

/// The card (`si-card.json`): what the reveal says of the market.
pub fn card(
    ingredient: &Ingredient,
    recipe: &Recipe,
    commit: &str,
    files: &[(String, usize, String)],
) -> Value {
    let layout = recipe.layout;
    json!({
        "feeds": ingredient.feed_names().into_iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
        "structures": ingredient.structures.len(),
        "twist": recipe.twist,
        "commit": commit,
        "layout": "si/1",
        "data": {"episodes": layout.data_episodes, "episode_steps": layout.episode_steps},
        "validation": {"slices": layout.slices, "slice_steps": layout.slice_steps, "history": market::HISTORY},
        "service": {"steps": layout.service_steps, "warmup": market::WARMUP_STEPS},
        "files": files.iter().map(|(name, bytes, digest)| json!({"name": name, "bytes": bytes, "digest": digest})).collect::<Vec<_>>(),
    })
}

pub struct SecretIngredient;

impl Game for SecretIngredient {
    fn id(&self) -> GameId {
        GameId::SecretIngredient
    }

    fn info(&self, _env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::SecretIngredient,
            name: "Secret Ingredient".into(),
            summary: "A market nobody has seen is revealed with a dataset. Teams train on their own machines and upload models while a hidden validation stream scores them a slice a minute. At the buzzer the models lock and trade one market for profit; a pit stop lets a team retrain on what service has shown, if it dares.".into(),
            stage_label: "Match".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::SecretIngredient.number(),
            tagline: "The training is the show.".into(),
            seats: SeatRange { min: 3, max: 12 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Watch the board move as every tasting opens, and back the kitchen you think will win service.".into(),
                start_balance: None,
            }),
            house: house::options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
        settings::check(raw)
    }

    fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
        1
    }

    fn check_entry(&self, settings: &Settings, entry: &EntryDraft, env: &Env) -> EntryCheck {
        entry::check(&settings::Rules::read(settings), entry, env)
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        if seats.len() < 3 {
            out.push(format!(
                "Secret Ingredient needs three seats; {} {} seated",
                seats.len(),
                if seats.len() == 1 { "is" } else { "are" }
            ));
        }
        let missing: Vec<&str> = seats
            .iter()
            .filter(|seat| seat.entry.is_none())
            .map(|seat| seat.name.as_str())
            .collect();
        if !missing.is_empty() {
            out.push(format!("No entry yet: {}", missing.join(", ")));
        }
        out
    }

    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
        stage::run(ctx)
    }

    fn standings(
        &self,
        settings: &Settings,
        seats: &[SeatBrief],
        results: &[StageResult],
    ) -> Vec<Standing> {
        use botshot_kit::settings::Read;
        results::standings(settings.int("start_equity") as f64, seats, results)
    }
}
