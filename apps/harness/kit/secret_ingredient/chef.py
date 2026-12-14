#!/usr/bin/env python3
"""Secret Ingredient's training kit (docs/games/secret-ingredient.md, section 4).

    chef.py train --data <csv>... --recipe linear|rff|select --budget <n>
                  [--tape <csv>] [--weight-tail <rows>:<w>] [--seed <n>] [--urgency <u>]
                  --out <file>
    chef.py taste --model <file> --data <csv> [--history 16]

`train` reads tapes in the dataset's columns (the reveal's si-dataset.csv, a pit stop's
si-tape-<step>.csv) and writes an si/1 model file: the observation scaled, one tanh layer or
none, a ridge readout, a constant urgency, state passed through. The same inputs give the same
bytes: run it with OPENBLAS_NUM_THREADS=1 so the sums are added in one order.

Budgets are counts, never time: `linear` fits the first <n> rows (0: all); `rff` has <n> tanh
units; `select` draws <n> candidate units and keeps those that lower the error on held-out
episodes. `--weight-tail 120:5` weights the last 120 rows five times, for a retrain on a tape.
`--tape` is the house sous-chef's retrain in a pit stop: an `rff` fitted on --data as usual, then
a correction on its ten straight feed units, under a heavy ridge (λ = 120 however long the
tape), fitted to what it gets wrong on the tape (--weight-tail then weights the tape's last
rows; the house weights the last 100 rows or the last quarter, whichever is longer, ten times),
so what changed on a feed is relearned from recent rows and what it knew of the rest is kept.

`taste` paper-trades a model on each episode of a tape by section 2's rule, the first
<history> rows of each only feeding the observation, and prints JSON: profit, trades and
turnover per episode, and val, their mean. On a validation slice it gives the game's numbers.

It knows the family, never an ingredient: everything it learns is in the files it is given.
Only numpy and onnx.
"""

import argparse
import json
import sys

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper
from onnx.reference import ReferenceEvaluator

OBS = 24
STATE = 16
FEEDS = 10
LAGS = 8
HORIZON = 4
HISTORY = 16
# The paper account's inputs: the dataset has no account, so no recipe reads them.
ACCOUNT_INPUTS = (11, 12)
# Inputs a straight line takes, in this order: feeds, returns newest first, book, vol, clock.
LINEAR_ORDER = [13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 23, 0]
COLUMNS = (["episode", "step", "ret", "spread", "imbalance", "vol16"]
           + [chr(ord("A") + i) for i in range(FEEDS)] + ["fair_ret", "mark"])


# ---- Tapes ---------------------------------------------------------------------------------

def read_tape(path):
    """A tape's columns by name. Several files are read one after another, each its own run
    of episodes."""
    with open(path) as f:
        header = f.readline().strip().split(",")
    if header != COLUMNS:
        sys.exit(f"{path}: the header is not the dataset's")
    data = np.loadtxt(path, delimiter=",", skiprows=1, dtype=np.float64, ndmin=2)
    return {name: data[:, i] for i, name in enumerate(COLUMNS)}


def read_tapes(paths):
    tapes = [read_tape(p) for p in paths]
    out = {}
    for name in COLUMNS:
        out[name] = np.concatenate([t[name] for t in tapes])
    # Episodes numbered per file would run together: make each file's distinct.
    ep = []
    for i, t in enumerate(tapes):
        ep.append(t["episode"] + i * 1_000_000)
    out["episode"] = np.concatenate(ep)
    return out


def runs(episode):
    """(start, end) of each run of equal episode numbers."""
    cuts = np.flatnonzero(np.diff(episode) != 0) + 1
    starts = np.concatenate([[0], cuts])
    ends = np.concatenate([cuts, [len(episode)]])
    return list(zip(starts.tolist(), ends.tolist()))


def observe(tape, start, t, time_left, position, equity):
    """Section 5's observation at row t, returns from before `start` read as zero."""
    obs = np.zeros(OBS, dtype=np.float32)
    obs[0] = time_left
    for lag in range(LAGS):
        if t - lag >= start:
            obs[1 + lag] = tape["ret"][t - lag]
    obs[9] = tape["spread"][t]
    obs[10] = tape["imbalance"][t]
    obs[11] = position
    obs[12] = equity
    for i in range(FEEDS):
        obs[13 + i] = tape[chr(ord("A") + i)][t]
    obs[23] = tape["vol16"][t]
    return obs


