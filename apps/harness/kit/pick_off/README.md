# Pick-Off: training kit

Builds the five house makers built into the game, ONNX models of layout `maker/1`, in
`crates/botshot-games/src/pick_off/house/`. The design page,
[`docs/games/pick-off.md`](../../../../docs/games/pick-off.md), section 4, says what they are and
what their sweep must show.

Keep the virtual environment outside the repository; `$VENV` below is its directory:

```sh
python3 -m venv "$VENV"
"$VENV/bin/pip" install -r apps/harness/kit/pick_off/requirements.txt

# 1. The training dump: demo stages of five skewers with full backfill, 40 seeds, with and
#    without decoy herds (about 17 MB; keep it outside the repository too).
cargo run --release -p botshot-games --example pick_off_market -- \
  dump --seeds 1-40 --out <work dir>

# 2. The makers and manifest.json. One thread, so the arithmetic, and the bytes, repeat.
OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1 "$VENV/bin/python" \
  apps/harness/kit/pick_off/make_makers.py --dump <work dir>

# 3. The sweep: the five, built in, in a demo stage per seed with full backfill.
cargo run --release -p botshot-games --example pick_off_market -- sweep --seeds 1-20
```

Step 2 compares what it wrote with the manifest that was there and prints `identical to the
earlier manifest` or each file that changed. Run twice on the same dump, on the same machine, it
writes the same bytes. The dump plays the built-in skewer, so after a change to the fixed makers
run step 2 once, rebuild, and dump again. Any change to the market (`pick_off/market.rs`) changes
the dump too: rebuild the makers, rerun the sweep and paste its table into the design page.

`--fixtures <dir>` also writes the harness's team files: `reader_small.onnx` (a smaller flow
reader), `over_cap.onnx` (over the 64 KiB cap) and `not_a_model.txt`.

The three fixed makers are one linear layer. The two fitted ones are a tanh layer of 64 fixed
random features on a few observation values, with an output fitted by ridge regression to where
`ref` goes in the next 24 steps. The momentum leaner reads only net market flow and is fitted to
the dump without herds, so it takes every one-sided rush for a tip. The flow reader also reads how
concentrated the flow is, sees both kinds of rush in its dump, and keeps an inventory lean. Neither
reads its own fills: those move with its own quotes, which the dump's skewer never pulls, and a
fit on them pulled at random.
