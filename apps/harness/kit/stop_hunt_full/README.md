# Stop Hunt: training kit

Builds the house teams built into the game: five ONNX Traders (`trader/1`) and four ONNX Hunters
(`hunter/1`) in `crates/botshot-games/src/stop_hunt_full/house/`, with `manifest.json`; the 300
rows a Hunter file is qualified on, `qualify_hunter.bin`, beside them; and the harness's two
upload teams in `apps/harness/fixtures/stop_hunt_full/`. The design page,
[`docs/games/stop-hunt.md`](../../../../docs/games/stop-hunt.md), section 4, says what each model
does and what the sweep must show; section 5 names the observation indexes.

Keep the virtual environment outside the repository; `$VENV` below is its directory:

```sh
python3 -m venv "$VENV"
"$VENV/bin/pip" install -r apps/harness/kit/stop_hunt_full/requirements.txt

# 1. The training dump: one show bout per seed of holder against idle, 76 float32 a step
#    (about 7 MB; keep it outside the repository too).
cargo run --release -p botshot-games --example stop_hunt_full_market -- \
  dump --seeds 1-40 --out <work dir>

# 2. The models, the manifest, qualify_hunter.bin and the fixtures. One thread, so the
#    arithmetic, and the bytes, repeat.
OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1 "$VENV/bin/python" \
  apps/harness/kit/stop_hunt_full/make_house.py --dump <work dir>

# 3. The sweep: each house Trader against each house Hunter, one show bout per seed, on other
#    markets than the dump's.
cargo run --release -p botshot-games --example stop_hunt_full_market -- \
  sweep --house crates/botshot-games/src/stop_hunt_full/house --seeds 1-40
```

Step 2 compares what it wrote with the manifest that was there and prints `identical to the
earlier manifest` or each file that changed. Run twice on the same dump, on the same machine, it
writes the same bytes. Any change to the market (`stop_hunt_full/market.rs`) or to the show
settings changes the dump, so rebuild the models, rerun the sweep and paste its table into the
design page.

The sweep takes `--depth`, `--refill`, `--notional`, `--strength` and `--bleed` to try other
settings, and step 2 takes `--tune key=value,...` over the models' own numbers (the `TUNE` table
at the top of the script) and `--sniper-scale`. The checked-in models use neither.

Every model but `sniper` is a small graph of `Greater`, `Where`, `Mul`, `Tanh` and friends over
named indexes, its counters in `state`. The three hunting Hunters share one shape: they wait,
then commit to a push of 20 steps at full size and urgency toward the Trader's stop, then rest
and cover their position slowly. None fires before the price has come some way toward the
stop since the bout began. They differ in what fires the push: `burst` a thin book or a shake
toward the stop, `grind` the price alone (3 % toward the stop), `sniper` its ridge forecast of the
next 20 returns (fitted in float64 on the dump, λ = 10⁻³ × rows) pointing far enough at the stop.
