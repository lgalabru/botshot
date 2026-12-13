# Secret Ingredient: training kit

`chef.py` trains and tastes `si/1` model files for Secret Ingredient. It knows the family of
markets and nothing of any match's ingredient: everything it learns is in the files it is given,
so it is public. The design page, [`docs/games/secret-ingredient.md`](../../../../docs/games/secret-ingredient.md),
section 4, says what it is for; section 2 defines the tasting it repeats.

Keep the virtual environment outside the repository; `$VENV` below is its directory. Run with
one BLAS thread so the sums add up in one order and the bytes repeat.

```sh
python3 -m venv "$VENV"
"$VENV/bin/pip" install -r apps/harness/kit/secret_ingredient/requirements.txt
export OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1

# Train on the reveal's dataset, or on several tapes (a pit stop's tape after the dataset).
"$VENV/bin/python" apps/harness/kit/secret_ingredient/chef.py train \
  --data si-dataset.csv --recipe rff --budget 128 --out kitchen.onnx
"$VENV/bin/python" apps/harness/kit/secret_ingredient/chef.py train \
  --data si-dataset.csv si-tape-840.csv --recipe rff --budget 128 --weight-tail 120:5 --out stop.onnx

# Paper-trade a file on each episode of a tape, as a tasting does.
"$VENV/bin/python" apps/harness/kit/secret_ingredient/chef.py taste \
  --model kitchen.onnx --data si-validation.csv
```

Recipes, each a ridge readout (in float64, λ = 10⁻³ × rows) on the scaled observation, trained
toward `tanh(S₄ / (0.5 σ₄))`, `S₄` the next four `fair_ret` summed:

- `linear`: a straight line; `--budget` is how many rows it reads from the start (0: all).
- `rff`: one layer of `--budget` tanh units: 22 that each pass one input through nearly
  straight, the rest in fours over a random pair of feeds, `tanh(c ± a zᵢ ± a zⱼ)`.
- `select`: draws `--budget` random units eight at a time and keeps each that lowers the error
  on the last quarter of the episodes.

`--weight-tail <rows>:<w>` weights the last rows of the input `w` times, for a retrain on a tape.
`--seed` picks the random units; `--urgency` is the constant second output. `taste` prints JSON:
profit, trades and turnover per episode, and `val`, their mean; `--history` rows of each episode
(16, a validation slice's) are only observed.

## Last year's recipe

The house seat `old_recipe` is this kit's `rff` at 128 units on the dataset of ingredient seed
`last-year` at the show's sizes, checked in as
`crates/botshot-games/src/secret_ingredient/house/old_recipe.onnx` with its SHA-256 in `house.rs`.
To rebuild it after a change to the market (`secret_ingredient/market.rs` or `ingredient.rs`):

```sh
cargo build --release -p botshot-games --example secret_ingredient_market
target/release/examples/secret_ingredient_market dump --seed last-year --out <work dir>
"$VENV/bin/python" apps/harness/kit/secret_ingredient/chef.py train \
  --data <work dir>/si-dataset.csv --recipe rff --budget 128 \
  --out crates/botshot-games/src/secret_ingredient/house/old_recipe.onnx
sha256sum crates/botshot-games/src/secret_ingredient/house/old_recipe.onnx   # into house.rs
target/release/examples/secret_ingredient_market sweep --seeds 1-40         # into the page
```

## The test

Run twice, `train` writes the same bytes, and `taste` agrees with the game's tasting to the
credit on a dumped validation stream:

```sh
SI_MARKET=target/release/examples/secret_ingredient_market \
  "$VENV/bin/python" -m unittest apps/harness/kit/secret_ingredient/test_chef.py
```
