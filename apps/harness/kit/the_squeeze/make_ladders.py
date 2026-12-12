"""Builds The Squeeze's house ladders: five ladders of seven ONNX Traders, one per ring cap.

Reads the training dump the rules crate writes and fits, per ladder, a teacher's target with a
student of random tanh features and ridge-regressed output weights. Rung k keeps the first h_k
features, the widest that fits in 0.9 of its ring's cap, so every rung contains the next one and
the only thing that changes down a ladder is size. See `docs/games/the-squeeze.md`, section 4.

Run from a virtual environment outside the repository (see README.md):

    OPENBLAS_NUM_THREADS=1 python make_ladders.py --dump <dir with observations.bin>

It writes `r1.onnx` … `r7.onnx` per ladder and `manifest.json` into the house directory, then
compares what it wrote with the manifest that was there before and reports any difference.
Run twice on the same dump, it writes the same bytes.
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

OPSET = 13
IR_VERSION = 7
OBS = 24
STATE = 16
AHEAD = 48
CAPS = [131072 >> k for k in range(7)]
FILL = 0.9
HERE = Path(__file__).resolve().parent
HOUSE = HERE.parents[3] / "crates" / "botshot-games" / "src" / "the_squeeze" / "house"

# Index ranges of the observation (section 5): 0 time_left, 1-16 returns, 17 spread,
# 18 imbalance, 19-23 the seat's own account.
RETURNS = list(range(1, 17))
RECENT = list(range(1, 5))
MARKET = list(range(1, 19))
ALL = list(range(0, 24))

# In this order: a ladder's place is the seed of its random features. `smoothing` is the weight
# of the newest prediction in the average the model keeps in its state; `gain` is the target's
# slope in deviations of the reference student's prediction. Both are the same for every rung
# of a ladder.
LADDERS = [
    {"id": "trend", "horizons": [48], "inputs": RECENT, "urgency": 0.3,
     "smoothing": 0.04, "gain": 0.7},
    {"id": "echo", "horizons": [4], "inputs": RETURNS + [17], "urgency": 0.7,
     "smoothing": 0.1, "gain": 0.3},
    {"id": "whisper", "horizons": [10], "inputs": MARKET, "urgency": 0.6,
     "smoothing": 0.1, "gain": 0.5},
    {"id": "full", "horizons": [4, 48], "inputs": ALL, "urgency": 0.4,
     "smoothing": 0.1, "gain": 0.8},
    {"id": "scalper", "horizons": [2], "inputs": MARKET, "urgency": 1.0,
     "smoothing": 0.2, "gain": 0.3},
]

# Rows per block when accumulating the normal equations, to keep memory small.
BLOCK = 8192
# The widest student fitted; rung 1's width is found below it.
MAX_WIDTH = 1400
# Every so many rows, the sample a rung's prediction deviation is measured on.
SAMPLE = 50
# The student whose prediction deviation sets a ladder's gain: about rung 1's width.
REFERENCE_WIDTH = 1024


def load(dump):
    path = Path(dump)
    if path.is_dir():
        path = path / "observations.bin"
    data = np.fromfile(path, dtype="<f4").reshape(-1, OBS + AHEAD)
    return data[:, :OBS].astype(np.float64), data[:, OBS:].astype(np.float64)


def teacher(returns, horizons):
    """tanh of the next H returns summed over half their deviation; the mean over horizons."""
    targets = []
    for h in horizons:
        summed = returns[:, :h].sum(axis=1)
        targets.append(np.tanh(summed / (0.5 * summed.std())))
    return np.mean(targets, axis=0)


def features(place, inputs, x):
    """The student's fixed first layer: input weights and biases on standardized inputs, folded
    back onto the raw observation so the graph needs no separate scaling step."""
    rng = np.random.default_rng(place)
    mean = x.mean(axis=0)
    sd = x.std(axis=0)
    sd[sd == 0] = 1.0
    w = rng.standard_normal((OBS, MAX_WIDTH)) / np.sqrt(len(inputs))
    b = rng.uniform(-1.0, 1.0, MAX_WIDTH)
    mask = np.zeros(OBS)
    mask[inputs] = 1.0
    w = w * mask[:, None] / sd[:, None]
    b = b - mean @ w
    return w, b


def normal_equations(x, y, w, b):
    """F'F and F'y over all rows, F the features with a leading column of ones."""
    width = w.shape[1] + 1
    gram = np.zeros((width, width))
    cross = np.zeros(width)
    for start in range(0, len(x), BLOCK):
        f = np.tanh(x[start : start + BLOCK] @ w + b)
        f = np.hstack([np.ones((len(f), 1)), f])
        gram += f.T @ f
        cross += f.T @ y[start : start + BLOCK]
    return gram, cross


def ridge(gram, cross, width, rows):
    lam = 1e-3 * rows
    a = gram[: width + 1, : width + 1] + lam * np.eye(width + 1)
    a[0, 0] -= lam  # the intercept is not shrunk
    return np.linalg.solve(a, cross[: width + 1])


def graph(name, w, b, out, urgency, smoothing):
    """The Trader: features, the prediction, its average kept in state[0], the target.

    `out` is already scaled by the gain and the smoothing weight, so the average needs only
    one multiply: avg' = (1 - smoothing) * avg + out(features).
    """
    def const(array, label):
        return numpy_helper.from_array(np.asarray(array), label)

    initializers = [
        const(w.astype(np.float32), "w1"),
        const(b.astype(np.float32).reshape(1, -1), "b1"),
        const(out[1:].astype(np.float32).reshape(-1, 1), "w2"),
        const(np.array([[out[0]]], dtype=np.float32), "b2"),
        const(np.array([[1.0 - smoothing]], dtype=np.float32), "keep"),
        const(np.array([[urgency]], dtype=np.float32), "urgency"),
        const(np.array([0], dtype=np.int64), "zero"),
        const(np.array([1], dtype=np.int64), "one"),
        const(np.array([STATE], dtype=np.int64), "end"),
    ]
    nodes = [
        helper.make_node("MatMul", ["observation", "w1"], ["h"]),
        helper.make_node("Add", ["h", "b1"], ["hb"]),
        helper.make_node("Tanh", ["hb"], ["f"]),
        helper.make_node("MatMul", ["f", "w2"], ["o"]),
        helper.make_node("Add", ["o", "b2"], ["p"]),
        helper.make_node("Slice", ["state", "zero", "one", "one"], ["avg"]),
        helper.make_node("Mul", ["avg", "keep"], ["kept"]),
        helper.make_node("Add", ["kept", "p"], ["avg_out"]),
        helper.make_node("Tanh", ["avg_out"], ["target"]),
        helper.make_node("Concat", ["target", "urgency"], ["action"], axis=1),
        helper.make_node("Slice", ["state", "one", "end", "one"], ["rest"]),
        helper.make_node("Concat", ["avg_out", "rest"], ["state_out"], axis=1),
    ]
    g = helper.make_graph(
        nodes,
        name,
        [
            helper.make_tensor_value_info("observation", TensorProto.FLOAT, [1, OBS]),
            helper.make_tensor_value_info("state", TensorProto.FLOAT, [1, STATE]),
        ],
        [
            helper.make_tensor_value_info("action", TensorProto.FLOAT, [1, 2]),
            helper.make_tensor_value_info("state_out", TensorProto.FLOAT, [1, STATE]),
        ],
        initializer=initializers,
    )
    model = helper.make_model(
        g,
        opset_imports=[helper.make_opsetid("", OPSET)],
        ir_version=IR_VERSION,
        producer_name="botshot the_squeeze kit",
    )
    onnx.checker.check_model(model, full_check=True)
    return model.SerializeToString(deterministic=True)


def spread(width, w, b, gram, cross, x, rows):
    """The deviation of a student's prediction over a fixed sample of the dump."""
    out = ridge(gram, cross, width, rows)
    sample = x[::SAMPLE]
    return (np.tanh(sample @ w[:, :width] + b[:width]) @ out[1:] + out[0]).std()