def table(tape, tail=None):
    """Inputs, target and weight for every row with HORIZON rows after it in its episode. The
    target is tanh(S4 / (0.5 sd(S4))), S4 the next four fair_ret summed."""
    n = len(tape["ret"])
    rets = tape["ret"]
    xs, sums, ws, eps = [], [], [], []
    tail_from = n - tail[0] if tail else None
    for start, end in runs(tape["episode"]):
        length = end - start
        idx = np.arange(start, end - HORIZON)
        if len(idx) == 0:
            continue
        x = np.zeros((len(idx), OBS), dtype=np.float32)
        x[:, 0] = 1.0 - (idx - start) / length
        for lag in range(LAGS):
            src = idx - lag
            ok = src >= start
            x[ok, 1 + lag] = rets[src[ok]]
        x[:, 9] = tape["spread"][idx]
        x[:, 10] = tape["imbalance"][idx]
        x[:, 12] = 1.0
        for i in range(FEEDS):
            x[:, 13 + i] = tape[chr(ord("A") + i)][idx]
        x[:, 23] = tape["vol16"][idx]
        fr = tape["fair_ret"]
        s = sum(fr[idx + h] for h in range(1, HORIZON + 1))
        w = np.ones(len(idx))
        if tail_from is not None:
            w[idx >= tail_from] = tail[1]
        xs.append(x.astype(np.float64))
        sums.append(s)
        ws.append(w)
        eps.append(tape["episode"][idx])
    if not xs:
        sys.exit("no rows to learn from: each episode needs more than four rows")
    s = np.concatenate(sums)
    sd = max(float(np.sqrt(np.mean((s - s.mean()) ** 2))), 1e-12)
    return np.concatenate(xs), np.tanh(s / (0.5 * sd)), np.concatenate(ws), np.concatenate(eps)


# ---- Learning ------------------------------------------------------------------------------

def scaler(x):
    mean = x.mean(axis=0)
    var = ((x - mean) ** 2).mean(axis=0)
    inv = np.where(var > 1e-18, 1.0 / np.sqrt(np.maximum(var, 1e-300)), 0.0)
    for i in ACCOUNT_INPUTS:
        mean[i], inv[i] = 0.0, 0.0
    return mean, inv


def ridge(h, y, w, per_row=1e-3):
    """Weighted ridge, intercept unpenalised, lambda = per_row x rows."""
    total = max(w.sum(), 1e-12)
    hm = (w[:, None] * h).sum(axis=0) / total
    ym = float((w * y).sum() / total)
    c = h - hm
    a = (c * w[:, None]).T @ c
    b = (c * w[:, None]).T @ (y - ym)
    a[np.diag_indices_from(a)] += per_row * len(h)
    beta = np.linalg.solve(a, b)
    return beta, ym - float(beta @ hm)


def linear_units():
    v = np.zeros((len(LINEAR_ORDER), OBS))
    for j, i in enumerate(LINEAR_ORDER):
        v[j, i] = 0.25
    return v, np.zeros(len(LINEAR_ORDER))


def draw_units(rng, count):
    """Random tanh units, each reading two inputs: the feeds and the newest return twice as
    often as the rest."""
    pool = [i for i in range(OBS) if i not in ACCOUNT_INPUTS] + list(range(13, 23)) + [1]
    v = np.zeros((count, OBS))
    for j in range(count):
        for _ in range(2):
            v[j, pool[rng.integers(len(pool))]] += rng.standard_normal() * 1.5
    return v, rng.standard_normal(count)


def quad_units(rng, count):
    """Units in fours over a random pair of inputs, tanh(c +- a zi +- a zj): what one input says
    while another is high or low."""
    pool = list(range(13, 23)) + [1]
    vs, cs = [], []
    while len(vs) + 4 <= count:
        i, j = rng.choice(len(pool), size=2, replace=False)
        a, c = rng.uniform(0.6, 1.6), rng.uniform(0.3, 1.2)
        for si, sj in ((1, 1), (-1, -1), (1, -1), (-1, 1)):
            v = np.zeros(OBS)
            v[pool[i]], v[pool[j]] = si * a, sj * a
            vs.append(v)
            cs.append(c)
    return np.array(vs).reshape(-1, OBS), np.array(cs)


def features(z, v, c):
    return np.tanh(z @ v.T + c)


def fold(mean, inv, v, c, beta, intercept):
    """The network as layers on the raw observation: the scaling folded into the first."""
    w1 = (v * inv).T                       # inputs x units
    b1 = c - mean @ w1
    return [(w1, b1, True), (beta.reshape(-1, 1), np.array([intercept]), False)]


def train_linear(x, y, w, budget):
    if budget:
        x, y, w = x[:budget], y[:budget], w[:budget]
    mean, inv = scaler(x)
    beta, intercept = ridge((x - mean) * inv, y, w)
    wl = beta * inv
    return [(wl.reshape(-1, 1), np.array([intercept - float(wl @ mean)]), False)]


