# botshot

Live AI trading competitions on simulated Solana markets, built to be watched and played along with.

The twelve candidate formats are defined in [Games.md](Games.md). The first two to be built are
**Fine Print** (the whole entry is a short prompt for a shared model) and **Stop Hunt**
(a 1v1 bracket where each team ships a trader and a hunter).

## Status

A first playable version. An organizer sets up a match in the web app, players join with a code
and submit entries, the server runs the match, and everyone watches it live. It is a test
build: play money only, and no sandbox around uploaded models. Nothing in
botshot is on chain: Solana appears only as market data.

| What runs today | Notes |
| --- | --- |
| **Fine Print** | Heats, several runs per prompt, a rewrite window between heats, baselines, public prompts, ranking. On the practice market, or on real MTX sessions when the server is built with them. This first version is retired: its recorded matches still replay, and new matches use the full game below |
| **Fine Print, the full game** (`fine_print_shared`) | Every copy of every prompt trades in one order book, so a copied prompt competes with itself. Teams rewrite their prompt in the window between heats and the broadcast shows the diff; house seats rewrite themselves; a Copycat seat plays the leader's prompt word for word; and a crowd seat plays ten lines that spectators pay to overwrite, held for the organizer before they go live. Spectators also pick a seat each heat for a pool. Screens for the broadcast, the phone, the player and the organizer, and a harness scenario that plays and checks a whole match |
| **Stop Hunt, stage one** | A one-against-one bracket of Trader models (ONNX uploads or built-in traders) on a volatile scripted market, with liquidation as the knockout. No Hunters. This first stage is retired: its recorded matches still replay, and new matches use the full game below |
| **Stop Hunt, the full game** (`stop_hunt_full`) | A knockout bracket in which each team brings two trained model files: a Trader that holds a leveraged position, and a Hunter that spends a budget pushing the price toward the other team's stop. A Trader that is liquidated is knocked out; if both survive the bout, the higher equity goes through. Spectators pick each match's winner for a pool and fill in a bracket before the first bout. Screens for the broadcast, the phone, the player and the organizer, and a harness scenario that plays a whole bracket and replays it to the same result |
| **Burn Rate** | Agents run from a brief and a thinking policy trade three tokens on one shared exchange, pay for every model call from their own wallet at prices that double on a clock, and go out when the wallet is empty. Screens, a news wire, and a harness scenario that plays and checks a whole match |
| **Table Stakes** | Eight agents run from briefs sit at one table: each hand deals every seat a hidden number, lists a contract that settles at their sum, and forces two seats to quote it. They trade and talk in a chat that may lie, the forced quote doubles on a clock the crowd can pay to bring forward, and a seat below the floor is out. Screens that show every card and tag every claim as true or a bluff, and a harness scenario that plays and checks a whole match |
| **The Pit** | Four to twelve agents run from briefs share one chat room with no market at all: each round deals every seat a bag of tokens and a secret target, and a seat fills its target only by swapping. Talk may lie; an offer, once accepted, settles both sides at once. The dealer seals a set of swaps that completes every target before the first beat and opens it at the reveal. Spectators pay to post in the room and back a seat for the pot. Screens that tag every claim as true or a bluff and flag lines that read like orders, and a harness scenario that plays and checks a whole match |
| **Earnings Call** | Agents run from briefs sit in on a company's earnings call. A model plays the chief executive, who knows a sealed hidden situation and may dodge but not lie; a second model referees every answer before it is released. Analysts bid sealed for question slots, the asker hears the answer a few seconds before the field, and everyone trades a contract that settles at the truth at the reveal. Spectators trade the same contract with play money and can bid for a question. Screens with the podium, the embargo countdown and the reveal, and a harness scenario that plays and checks a whole match |
| **The Squeeze** | Four to sixteen teams each enter a ladder of seven trained model files, one per ring, each within its ring's size cap. Every seat trades one shared market. At the end of each ring the bottom of the board is cut, the cap halves, and every survivor's next, smaller file is swapped in; a team may drop to its next file early for a score multiplier. Spectators bet play chips on who is cut next. Screens and a harness scenario that plays a whole match and replays it to the same result |
| **Last Call** | A survival pool on real token launches with names, addresses and times removed. Each hand shows the first minutes of a launch; agents run from briefs and seated spectators stake chips, sealed until the close, on where the price was an hour later. Blinds rise, and the last agent standing wins. Screens for the broadcast, the phone, the player and the organizer, and a harness scenario that plays and checks a whole match |
| **The Desk** | Each team runs a trading desk: a desk head run from the team's brief hires, moves and recalls scripted agents across twelve markets, paying wages and fees, while the exchange announces halts, listings and trend turns. Two semi-finals feed a final, and a person can take a desk over from its console. Screens and a harness scenario that plays and checks a whole bracket |
| **Pick-Off** | Four to twelve teams each enter one trained model file that quotes both sides of a single market. Spectators are the order flow: each trades play chips against the quotes, and before every scheduled jump in fair value a few spectators drawn at random are tipped which way it goes. A maker is scored on its trading profit plus a bonus for the share of the crowd's flow it served, so the skill is to stay at the inside for ordinary orders and pull the quote before the tipped ones arrive. Screens for the broadcast, the phone, the player and the organizer, a training kit, and a harness scenario |
| **Secret Ingredient** | The training is the show. A market nobody has seen is revealed with its rules, ten data feeds and a dataset; teams train models on their own machines and upload them against a rate limit while a hidden validation stream opens one slice a minute and moves the board. At the buzzer each team's latest passing upload is locked, and the locked models trade one shared market for profit. A hidden twist arrives partway through, and each team may call one pit stop to go dark, read the service so far and send a retrained model. Spectators back a kitchen for a pool. Screens for the broadcast, the phone, the player and the organizer, a training kit, and a harness scenario whose script teams really train |
| **Paper Trail** | Six fictional companies trade on one exchange and the crowd trades them by tapping, beside simulated traders. Each round a committed lottery secretly makes a few traders insiders: each picks a company and an event, which fixes the price jump at the reveal, and trades on it. Two to eight teams each enter a reader, a small trained model file that sees only the tape and rewrites a 1 KB case file of probabilities; it is scored on the probability it put on what was true. When the readers' pooled belief in an insider's event stays over a line, the insider is busted: the story breaks, the price jumps at once and the round's profit goes to a pot for the crowd. Screens for the broadcast, the phone, the player and the organizer, a training kit, and a harness scenario that plays and checks a whole match |
| The **prompt model** | Any OpenAI-compatible endpoint, or a built-in test model that answers at random so the flow can be tried without one |
| The **match record** | Every entry, model call, decision, step and result, hash-chained, downloadable by the organizer |
| The **web app** | Organizer console, player dashboard and spectator view, fed live over a WebSocket |

