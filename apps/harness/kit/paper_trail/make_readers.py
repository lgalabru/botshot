"""Builds Paper Trail's five house readers: ONNX files of contract reader/1.

Reads the training dump the rules crate writes (`paper_trail_sim dump`), computes each reader's
features over it exactly as its graph does, fits one multinomial logistic readout per feature
set, and writes the graphs. See `docs/games/paper-trail.md`, sections 4 and 5.

Run from a virtual environment outside the repository (see README.md):

    OPENBLAS_NUM_THREADS=1 python make_readers.py --dump <dir with calls.bin and rounds.json>

It writes `<id>.onnx` for each reader and `manifest.json` into the house directory, then
compares what it wrote with the manifest that was there before and reports any difference.
Run twice on the same dump, it writes the same bytes.

The features, per company c, kept in the case file's notes so the reader needs no state:

- flow_c, at notes 48-53: before the first chunk of a tick every value is multiplied by
  0.99 ** since_last, and zeroed when new_round is 1; then every fill row adds side * notional
  to its company. Orders are not counted: a fill's side is the taker's, so flow is decayed
  signed taker notional.
- gross_c, at notes 54-59: the same, adding |side * notional|; lean_c = flow_c / (gross_c + 1),
  the share of the flow that is one way, which reads the same in a busy room as in a quiet one.
- move_c: context 10 + c.
- whale_watcher only, net at notes 60-155 (company-major, 16 slots each): zeroed when new_round
  is 1 and otherwise kept whole, so it is each slot's net position over the phase; each fill adds
  side * notional to slot `trader mod 16` of its company. From it
  conc_c = max_s |net| / (sum_s |net| + 1), the biggest buyer top_c = max(0, max_s net), the
  biggest seller bottom_c = max(0, -min_s net), and their squares: a bet sized to the news is
  what tells a merger from a beat, and the squares let one readout pick a size out of a range.

The readout: logits [6, 7] = F [6, f] . W [f, 7] + b, one W for every company, then a softmax
at the reader's temperature T taken on its departure from the round's prior,
softmax(logits / T + (1 - 1/T) ln prior), mixed with the prior when the reader says so, into the
answer, indexes 0-41. W and b are fitted in float64 on
standardized features (200 full-batch gradient steps of 0.5 from zeros, L2 0.01), then the
standardization is folded into them and they are cast to float32.
"""

import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

OPSET = 13
IR_VERSION = 7
ROWS = 128
ROW = 16
CONTEXT = 16
FILE = 256
COMPANIES = 6
OUTCOMES = 7
SLOTS = 16
DECAY = 0.99
FLOW_AT = 48
GROSS_AT = FLOW_AT + COMPANIES
NET_AT = GROSS_AT + COMPANIES
NET_END = NET_AT + COMPANIES * SLOTS
STEPS = 200
RATE = 0.5
L2 = 1e-2
# The prior's least value in the graph, so its logarithm stays finite in the warm-up (k = 0).
PRIOR_FLOOR = 1e-6
HERE = Path(__file__).resolve().parent
HOUSE = HERE.parents[3] / "crates" / "botshot-games" / "src" / "paper_trail" / "house"

FLOW_FEATURES = ["flow", "abs_flow", "move", "abs_move", "lean", "abs_lean", "gross"]
WHALE_FEATURES = FLOW_FEATURES + ["conc", "top", "bottom", "top_sq", "bottom_sq"]

# id, the features it reads, the temperature of its softmax, and the share of the prior mixed
# into its answer. `prior` has no readout: its answer is zeros, which the game reads as the
# prior.
READERS = [
    {"id": "prior"},
    {"id": "flow_reader", "features": FLOW_FEATURES, "temperature": 1.0, "prior_mix": 0.0},
    {"id": "whale_watcher", "features": WHALE_FEATURES, "temperature": 1.0, "prior_mix": 0.0},
    {"id": "hothead", "features": WHALE_FEATURES, "temperature": 0.7, "prior_mix": 0.0},
    {"id": "skeptic", "features": FLOW_FEATURES, "temperature": 2.0, "prior_mix": 0.5},
]


# ---- The dump and the features --------------------------------------------------------------


