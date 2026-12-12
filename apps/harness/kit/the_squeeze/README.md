# The Squeeze: training kit

Builds the house ladders built into the game: five ladders of seven ONNX Traders, one per ring
cap, in `crates/botshot-games/src/the_squeeze/house/`. The design page,
[`docs/games/the-squeeze.md`](../../../../docs/games/the-squeeze.md), section 4, says what they are
and section 2 says what their sweep must show.

Keep the virtual environment outside the repository; `$VENV` below is its directory:

```sh
python3 -m venv "$VENV"
"$VENV/bin/pip" install -r apps/harness/kit/the_squeeze/requirements.txt

# 1. The training dump: 240,000 rows from markets nobody trades (about 70 MB; keep it outside
#    the repository too).
cargo run --release -p botshot-games --example the_squeeze_market -- \
  dump --seeds 1-40 --steps 6000 --out <work dir>

# 2. The ladders and manifest.json. One thread, so the arithmetic, and the bytes, repeat.
OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1 "$VENV/bin/python" \
  apps/harness/kit/the_squeeze/make_ladders.py --dump <work dir>

# 3. The sweep: every rung beside a flat seat for one show ring per seed.
cargo run --release -p botshot-games --example the_squeeze_market -- \
  sweep --ladders crates/botshot-games/src/the_squeeze/house --seeds 1-20
```

Step 2 compares what it wrote with the manifest that was there and prints `identical to the
earlier manifest` or each file that changed. Run twice on the same dump, on the same machine, it
writes the same bytes. Any change to the market (`the_squeeze/market.rs`) changes the dump, so
rebuild the ladders, rerun the sweep and paste its table into the design page.

Each student is one tanh layer of fixed random features (seeded by the ladder's place in the
list), with output weights by ridge regression. Rung k keeps the first features that fit in 0.9
of its cap, so every rung contains the next. The model keeps an average of its prediction in
`state[0]` and targets `tanh` of it: without that average a regression output never sits still
and the students paid the spread away. Every rung of a ladder is scaled by the same deviation, that
of the student 1,024 features wide, so a narrower rung that predicts less also bets less.