def train_rff(x, y, w, budget, seed):
    rng = np.random.default_rng(seed)
    width = max(budget, 1)
    lv, lc = linear_units()
    lv, lc = lv[:width], lc[:width]
    qv, qc = quad_units(rng, width - len(lv))
    dv, dc = draw_units(rng, width - len(lv) - len(qv))
    v, c = np.vstack([lv, qv, dv]), np.concatenate([lc, qc, dc])
    mean, inv = scaler(x)
    h = features((x - mean) * inv, v, c)
    beta, intercept = ridge(h, y, w)
    return fold(mean, inv, v, c, beta, intercept)


# The refit corrects the first ten straight units (one a feed) under a heavy ridge, lambda 120
# however long the tape, as the house sous-chef's retrain does (learn.rs, ADAPT_UNITS and
# ADAPT_LAMBDA).
REFIT_UNITS = 10
REFIT_LAMBDA = 120.0


def refit_rff(x, y, w, tx, ty, tw, budget, seed):
    """`train_rff` on (x, y, w), then a ridge correction on its straight feed units fitted to
    the residuals on the tape (tx, ty, tw), the scaling kept from the first fit."""
    rng = np.random.default_rng(seed)
    width = max(budget, 1)
    lv, lc = linear_units()
    lv, lc = lv[:width], lc[:width]
    qv, qc = quad_units(rng, width - len(lv))
    dv, dc = draw_units(rng, width - len(lv) - len(qv))
    v, c = np.vstack([lv, qv, dv]), np.concatenate([lc, qc, dc])
    mean, inv = scaler(x)
    beta, intercept = ridge(features((x - mean) * inv, v, c), y, w)
    th = features((tx - mean) * inv, v, c)
    residual = ty - (th @ beta + intercept)
    straight = min(REFIT_UNITS, len(lv))
    delta, shift = ridge(th[:, :straight], residual, tw, REFIT_LAMBDA / max(len(th), 1))
    beta = beta.copy()
    beta[:straight] += delta
    return fold(mean, inv, v, c, beta, intercept + shift)