def load(dump):
    """Every trading call of the dump, in order: (sequence, context, rows)."""
    path = Path(dump)
    data = np.fromfile(path / "calls.bin", dtype="<f4")
    rounds = json.loads((path / "rounds.json").read_text())
    calls = []
    at = 0
    while at < len(data):
        seq = int(data[at])
        context = data[at + 1 : at + 1 + CONTEXT]
        n = int(context[4])
        start = at + 1 + CONTEXT
        tape = data[start : start + n * ROW].reshape(n, ROW)
        calls.append((seq, context, tape))
        at = start + n * ROW
    return calls, rounds


def samples(calls, rounds):
    """Features after the last chunk of every tick, per company, with the true outcome.

    The arithmetic is the graph's, in float64.
    """
    flow = np.zeros(COMPANIES)
    gross = np.zeros(COMPANIES)
    net = np.zeros((COMPANIES, SLOTS))
    rows = {name: [] for name in WHALE_FEATURES}
    labels = []
    for seq, context, tape in calls:
        if context[6] == 0:
            fresh = context[9] == 1
            keep = 0.0 if fresh else DECAY ** float(context[3])
            flow *= keep
            gross *= keep
            net *= 0.0 if fresh else 1.0
        fills = tape[(tape[:, 0] == 1) & (tape[:, 1] == 1)]
        if len(fills):
            company = fills[:, 2].astype(int)
            signed = fills[:, 3].astype(np.float64) * fills[:, 5].astype(np.float64)
            slot = np.fmod(fills[:, 7], SLOTS).astype(int)
            np.add.at(flow, company, signed)
            np.add.at(gross, company, np.abs(signed))
            np.add.at(net, (company, slot), signed)
        if context[6] != context[7] - 1:
            continue
        move = context[10:16].astype(np.float64)
        absnet = np.abs(net)
        denom = absnet.sum(axis=1) + 1.0
        rows["flow"].append(flow.copy())
        rows["abs_flow"].append(np.abs(flow))
        rows["move"].append(move)
        rows["abs_move"].append(np.abs(move))
        lean = flow / (gross + 1.0)
        rows["lean"].append(lean)
        rows["abs_lean"].append(np.abs(lean))
        rows["gross"].append(gross.copy())
        rows["conc"].append(absnet.max(axis=1) / denom)
        top = np.maximum(net.max(axis=1), 0.0)
        bottom = np.maximum(-net.min(axis=1), 0.0)
        rows["top"].append(top)
        rows["bottom"].append(bottom)
        rows["top_sq"].append(top * top)
        rows["bottom_sq"].append(bottom * bottom)
        labels.append(rounds[seq]["outcomes"])
    columns = {name: np.concatenate(values) for name, values in rows.items()}
    return columns, np.concatenate([np.asarray(o, dtype=int) for o in labels])


# ---- The readout ----------------------------------------------------------------------------


def fit(x, y):
    """Multinomial logistic regression on standardized x; W and b for the raw features."""
    mean = x.mean(axis=0)
    sd = x.std(axis=0)
    sd[sd == 0] = 1.0
    z = (x - mean) / sd
    target = np.eye(OUTCOMES)[y]
    w = np.zeros((x.shape[1], OUTCOMES))
    b = np.zeros(OUTCOMES)
    for _ in range(STEPS):
        logits = z @ w + b
        logits -= logits.max(axis=1, keepdims=True)
        p = np.exp(logits)
        p /= p.sum(axis=1, keepdims=True)
        err = (p - target) / len(z)
        w -= RATE * (z.T @ err + L2 * w)
        b -= RATE * err.sum(axis=0)
    raw_w = w / sd[:, None]
    raw_b = b - (mean / sd) @ w
    return raw_w, raw_b


def log_loss(x, y, w, b, temperature, prior_mix, k):
    """Mean log loss per company against the prior's, in nats, as the graph reads."""
    prior = np.full(OUTCOMES, k / 36.0)
    prior[0] = 1.0 - k / 6.0
    logits = (x @ w + b) / temperature + (1.0 - 1.0 / temperature) * np.log(prior)
    logits -= logits.max(axis=1, keepdims=True)
    p = np.exp(logits)
    p /= p.sum(axis=1, keepdims=True)
    p = (1.0 - prior_mix) * p + prior_mix * prior
    return float(-np.log(p[np.arange(len(y)), y]).mean() + np.log(prior[y]).mean())


# ---- The graph ------------------------------------------------------------------------------


