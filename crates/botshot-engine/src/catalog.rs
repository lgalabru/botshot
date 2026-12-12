//! What this server can run: simulators, models and the Trader runner, given to the engine as
//! values, and the catalog built from them.

use std::sync::Arc;
use std::time::Duration;

use botshot_kit::offline::OfflineModels;
use botshot_kit::{Env, Game};
use botshot_models::answer::{FIXED_INSTRUCTIONS, answer_schema};
use botshot_models::{ModelKind, PromptModel, TestModel};
use botshot_proto::arena::{ArenaFactory, MarketKind, ScenarioInfo};
use botshot_proto::policy::{
    TRADER_LAYOUT_VERSION, TRADER_OBSERVATION_LAYOUT, TRADER_OBSERVATION_LEN, TRADER_STATE_LEN,
    TraderPolicy,
};

use crate::api::{
    Catalog, FinePrintCatalog, GameId, GameInfo, GatewayModel, MarketInfo, ModelInfo,
    ObservationField, SampleInfo, StopHuntCatalog, TensorDirection, TensorInfo,
};
use crate::{fine_print, stop_hunt, trader};

/// Loads and checks Stop Hunt Trader models. The server implements it with the runner.
pub trait TraderLoader: Send + Sync {
    fn max_model_bytes(&self) -> u64;
    /// Loads a model and runs it over a fixed set of observations. `Ok` carries a line saying
    /// what was measured; `Err` says why the file does not qualify.
    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String>;
    /// Loads a model to play one world.
    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn TraderPolicy>, String>;
    fn samples(&self) -> Vec<SampleModel>;
}

/// A model file shipped for trying the upload.
#[derive(Clone)]
pub struct SampleModel {
    pub name: String,
    pub description: String,
    pub bytes: &'static [u8],
}

struct Market {
    factory: Arc<dyn ArenaFactory>,
    scenarios: Vec<ScenarioInfo>,
}

/// Everything the engine runs matches with.
pub struct Registry {
    markets: Vec<Market>,
    configured: Result<Arc<dyn PromptModel>, String>,
    test_model: Arc<dyn PromptModel>,
    traders: Option<Arc<dyn TraderLoader>>,
    /// The module games this server runs, and what they are given.
    modules: Vec<Arc<dyn Game>>,
    env: Env,
}

impl Registry {
    /// `configured` is the model the server was started with, or why there is none.
    pub fn new(
        factories: Vec<Arc<dyn ArenaFactory>>,
        configured: Result<Arc<dyn PromptModel>, String>,
        traders: Option<Arc<dyn TraderLoader>>,
    ) -> Self {
        let markets = factories
            .into_iter()
            .map(|factory| Market {
                scenarios: factory.scenarios(),
                factory,
            })
            .collect();
        Self {
            markets,
            configured,
            test_model: Arc::new(TestModel),
            traders,
            modules: Vec::new(),
            env: Env {
                models: Arc::new(OfflineModels::new()),
                loader: None,
                data_dir: None,
            },
        }
    }

    /// Adds the module games, and the environment they are given: the model gateway, the
    /// model runner, the data directory.
    pub fn with_modules(mut self, games: Vec<Arc<dyn Game>>, env: Env) -> Self {
        self.modules = games;
        self.env = env;
        self
    }