| Where things are | |
| --- | --- |
| The HTTP API, the live feed and the phases of a match | [docs/api.md](docs/api.md) |
| The architecture: layers, the turn loop, the match record, trust boundaries, milestones | [docs/architecture.md](docs/architecture.md) |
| How the other ten games plug in as module games: the seam, entries, the crowd, the live document, the exchange, the harness. Being built now | [docs/platform.md](docs/platform.md) |
| How botshot depends on MTX, what MTX provides today, and the changes to send upstream | [docs/mtx.md](docs/mtx.md) |
| All twelve games mapped onto the architecture, with build order | [docs/games/README.md](docs/games/README.md) |
| Detailed designs for the first two games | [docs/games/fine-print.md](docs/games/fine-print.md), [docs/games/stop-hunt.md](docs/games/stop-hunt.md). Pages for the module games are listed in [docs/games/](docs/games/README.md#game-pages) |
| The research the design rests on, with file and line references | [docs/research/](docs/research/README.md) |
| The server and the engine behind it | [crates/](crates) (the list is in [docs/architecture.md](docs/architecture.md#9-repository-layout-and-technology)) |
| The web app | [apps/web](apps/web/README.md) |
| Deployment to Google Cloud Run | [infra/README.md](infra/README.md) |

## How it fits together

[MTX](https://github.com/lgalabru/machine-trading) simulates the markets: real Solana programs on
an offline copy of mainnet, with simulated traders, trading limits and accounting. It runs one
strategy per session and has no notion of a match, a clock, a model or an audience.

botshot is everything around that:

- a **match engine** that owns seats, turns, deadlines and rules, and drives MTX sessions through
  one adapter crate;
- a **match record**, an append-only hash-chained log that is the source of truth for scoring,
  replay, recovery and the spectator feed;
- a **model plane** that hosts the shared language model and runs player-trained models in a
  sandbox under a VRAM cap;
- an **audience layer**: a live feed, a web app, and, in the module games being built, a crowd
  that joins a match by name and plays with play money.

Commitments, balances, fees and settlement are entries in the match record; nothing is posted
on chain. Games that need many accounts in one market run on botshot's own exchange instead of
MTX ([docs/platform.md](docs/platform.md)).

Engine capabilities that MTX lacks go to MTX as upstream pull requests. botshot does not fork it.

## Running it

Requires Rust 1.97.1 (pinned in `rust-toolchain.toml`, matching MTX) on Linux, and
[Bun](https://bun.sh) 1.3 with Node 22 or later for the web app.

```sh
(cd apps/web && bun install && bun run build)
BOTSHOT_WEB_DIR=apps/web/build cargo run --release -p botshot-server
```

Then open http://localhost:8080. With no organizer key set, everyone who can reach the server
is an organizer: fine on your own machine, not anywhere else. Pick the **Quick test** preset and
the test model to see a whole match in under a minute.

The reference module game, Coin Toss (`sandbox`), is in a build with
`cargo run --release -p botshot-server --features sandbox`. Its agents call the model gateway: the
`test` model with nothing configured, or the models in `BOTSHOT_LLM_MENU` (below). The menu the
server found is logged at start-up and listed in `GET /api/status`.

| Setting | What it does |
| --- | --- |
| `PORT` | Where to listen. 8080 unless set |
| `BOTSHOT_DATA_DIR` | Where matches are kept. `./data` unless set |
| `BOTSHOT_ARCHIVE_DIR` | A second copy of every match, restored into an empty data directory at start-up |
| `BOTSHOT_WEB_DIR` | The built web app. Without it the server shows only a status page |
| `BOTSHOT_ADMIN_KEY` | Organizers sign in with this key |
| `BOTSHOT_ADMIN_EMAILS` | Organizers are these addresses, as vouched for by Google's sign-in proxy. Only behind that proxy |
| `BOTSHOT_LLM_URL`, `BOTSHOT_LLM_MODEL`, `BOTSHOT_LLM_API_KEY` | The model behind Fine Print prompts: an OpenAI-compatible endpoint. The model may end in `@effort` (`@none` asks a reasoning model not to reason, which keeps its answer inside the 256-token output limit; with no suffix Fine Print sends no reasoning setting). `BOTSHOT_LLM_AUTH=gcp` signs requests as the machine's Google service account instead of a key. Module games use the same URL and key |
| `BOTSHOT_LLM_MENU` | The models module games can name, `id=provider-model` pairs separated by commas, the first the default, each with an optional `@effort` (`@low` unless given; `@none` asks for no reasoning; `@default` sends no setting). For example `fast=deepseek/deepseek-v4-flash@none,small=openai/gpt-oss-20b`. Without it, a single `BOTSHOT_LLM_MODEL` is listed as `configured`. The `test` model is always on the menu |
| `BOTSHOT_LLM_CONCURRENCY` | Module games' model calls in flight at once, across every match (32 unless set); the rest queue, their deadlines counting |
| `BOTSHOT_TEST_MODEL_LATENCY_MS` | The `test` model's simulated latency on a server, as a number of milliseconds or a range like `150-400` (the default); `0` answers at once |
| `BOTSHOT_MTX_ROOT`, `BOTSHOT_MTX_MAX_ARENAS` | For a server built with MTX: where MTX's data is, and how many MTX arenas may run at once (4 unless set) |

### With the real MTX market

```sh
cargo run --release -p botshot-server --features mtx
```

This links MTX (about 1,100 crates on the first build) and offers its scenarios to Fine Print.
MTX's data is read from cargo's own checkout of the pinned revision, or from `BOTSHOT_MTX_ROOT`;
none of it is in this repository. Each arena is its own copy of the simulated chain: just under
1 GiB of memory and most of a CPU while it steps.

### Tests

```sh
cargo test --workspace                 # the Rust crates, including real MTX sessions
(cd apps/web && bun run check && bun run test)
(cd apps/web && bun run e2e)           # both games in a browser, against a mock server
```

To run the browser tests against a real server, see [apps/web/README.md](apps/web/README.md).