def const(array, name, dtype=np.float32):
    return numpy_helper.from_array(np.asarray(array, dtype=dtype), name)


def ports():
    inputs = [
        helper.make_tensor_value_info("tape", TensorProto.FLOAT, [1, ROWS, ROW]),
        helper.make_tensor_value_info("context", TensorProto.FLOAT, [1, CONTEXT]),
        helper.make_tensor_value_info("case_file", TensorProto.FLOAT, [1, FILE]),
    ]
    outputs = [helper.make_tensor_value_info("case_file_out", TensorProto.FLOAT, [1, FILE])]
    return inputs, outputs


def finish(nodes, inits, name):
    inputs, outputs = ports()
    g = helper.make_graph(nodes, name, inputs, outputs, initializer=inits)
    model = helper.make_model(
        g,
        opset_imports=[helper.make_opsetid("", OPSET)],
        ir_version=IR_VERSION,
        producer_name="botshot paper_trail kit",
    )
    onnx.checker.check_model(model, full_check=True)
    return model.SerializeToString(deterministic=True)


def prior_graph():
    """Zeros in, zeros out: the game reads an empty answer as the prior."""
    nodes = [helper.make_node("Mul", ["case_file", "zeros"], ["case_file_out"])]
    return finish(nodes, [const(np.zeros((1, FILE)), "zeros")], "prior")