    /// The module game with this id, if this server has it.
    pub fn module(&self, id: GameId) -> Option<&Arc<dyn Game>> {
        self.modules.iter().find(|game| game.id() == id)
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Whether this server can run the game: the two arena games always, module games when
    /// they are registered.
    pub fn has_game(&self, id: GameId) -> bool {
        matches!(id, GameId::FinePrint | GameId::StopHunt) || self.module(id).is_some()
    }

    /// Every game this server has, in their `Games.md` order.
    pub fn games(&self) -> Vec<GameInfo> {
        let mut games = vec![fine_print::game_info(self), stop_hunt::game_info(self)];
        games.extend(self.modules.iter().map(|game| game.info(&self.env)));
        games.sort_by_key(|game| (game.number == 0, game.number));
        games
    }

    fn market(&self, kind: MarketKind) -> Option<&Market> {
        self.markets
            .iter()
            .find(|market| market.factory.kind() == kind)
    }

    /// A market's factory, when it is registered and offers at least one scenario.
    pub fn factory(&self, kind: MarketKind) -> Result<Arc<dyn ArenaFactory>, String> {
        match self.market(kind) {
            Some(market) if !market.scenarios.is_empty() => Ok(market.factory.clone()),
            Some(_) => Err(format!(
                "the {} market is registered but offers no scenarios yet",
                market_label(kind)
            )),
            None => Err(format!(
                "the {} market is not available in this build",
                market_label(kind)
            )),
        }
    }

    /// The most arenas a market can run at once here, when it has a limit.
    pub fn capacity(&self, kind: MarketKind) -> Option<u32> {
        self.market(kind)
            .and_then(|market| market.factory.capacity())
    }

    pub fn scenarios(&self, kind: MarketKind) -> &[ScenarioInfo] {
        self.market(kind)
            .map(|market| market.scenarios.as_slice())
            .unwrap_or_default()
    }

    pub fn scenario(&self, kind: MarketKind, id: &str) -> Option<&ScenarioInfo> {
        self.scenarios(kind)
            .iter()
            .find(|scenario| scenario.id == id)
    }

    /// Every scenario of every registered market, with the market offering it.
    pub fn all_scenarios(&self) -> Vec<(MarketKind, &ScenarioInfo)> {
        self.markets
            .iter()
            .flat_map(|market| {
                market
                    .scenarios
                    .iter()
                    .map(move |scenario| (market.factory.kind(), scenario))
            })
            .collect()
    }

    /// The first market that can run something, for default settings.
    pub fn default_market(&self) -> MarketKind {
        [MarketKind::Practice, MarketKind::Mtx]
            .into_iter()
            .find(|kind| self.factory(*kind).is_ok())
            .unwrap_or(MarketKind::Practice)
    }

    pub fn model(&self, kind: ModelKind) -> Result<Arc<dyn PromptModel>, String> {
        match kind {
            ModelKind::Test => Ok(self.test_model.clone()),
            ModelKind::Configured => self.configured.clone(),
        }
    }

    pub fn traders(&self) -> Option<&Arc<dyn TraderLoader>> {
        self.traders.as_ref()
    }

    pub fn markets(&self) -> Vec<MarketInfo> {
        [MarketKind::Practice, MarketKind::Mtx]
            .into_iter()
            .map(|kind| {
                let availability = self.factory(kind);
                MarketInfo {
                    id: kind,
                    label: market_label(kind).into(),
                    description: match kind {
                        MarketKind::Practice => "botshot's own synthetic perpetual market. Fast and deterministic: for rehearsals, tests and trying the flow. It is not MTX, and results on it say nothing about MTX.".into(),
                        MarketKind::Mtx => "Real Solana programs on an offline copy of mainnet, driven through MTX's hosted-turn seam.".into(),
                    },
                    available: availability.is_ok(),
                    note: availability.err(),
                    scenarios: self.scenarios(kind).to_vec(),
                }
            })
            .collect()
    }

    pub fn models(&self) -> Vec<ModelInfo> {
        vec![
            ModelInfo {
                id: ModelKind::Configured,
                label: "Configured model".into(),
                description: "The language model this server was started with: an OpenAI-compatible endpoint answering with schema-constrained JSON.".into(),
                available: self.configured.is_ok(),
                note: self.configured.as_ref().err().cloned(),
            },
            ModelInfo {
                id: ModelKind::Test,
                label: "Test model (random answers)".into(),
                description: "A stand-in that ignores the prompt and gives random valid answers, for trying the flow without a model. Results with it say nothing about any prompt.".into(),
                available: true,
                note: None,
            },
        ]
    }

    pub fn catalog(&self) -> Catalog {
        let samples = self
            .traders
            .as_ref()
            .map(|loader| loader.samples())
            .unwrap_or_default();
        Catalog {
            games: self.games(),
            markets: self.markets(),
            models: self.models(),
            gateway_models: GatewayModel::menu(self.env.models.as_ref()),
            house_traders: trader::house_traders(),
            fine_print: FinePrintCatalog {
                fixed_instructions: FIXED_INSTRUCTIONS.into(),
                answer_schema: answer_schema(),
            },
            stop_hunt: StopHuntCatalog {
                layout_version: TRADER_LAYOUT_VERSION,
                max_model_bytes: self
                    .traders
                    .as_ref()
                    .map_or(0, |loader| loader.max_model_bytes()),
                tensors: vec![
                    tensor(
                        "observation",
                        TensorDirection::Input,
                        TRADER_OBSERVATION_LEN,
                    ),
                    tensor("state", TensorDirection::Input, TRADER_STATE_LEN),
                    tensor("action", TensorDirection::Output, 2),
                    tensor("state_out", TensorDirection::Output, TRADER_STATE_LEN),
                ],
                observation: TRADER_OBSERVATION_LAYOUT
                    .iter()
                    .map(|(index, name, meaning)| ObservationField {
                        index: *index as u32,
                        name: (*name).into(),
                        meaning: (*meaning).into(),
                    })
                    .collect(),
                samples: samples
                    .iter()
                    .map(|sample| SampleInfo {
                        name: sample.name.clone(),
                        description: sample.description.clone(),
                        url: format!("/api/samples/{}", sample.name),
                    })
                    .collect(),
            },
        }
    }
}

fn tensor(name: &str, direction: TensorDirection, len: usize) -> TensorInfo {
    TensorInfo {
        name: name.into(),
        direction,
        shape: vec![1, len as u32],
        dtype: "float32".into(),
    }
}

pub fn market_label(kind: MarketKind) -> &'static str {
    match kind {
        MarketKind::Practice => "practice",
        MarketKind::Mtx => "MTX",
    }
}

pub fn market_id(kind: MarketKind) -> &'static str {
    match kind {
        MarketKind::Practice => "practice",
        MarketKind::Mtx => "mtx",
    }
}

pub fn parse_market(id: &str) -> Option<MarketKind> {
    match id {
        "practice" => Some(MarketKind::Practice),
        "mtx" => Some(MarketKind::Mtx),
        _ => None,
    }
}
