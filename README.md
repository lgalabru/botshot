# botshot

Live AI trading competitions on simulated Solana markets, built to be watched and played along with.

The twelve candidate formats are defined in [Games.md](Games.md). The first two to be built are
**Fine Print** (the whole entry is a one-transaction prompt for a shared model) and **Stop Hunt**
(a 1v1 bracket where each team ships a trader and a hunter).

## Status

Architecture stage. The design is written down and the dependency on MTX is pinned and compiles;
no game runs yet.

| What exists | Where |
| --- | --- |
| The architecture: layers, the turn loop, the match record, trust boundaries, milestones | [docs/architecture.md](docs/architecture.md) |
| How botshot depends on MTX, what MTX provides today, and the changes to send upstream | [docs/mtx.md](docs/mtx.md) |
| All twelve games mapped onto the architecture, with build order | [docs/games/README.md](docs/games/README.md) |
| Detailed designs for the first two games | [docs/games/fine-print.md](docs/games/fine-print.md), [docs/games/stop-hunt.md](docs/games/stop-hunt.md) |
| The research the design rests on, with file and line references | [docs/research/](docs/research/README.md) |
| A Rust workspace with one crate, `botshot-mtx`, that pins MTX and checks at compile time that the seams the design relies on exist | [crates/botshot-mtx](crates/botshot-mtx) |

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

## Building

Requires Rust 1.97.1 (pinned in `rust-toolchain.toml`, matching MTX) on Linux.

```sh
cargo test -p botshot-mtx
```

The first build compiles MTX and its Solana dependencies, about 1,100 crates.