def reader_graph(reader, w, b):
    whale = "conc" in reader["features"]
    inits = [
        const(1.0 / reader["temperature"], "inv_t"),
        const(w, "w"),
        const(b, "b"),
        const(np.arange(COMPANIES), "companies"),
        const(DECAY, "decay"),
        const(0.0, "zero"),
        const(1.0, "one"),
        const([1, COMPANIES], "flat6", np.int64),
        const([COMPANIES, 1], "column", np.int64),
        const([1, COMPANIES * OUTCOMES], "answer_shape", np.int64),
        const([-1], "last", np.int64),
        const([1], "axis1", np.int64),
    ]
    if whale:
        inits += [
            const(np.arange(SLOTS), "slots"),
            const(SLOTS, "slot_count"),
            const([1, COMPANIES, SLOTS], "net_shape", np.int64),
            const([1, COMPANIES * SLOTS], "net_flat", np.int64),
            const([2], "axis2", np.int64),
        ]
    for name, at in [("present", 0), ("kind", 1), ("company", 2), ("side", 3), ("notional", 5)] + (
        [("trader", 7)] if whale else []
    ):
        inits.append(const(at, f"col_{name}", np.int64))
    slices = [("since", "context", 3, 4), ("chunk", "context", 6, 7),
              ("fresh", "context", 9, 10), ("move", "context", 10, 16),
              ("reserved", "case_file", 42, 48), ("flow_old", "case_file", FLOW_AT, GROSS_AT),
              ("gross_old", "case_file", GROSS_AT, NET_AT)]
    if whale:
        slices += [("net_old", "case_file", NET_AT, NET_END), ("rest", "case_file", NET_END, FILE)]
    else:
        slices += [("notes_after_flow", "case_file", NET_AT, FILE)]
    if reader["prior_mix"] > 0 or reader["temperature"] != 1.0:
        slices += [("k", "context", 8, 9)]
    n = helper.make_node
    nodes = []
    for name in ["present", "kind", "company", "side", "notional"] + (["trader"] if whale else []):
        nodes.append(n("Gather", ["tape", f"col_{name}"], [name], axis=2))
    for name, source, start, end in slices:
        inits.append(const([start], f"{name}_from", np.int64))
        inits.append(const([end], f"{name}_to", np.int64))
        nodes.append(n("Slice", [source, f"{name}_from", f"{name}_to", "axis1"], [name]))
    nodes += [
        # A fill's signed notional; zero for an order or padding.
        n("Mul", ["present", "kind"], ["is_fill"]),
        n("Mul", ["side", "notional"], ["signed_all"]),
        n("Mul", ["is_fill", "signed_all"], ["signed"]),
        n("Unsqueeze", ["company", "last"], ["company_col"]),
        n("Equal", ["company_col", "companies"], ["company_hit"]),
        n("Cast", ["company_hit"], ["company_oh"], to=TensorProto.FLOAT),
        n("Unsqueeze", ["signed", "axis1"], ["signed_row"]),
        n("MatMul", ["signed_row", "company_oh"], ["flow_add3"]),
        n("Reshape", ["flow_add3", "flat6"], ["flow_add"]),
        # The decay: before a tick's first chunk only, and to zero on a phase's first call.
        n("Equal", ["chunk", "zero"], ["first_hit"]),
        n("Cast", ["first_hit"], ["first"], to=TensorProto.FLOAT),
        n("Mul", ["since", "first"], ["elapsed"]),
        n("Pow", ["decay", "elapsed"], ["kept"]),
        n("Sub", ["one", "fresh"], ["stale"]),
        n("Mul", ["kept", "stale"], ["keep"]),
        n("Mul", ["flow_old", "keep"], ["flow_kept"]),
        n("Add", ["flow_kept", "flow_add"], ["flow"]),
        n("Abs", ["flow"], ["abs_flow"]),
        n("Abs", ["move"], ["abs_move"]),
        # Gross: the same, unsigned. Lean: flow as a share of it, the same in a busy room as
        # in a quiet one.
        n("Abs", ["signed_row"], ["unsigned_row"]),
        n("MatMul", ["unsigned_row", "company_oh"], ["gross_add3"]),
        n("Reshape", ["gross_add3", "flat6"], ["gross_add"]),
        n("Mul", ["gross_old", "keep"], ["gross_kept"]),
        n("Add", ["gross_kept", "gross_add"], ["gross"]),
        n("Add", ["gross", "one"], ["gross_plus"]),
        n("Div", ["flow", "gross_plus"], ["lean"]),
        n("Abs", ["lean"], ["abs_lean"]),
    ]
    columns = {name: name for name in FLOW_FEATURES}
    if whale:
        nodes += [
            n("Mod", ["trader", "slot_count"], ["slot"], fmod=1),
            n("Unsqueeze", ["slot", "last"], ["slot_col"]),
            n("Equal", ["slot_col", "slots"], ["slot_hit"]),
            n("Cast", ["slot_hit"], ["slot_oh"], to=TensorProto.FLOAT),
            n("Unsqueeze", ["signed", "last"], ["signed_col"]),
            n("Mul", ["company_oh", "signed_col"], ["by_company"]),
            n("Transpose", ["by_company"], ["by_company_t"], perm=[0, 2, 1]),
            n("MatMul", ["by_company_t", "slot_oh"], ["net_add"]),
            n("Reshape", ["net_old", "net_shape"], ["net_old3"]),
            n("Unsqueeze", ["stale", "last"], ["stale3"]),
            n("Mul", ["net_old3", "stale3"], ["net_kept"]),
            n("Add", ["net_kept", "net_add"], ["net"]),
            n("Abs", ["net"], ["abs_net"]),
            n("ReduceSum", ["abs_net", "axis2"], ["net_total"], keepdims=0),
            n("Add", ["net_total", "one"], ["denom"]),
            n("ReduceMax", ["abs_net"], ["big"], axes=[2], keepdims=0),
            n("Div", ["big", "denom"], ["conc"]),
            n("ReduceMax", ["net"], ["most"], axes=[2], keepdims=0),
            n("Relu", ["most"], ["top"]),
            n("ReduceMin", ["net"], ["least"], axes=[2], keepdims=0),
            n("Neg", ["least"], ["least_neg"]),
            n("Relu", ["least_neg"], ["bottom"]),
            n("Mul", ["top", "top"], ["top_sq"]),
            n("Mul", ["bottom", "bottom"], ["bottom_sq"]),
            n("Reshape", ["net", "net_flat"], ["net_out"]),
        ]
        columns.update({name: name for name in ["conc", "top", "bottom", "top_sq", "bottom_sq"]})
    for feature in reader["features"]:
        nodes.append(n("Reshape", [columns[feature], "column"], [f"f_{feature}"]))
    nodes += [
        n("Concat", [f"f_{f}" for f in reader["features"]], ["features"], axis=1),
        n("MatMul", ["features", "w"], ["logits_w"]),
        n("Add", ["logits_w", "b"], ["logits"]),
    ]
    t = reader["temperature"]
    mix = reader["prior_mix"]
    if t != 1.0 or mix > 0:
        # The round's prior from k: none 1 - k/6, each event k/36.
        per_k = np.full((1, OUTCOMES), 1.0 / 36.0)
        per_k[0, 0] = -1.0 / 6.0
        base = np.zeros((1, OUTCOMES))
        base[0, 0] = 1.0
        inits += [const(per_k, "prior_per_k"), const(base, "prior_base"),
                  const(PRIOR_FLOOR, "prior_floor")]
        nodes += [
            n("MatMul", ["k", "prior_per_k"], ["prior_k"]),
            n("Add", ["prior_k", "prior_base"], ["prior_raw"]),
            n("Max", ["prior_raw", "prior_floor"], ["prior_row"]),
        ]
    if t != 1.0:
        # Temperature on the readout's departure from the prior, so a cool reader is surer of
        # what it reads and a warm one leans back to the prior, not to every outcome alike.
        inits += [const(1.0 - 1.0 / t, "prior_weight")]
        nodes += [
            n("Mul", ["logits", "inv_t"], ["scaled"]),
            n("Log", ["prior_row"], ["log_prior"]),
            n("Mul", ["log_prior", "prior_weight"], ["prior_logits"]),
            n("Add", ["scaled", "prior_logits"], ["tempered"]),
        ]
    else:
        nodes.append(n("Identity", ["logits"], ["tempered"]))
    nodes.append(n("Softmax", ["tempered"], ["belief"], axis=1))
    if mix > 0:
        inits += [const(1.0 - mix, "own_share"), const(mix, "prior_share")]
        nodes += [
            n("Mul", ["prior_row", "prior_share"], ["prior_part"]),
            n("Mul", ["belief", "own_share"], ["own_part"]),
            n("Add", ["own_part", "prior_part"], ["answer6"]),
        ]
    else:
        nodes.append(n("Identity", ["belief"], ["answer6"]))
    nodes.append(n("Reshape", ["answer6", "answer_shape"], ["answer"]))
    if whale:
        parts = ["answer", "reserved", "flow", "gross", "net_out", "rest"]
    else:
        parts = ["answer", "reserved", "flow", "gross", "notes_after_flow"]
    nodes.append(n("Concat", parts, ["case_file_out"], axis=1))
    return finish(nodes, inits, reader["id"])