def train_select(x, y, w, eps, budget, seed):
    """Draws `budget` candidates eight at a time and keeps each that lowers the squared error
    on the last quarter of the episodes."""
    rng = np.random.default_rng(seed)
    mean, inv = scaler(x)
    z = (x - mean) * inv
    unique = list(dict.fromkeys(eps.tolist()))
    if len(unique) >= 2:
        held = np.isin(eps, unique[len(unique) - -(-len(unique) // 4):])
    else:
        held = np.arange(len(y)) >= len(y) * 3 // 4
    fit = ~held

    def error(h):
        beta, intercept = ridge(h[fit], y[fit], w[fit])
        return float(np.mean((h[held] @ beta + intercept - y[held]) ** 2))

    kept_v, kept_c = np.zeros((0, OBS)), np.zeros(0)
    h = np.zeros((len(y), 0))
    best = float(np.mean((y[fit] @ w[fit] / w[fit].sum() - y[held]) ** 2))
    for _ in range(-(-max(budget, 1) // 8)):
        v, c = draw_units(rng, 8)
        cols = features(z, v, c)
        for j in range(8):
            trial = np.hstack([h, cols[:, j:j + 1]])
            e = error(trial)
            if e < best:
                best, h = e, trial
                kept_v, kept_c = np.vstack([kept_v, v[j]]), np.append(kept_c, c[j])
    if len(kept_c) == 0:
        return train_linear(x, y, w, 0)
    beta, intercept = ridge(h, y, w)
    return fold(mean, inv, kept_v, kept_c, beta, intercept)


# ---- The file ------------------------------------------------------------------------------

def write(layers, urgency):
    """An si/1 file in the graph the host's own seats use: MatMul, Add and Tanh per layer,
    Concat with a constant urgency, state_out = Identity(state). ONNX opset 13, IR 7."""
    nodes, init = [], []
    src = "observation"
    for k, (wk, bk, tanh) in enumerate(layers):
        init.append(numpy_helper.from_array(np.asarray(wk, dtype=np.float32), f"w{k}"))
        init.append(numpy_helper.from_array(np.asarray(bk, dtype=np.float32).reshape(1, -1), f"b{k}"))
        nodes.append(helper.make_node("MatMul", [src, f"w{k}"], [f"m{k}"]))
        nodes.append(helper.make_node("Add", [f"m{k}", f"b{k}"], [f"a{k}"]))
        src = f"a{k}"
        if tanh:
            nodes.append(helper.make_node("Tanh", [src], [f"h{k}"]))
            src = f"h{k}"
    init.append(numpy_helper.from_array(np.array([[urgency]], dtype=np.float32), "urgency"))
    nodes.append(helper.make_node("Concat", [src, "urgency"], ["action"], axis=1))
    nodes.append(helper.make_node("Identity", ["state"], ["state_out"]))
    port = lambda name, n: helper.make_tensor_value_info(name, TensorProto.FLOAT, [1, n])
    graph = helper.make_graph(nodes, "mlp", [port("observation", OBS), port("state", STATE)],
                              [port("action", 2), port("state_out", STATE)], init)
    model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 13)],
                              ir_version=7, producer_name="botshot chef")
    onnx.checker.check_model(model)
    return model.SerializeToString(deterministic=True)


# ---- Tasting -------------------------------------------------------------------------------

def half_away(x):
    return float(np.sign(x) * np.floor(abs(x) + 0.5))


def taste_run(model, tape, start, end, history, max_position, start_equity, fee_bps):
    """Section 2's paper trading on rows start..end, the first `history` only observed."""
    state = np.zeros((1, STATE), dtype=np.float32)
    fee = fee_bps / 10_000.0
    tasted = (end - start) - history
    pos, target, equity = 0, 0.0, float(start_equity)
    trades = turnover = 0
    mark, spread = tape["mark"], tape["spread"]
    for t in range(start + history, end - 1):
        obs = observe(tape, start, t, 1.0 - (t - start - history) / tasted,
                      pos / max_position, equity / start_equity)
        try:
            action, state_out = model.run(None, {"observation": obs.reshape(1, OBS), "state": state})
            value = float(np.asarray(action).reshape(-1)[0])
            if np.isfinite(value):
                target = value
            state = np.asarray(state_out, dtype=np.float32).reshape(1, STATE)
        except Exception:  # an erring call keeps the last target, as the game does
            pass
        want = int(half_away(min(max(target, -1.0), 1.0) * max_position))
        change = abs(want - pos)
        if change > 0:
            equity -= change * mark[t] * (spread[t] / 200.0 + fee)
            trades += 1
            turnover += change
        pos = want
        equity += pos * (mark[t + 1] - mark[t])
    return half_away((equity - start_equity) * 100.0) / 100.0, trades, turnover


# ---- Commands ------------------------------------------------------------------------------

def cmd_train(args):
    tail = None
    if args.weight_tail:
        rows, weight = args.weight_tail.split(":")
        tail = (int(rows), float(weight))
    if args.tape:
        if args.recipe != "rff":
            sys.exit("--tape refits an rff recipe only")
        x, y, w, _ = table(read_tapes(args.data))
        tape = read_tape(args.tape)
        tape["episode"] = np.zeros_like(tape["episode"])  # the tape is one run of service
        tx, ty, tw, _ = table(tape, tail)
        layers = refit_rff(x, y, w, tx, ty, tw, args.budget, args.seed)
        y = ty
    else:
        x, y, w, eps = table(read_tapes(args.data), tail)
        if args.recipe == "linear":
            layers = train_linear(x, y, w, args.budget)
        elif args.recipe == "rff":
            layers = train_rff(x, y, w, args.budget, args.seed)
        else:
            layers = train_select(x, y, w, eps, args.budget, args.seed)
    data = write(layers, args.urgency)
    with open(args.out, "wb") as f:
        f.write(data)
    print(json.dumps({"out": args.out, "bytes": len(data), "rows": int(len(y)),
                      "units": int(layers[0][0].shape[1]) if len(layers) > 1 else 0}))


def cmd_taste(args):
    model = ReferenceEvaluator(onnx.load(args.model))
    tape = read_tape(args.data)
    out = []
    for start, end in runs(tape["episode"]):
        profit, trades, turnover = taste_run(model, tape, start, end, args.history,
                                             args.max_position, args.start_equity,
                                             args.taker_fee_bps)
        out.append({"episode": int(tape["episode"][start]), "profit": profit,
                    "trades": trades, "turnover": turnover})
    val = half_away(sum(r["profit"] for r in out) / len(out) * 100.0) / 100.0 if out else None
    print(json.dumps({"slices": out, "val": val}))


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    t = sub.add_parser("train")
    t.add_argument("--data", nargs="+", required=True)
    t.add_argument("--recipe", choices=["linear", "rff", "select"], required=True)
    t.add_argument("--budget", type=int, default=0)
    t.add_argument("--tape")
    t.add_argument("--weight-tail")
    t.add_argument("--seed", type=int, default=1)
    t.add_argument("--urgency", type=float, default=0.5)
    t.add_argument("--out", required=True)
    s = sub.add_parser("taste")
    s.add_argument("--model", required=True)
    s.add_argument("--data", required=True)
    s.add_argument("--history", type=int, default=HISTORY)
    s.add_argument("--max-position", type=int, default=400)
    s.add_argument("--start-equity", type=float, default=10_000.0)
    s.add_argument("--taker-fee-bps", type=float, default=3.0)
    args = p.parse_args()
    {"train": cmd_train, "taste": cmd_taste}[args.cmd](args)


if __name__ == "__main__":
    main()
