# Paper Trail: training kit

Builds the five house readers built into the game, ONNX files of contract `reader/1`, in
`crates/botshot-games/src/paper_trail/house/` with `manifest.json`. The design page,
[`docs/games/paper-trail.md`](../../../../docs/games/paper-trail.md), section 4, says what they are
and what their sweep must show; section 5 is the contract.

Keep the virtual environment outside the repository; `$VENV` below is its directory:

```sh
python3 -m venv "$VENV"
"$VENV/bin/pip" install -r apps/harness/kit/paper_trail/requirements.txt

# 1. The training dump: 600 demo rounds with no seats, every other seed with 30 simulated
#    spectators beside the backfill (about 40 MB; keep it outside the repository too).
cargo run --release -p botshot-games --example paper_trail_sim -- \
  dump --seeds 1-200 --crowd 30 --out <work dir>

# 2. The readers and manifest.json. One thread, so the arithmetic, and the bytes, repeat.
OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1 "$VENV/bin/python" \
  apps/harness/kit/paper_trail/make_readers.py --dump <work dir>

# 3. The sweep: the five readers on backfill rounds, then with a crowd. Rebuild first, since
#    the readers are built into the game; or pass --readers <dir> to sweep files not yet
#    copied in (make_readers.py --out <dir>).
cargo run --release -p botshot-games --example paper_trail_sim -- sweep --seeds 1-50
cargo run --release -p botshot-games --example paper_trail_sim -- sweep --seeds 1-20 --crowd 30
```

Step 2 compares what it wrote with the manifest that was there and prints `identical to the
earlier manifest` or each file that changed. Run twice on the same dump, on the same machine, it
writes the same bytes, and the dump itself is the same for the same seeds. The dump seats no
readers, so it does not depend on the readers it trains. Any change to the backfill, the market
or the tape changes the dump: rebuild the readers, rerun the sweep and paste its table into the
design page.

Each reader keeps its features in its case file's notes (index 48 on), so it has no state of its
own: a decayed signed flow and gross volume per company, and for the whale watcher each of 16
hashed trader slots' net position over the round. The readout is one multinomial logistic
regression shared by every company, fitted on standardized features with the standardization
folded into the weights. The script's docstring gives the arithmetic, which the graph repeats.
Temperature is taken on a readout's departure from the round's prior, so the hothead (0.5) is
surer of what it reads and the skeptic (2, then mixed half and half with the prior) leans back
to the prior rather than to every outcome alike.