# ---- Main -----------------------------------------------------------------------------------


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--dump", required=True, help="the directory with calls.bin and rounds.json")
    parser.add_argument("--out", default=str(HOUSE), help="the house directory")
    args = parser.parse_args()
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    manifest_path = out_dir / "manifest.json"
    old = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}

    calls, rounds = load(args.dump)
    columns, y = samples(calls, rounds)
    ks = sorted({int(r["k"]) for r in rounds})
    k = ks[-1] if ks else 0
    print(f"{len(calls)} calls, {len(rounds)} rounds, {len(y)} samples, k {ks}")
    fits = {}
    manifest = {"layout": "reader/1", "calls": len(calls), "rounds": len(rounds),
                "samples": int(len(y)), "readers": {}}
    for reader in READERS:
        if "features" not in reader:
            data = prior_graph()
            entry = {}
        else:
            key = tuple(reader["features"])
            x = np.stack([columns[f] for f in reader["features"]], axis=1)
            if key not in fits:
                fits[key] = fit(x, y)
            w, b = fits[key]
            data = reader_graph(reader, w.astype(np.float32), b.astype(np.float32))
            gain = -log_loss(x, y, w, b, reader["temperature"], reader["prior_mix"], k)
            entry = {"features": reader["features"], "temperature": reader["temperature"],
                     "prior_mix": reader["prior_mix"],
                     "train_gain_nats": round(gain, 6)}
        (out_dir / f"{reader['id']}.onnx").write_bytes(data)
        entry.update({"file": f"{reader['id']}.onnx", "bytes": len(data),
                      "sha256": hashlib.sha256(data).hexdigest()})
        manifest["readers"][reader["id"]] = entry
        print(f"{reader['id']}: {len(data)} bytes {entry['sha256'][:16]} "
              f"{entry.get('train_gain_nats', '')}")
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")

    before = {rid: r.get("sha256") for rid, r in old.get("readers", {}).items()}
    after = {rid: r["sha256"] for rid, r in manifest["readers"].items()}
    if before == after:
        print("identical to the earlier manifest")
    else:
        for rid in sorted(set(before) | set(after)):
            if before.get(rid) != after.get(rid):
                print(f"changed: {rid}")


if __name__ == "__main__":
    main()