def rung_bytes(ladder, width, w, b, gram, cross, x, rows, reference):
    out = ridge(gram, cross, width, rows)
    # One deviation per ladder, the reference student's, sets every rung's gain: a narrower
    # student that predicts less moves its target less, so it bets in proportion to what it
    # knows instead of trading its noise at full size.
    scaled = out * (ladder["gain"] / reference) * ladder["smoothing"]
    name = f"{ladder['id']}_{width}"
    return graph(name, w[:, :width], b[:width], scaled, ladder["urgency"], ladder["smoothing"])


def widest(ladder, cap, w, b, gram, cross, x, rows, reference):
    """The widest student whose file fits in FILL of the cap, by measuring the file."""
    limit = int(FILL * cap)
    lo, hi = 1, MAX_WIDTH
    best = None
    while lo <= hi:
        mid = (lo + hi) // 2
        data = rung_bytes(ladder, mid, w, b, gram, cross, x, rows, reference)
        if len(data) <= limit:
            best = (mid, data)
            lo = mid + 1
        else:
            hi = mid - 1
    if best is None:
        sys.exit(f"{ladder['id']}: not even one feature fits in {limit} bytes")
    return best


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--dump", required=True, help="observations.bin, or its directory")
    parser.add_argument("--out", default=str(HOUSE), help="the house directory")
    args = parser.parse_args()
    out_dir = Path(args.out)
    old = {}
    manifest_path = out_dir / "manifest.json"
    if manifest_path.exists():
        old = json.loads(manifest_path.read_text())

    x, returns = load(args.dump)
    rows = len(x)
    print(f"{rows} rows")
    manifest = {"layout": "trader/1", "caps": CAPS, "fill": FILL, "rows": rows, "ladders": {}}
    for place, ladder in enumerate(LADDERS):
        y = teacher(returns, ladder["horizons"])
        w, b = features(place, ladder["inputs"], x)
        gram, cross = normal_equations(x, y, w, b)
        reference = spread(REFERENCE_WIDTH, w, b, gram, cross, x, rows)
        rungs = []
        ladder_dir = out_dir / ladder["id"]
        ladder_dir.mkdir(parents=True, exist_ok=True)
        for k, cap in enumerate(CAPS, start=1):
            width, data = widest(ladder, cap, w, b, gram, cross, x, rows, reference)
            (ladder_dir / f"r{k}.onnx").write_bytes(data)
            rungs.append(
                {
                    "ring": k,
                    "file": f"r{k}.onnx",
                    "width": width,
                    "bytes": len(data),
                    "cap": cap,
                    "sha256": hashlib.sha256(data).hexdigest(),
                }
            )
        manifest["ladders"][ladder["id"]] = {
            "horizons": ladder["horizons"],
            "inputs": ladder["inputs"],
            "urgency": ladder["urgency"],
            "smoothing": ladder["smoothing"],
            "gain": ladder["gain"],
            "rungs": rungs,
        }
        widths = ", ".join(str(r["width"]) for r in rungs)
        total = sum(r["bytes"] for r in rungs)
        print(f"{ladder['id']}: widths {widths}; {total} bytes")
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    total = sum(r["bytes"] for l in manifest["ladders"].values() for r in l["rungs"])
    print(f"all ladders: {total} bytes")

    if not old:
        print("no earlier manifest to compare with")
    elif old == manifest:
        print("identical to the earlier manifest")
    else:
        for name, ladder in manifest["ladders"].items():
            before = old.get("ladders", {}).get(name, {}).get("rungs", [])
            for rung in ladder["rungs"]:
                was = next((r for r in before if r["ring"] == rung["ring"]), None)
                if was != rung:
                    print(f"changed: {name}/{rung['file']}: {was} -> {rung}")
        for key in ("caps", "fill", "rows", "layout"):
            if old.get(key) != manifest.get(key):
                print(f"changed: {key}: {old.get(key)} -> {manifest.get(key)}")


if __name__ == "__main__":
    main()
