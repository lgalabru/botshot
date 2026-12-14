//! The module games (`docs/platform.md`): one module per game, `src/<game_id>/`, each a value
//! that implements [`botshot_kit::Game`].
//!
//! To add a game: write its module, add it to [`games`], and add its id's web components in
//! `apps/web/src/lib/games/<game_id>/`. `sandbox` is the worked example to copy.

use std::sync::Arc;

use botshot_kit::Game;

pub mod burn_rate;
pub mod earnings_call;
pub mod fine_print_shared;
pub mod last_call;
pub mod paper_trail;
pub mod pick_off;
#[cfg(feature = "sandbox")]
pub mod sandbox;
pub mod secret_ingredient;
pub mod stop_hunt_full;
pub mod table_stakes;
pub mod the_desk;
pub mod the_pit;
pub mod the_squeeze;

/// Every module game this build has. The server registers exactly these.
// One line per game, each behind its feature, so a build without any is still valid.
#[allow(clippy::vec_init_then_push)]
pub fn games() -> Vec<Arc<dyn Game>> {
    #[allow(unused_mut)]
    let mut games: Vec<Arc<dyn Game>> = Vec::new();
    games.push(Arc::new(burn_rate::BurnRate));
    games.push(Arc::new(earnings_call::EarningsCall));
    games.push(Arc::new(last_call::LastCall::default()));
    games.push(Arc::new(stop_hunt_full::StopHuntFull));
    games.push(Arc::new(paper_trail::PaperTrail));
    games.push(Arc::new(pick_off::PickOff));
    games.push(Arc::new(table_stakes::TableStakes));
    games.push(Arc::new(the_pit::ThePit));
    games.push(Arc::new(the_desk::TheDesk));
    games.push(Arc::new(the_squeeze::TheSqueeze));
    games.push(Arc::new(fine_print_shared::FinePrintShared));
    games.push(Arc::new(secret_ingredient::SecretIngredient));
    #[cfg(feature = "sandbox")]
    games.push(Arc::new(sandbox::CoinToss));
    games
}
