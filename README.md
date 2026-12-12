# botshot

Live AI trading competitions on simulated Solana markets, built to be watched and played along with.

The twelve candidate formats are defined in [Games.md](Games.md). The first two to be built are
**Fine Print** (the whole entry is a one-transaction prompt for a shared model) and **Stop Hunt**
(a 1v1 bracket where each team ships a trader and a hunter).

## Status

A first playable version. An organizer sets up a match in the web app, players join with a code
and submit entries, the server runs the match, and everyone watches it live. It is a test
build: play money only, nothing on chain, no crowd features, and no sandbox around uploaded
models.

| What runs today | Notes |
| --- | --- |
| **Fine Print** | Heats, several runs per prompt, a rewrite window between heats, baselines, public prompts, ranking. On the practice market, or on real MTX sessions when the server is built with them |
| **Stop Hunt, stage one** | A one-against-one bracket of Trader models (ONNX uploads or built-in traders) on a volatile scripted market, with liquidation as the knockout. No Hunters yet. Practice market only |
| The **prompt model** | Any OpenAI-compatible endpoint, or a built-in test model that answers at random so the flow can be tried without one |
| The **match record** | Every entry, model call, decision, step and result, hash-chained, downloadable by the organizer |
| The **web app** | Organizer console, player dashboard and spectator view, fed live over a WebSocket |

| Where things are | |
| --- | --- |
| The HTTP API, the live feed and the phases of a match | [docs/api.md](docs/api.md) |
| The architecture: layers, the turn loop, the match record, trust boundaries, milestones | [docs/architecture.md](docs/architecture.md) |
| How botshot depends on MTX, what MTX provides today, and the changes to send upstream | [docs/mtx.md](docs/mtx.md) |
| All twelve games mapped onto the architecture, with build order | [docs/games/README.md](docs/games/README.md) |
| Detailed designs for the first two games | [docs/games/fine-print.md](docs/games/fine-print.md), [docs/games/stop-hunt.md](docs/games/stop-hunt.md) |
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
- a **proof layer** on Solana for the things that must be public and tamper-evident: prompts,
  weight and seed commitments, and the match record's root;
- an **audience layer**: a live feed, a web app, and wallet-based participation with play money.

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

| Setting | What it does |
| --- | --- |
| `PORT` | Where to listen. 8080 unless set |
| `BOTSHOT_DATA_DIR` | Where matches are kept. `./data` unless set |
| `BOTSHOT_ARCHIVE_DIR` | A second copy of every match, restored into an empty data directory at start-up |
| `BOTSHOT_WEB_DIR` | The built web app. Without it the server shows only a status page |
| `BOTSHOT_ADMIN_KEY` | Organizers sign in with this key |
| `BOTSHOT_ADMIN_EMAILS` | Organizers are these addresses, as vouched for by Google's sign-in proxy. Only behind that proxy |
| `BOTSHOT_LLM_URL`, `BOTSHOT_LLM_MODEL`, `BOTSHOT_LLM_API_KEY` | The model behind Fine Print prompts: an OpenAI-compatible endpoint. `BOTSHOT_LLM_AUTH=gcp` signs requests as the machine's Google service account instead of a key |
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
