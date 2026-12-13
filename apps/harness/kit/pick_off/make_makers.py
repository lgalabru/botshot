"""Builds Pick-Off's house makers: five ONNX models of layout maker/1.

Three are fixed rules written as one linear layer (tight_quoter, wide_quoter, skewer). Two are
fitted to the training dump the rules crate writes (momentum_leaner, flow_reader): a student of
64 fixed random tanh features whose output weights are a ridge regression on where `ref` goes
in the next 24 steps. See `docs/games/pick-off.md`, section 4.

Run from a virtual environment outside the repository (see README.md):

    OPENBLAS_NUM_THREADS=1 python make_makers.py --dump <dir with observations.bin>

It writes `<id>.onnx` and `manifest.json` into the house directory, then compares what it wrote
with the manifest that was there before and reports any difference. Run twice on the same dump,
it writes the same bytes. With `--fixtures <dir>` it also writes the harness's team files.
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
OBS = 32
STATE = 16
ACTION = 4
AHEAD = 24
HERE = Path(__file__).resolve().parent
HOUSE = HERE.parents[3] / "crates" / "botshot-games" / "src" / "pick_off" / "house"

# The action is [a_bid, a_ask, a_bid_size, a_ask_size]: offsets in units of max_offset_ticks
# (40), sizes mapped from -1..1 onto 0..max_quote_lots (50).
MAX_OFFSET = 40.0


def size_action(lots):
    return 2.0 * lots / 50.0 - 1.0


# Fixed makers: action = observation @ w + b.
FIXED = {
    # Always one tick off ref; its size, not its price, gives way to inventory: a_bid_size =
    # size(20) - 6 inventory, a_ask_size = size(20) + 6 inventory (index 3), so the side it is
    # loaded on shows the minimum once it holds 20 lots.
    "tight_quoter": {
        "b": [1 / MAX_OFFSET, 1 / MAX_OFFSET, size_action(20), size_action(20)],
        "w": {(3, 2): -6.0, (3, 3): 6.0},
    },
    # Four ticks off and deep: the backstop the crowd reaches when the inside thins out.
    "wide_quoter": {
        "b": [4 / MAX_OFFSET, 4 / MAX_OFFSET, size_action(30), size_action(30)],
        "w": {},
    },
    # a_bid = (1 + 32 inventory) / 40, a_ask = (1 - 32 inventory) / 40; inventory is index 3.
    "skewer": {
        "b": [1 / MAX_OFFSET, 1 / MAX_OFFSET, size_action(30), size_action(30)],
        "w": {(3, 0): 32 / MAX_OFFSET, (3, 1): -32 / MAX_OFFSET},
    },
}

# Fitted makers, in this order: the seed of a maker's random features is its `seed`.
FITTED = [
    {"id": "momentum_leaner", "inputs": [19, 20, 21], "seed": 3, "units": 64, "base": 1, "dead": 0.2, "lean": 0.15, "skew": 0.0,
     "data": "no_herds.bin"},
    {"id": "flow_reader", "inputs": [19, 20, 21, 22], "seed": 4, "units": 64, "base": 1, "dead": 0.2, "lean": 0.2, "skew": 8 / MAX_OFFSET,
     "data": "observations.bin"},
]
# Section 11's small reader: the flow reader's features, fewer of them.
SMALL_READER_UNITS = 24
OVER_CAP_UNITS = 490
TEACHER_SCALE = 1.5


def const(array, name):
    return numpy_helper.from_array(np.asarray(array), name)


def finish(name, nodes, initializers):
    """The graph with the contract's tensors; state_out is the state, untouched."""
    nodes = nodes + [helper.make_node("Identity", ["state"], ["state_out"])]
    graph = helper.make_graph(
        nodes,
        name,
        [
            helper.make_tensor_value_info("observation", TensorProto.FLOAT, [1, OBS]),
            helper.make_tensor_value_info("state", TensorProto.FLOAT, [1, STATE]),
        ],
        [
            helper.make_tensor_value_info("action", TensorProto.FLOAT, [1, ACTION]),
            helper.make_tensor_value_info("state_out", TensorProto.FLOAT, [1, STATE]),
        ],
        initializer=initializers,
    )
    model = helper.make_model(
        graph,
        opset_imports=[helper.make_opsetid("", OPSET)],
        ir_version=IR_VERSION,
        producer_name="botshot pick_off kit",
    )
    onnx.checker.check_model(model, full_check=True)
    return model.SerializeToString(deterministic=True)


def linear(name, spec):
    w = np.zeros((OBS, ACTION), dtype=np.float32)
    for (row, col), value in spec["w"].items():
        w[row, col] = value
    b = np.asarray(spec["b"], dtype=np.float32).reshape(1, ACTION)
    nodes = [
        helper.make_node("MatMul", ["observation", "w"], ["h"]),
        helper.make_node("Add", ["h", "b"], ["action"]),
    ]
    return finish(name, nodes, [const(w, "w"), const(b, "b")])


def fitted_graph(name, w1, b1, w2, b2, spec):
    """m = tanh(obs @ w1 + b1) @ w2 + b2; then, with the maker's base offset in ticks and
    tilt = lean m - skew inventory (index 3),

    a_bid = (base + (40 - base) relu(-m - dead)) / 40 - tilt
    a_ask = (base + (40 - base) relu(m - dead)) / 40 + tilt
    sizes 0.2 (30 lots).
    """
    base, dead, lean = spec["base"], spec["dead"], spec["lean"]
    skew = np.zeros((OBS, 1))
    skew[3, 0] = spec["skew"]
    f32 = np.float32
    inits = [
        const(w1.astype(f32), "w1"),
        const(b1.astype(f32).reshape(1, -1), "b1"),
        const(w2.astype(f32).reshape(-1, 1), "w2"),
        const(np.array([[b2]], dtype=f32), "b2"),
        const(np.array([[dead]], dtype=f32), "dead"),
        const(np.array([[(MAX_OFFSET - base) / MAX_OFFSET]], dtype=f32), "pull"),
        const(np.array([[base / MAX_OFFSET]], dtype=f32), "base"),
        const(np.array([[lean]], dtype=f32), "lean"),
        const(np.array([[0.2, 0.2]], dtype=f32), "sizes"),
        const(skew.astype(f32), "skew"),
    ]
    nodes = [
        helper.make_node("MatMul", ["observation", "w1"], ["h"]),
        helper.make_node("Add", ["h", "b1"], ["hb"]),
        helper.make_node("Tanh", ["hb"], ["f"]),
        helper.make_node("MatMul", ["f", "w2"], ["o"]),
        helper.make_node("Add", ["o", "b2"], ["m"]),
        helper.make_node("Neg", ["m"], ["neg"]),
        helper.make_node("Sub", ["neg", "dead"], ["down_x"]),
        helper.make_node("Relu", ["down_x"], ["down"]),
        helper.make_node("Sub", ["m", "dead"], ["up_x"]),
        helper.make_node("Relu", ["up_x"], ["up"]),
        helper.make_node("Mul", ["m", "lean"], ["lean_m"]),
        helper.make_node("MatMul", ["observation", "skew"], ["skew_inv"]),
        helper.make_node("Sub", ["lean_m", "skew_inv"], ["tilt"]),
        helper.make_node("Mul", ["down", "pull"], ["bid_pull"]),
        helper.make_node("Add", ["base", "bid_pull"], ["bid_wide"]),
        helper.make_node("Sub", ["bid_wide", "tilt"], ["a_bid"]),
        helper.make_node("Mul", ["up", "pull"], ["ask_pull"]),
        helper.make_node("Add", ["base", "ask_pull"], ["ask_wide"]),
        helper.make_node("Add", ["ask_wide", "tilt"], ["a_ask"]),
        helper.make_node("Concat", ["a_bid", "a_ask", "sizes"], ["action"], axis=1),
    ]
    return finish(name, nodes, inits)


def load(path):
    data = np.fromfile(path, dtype="<f4").reshape(-1, OBS + AHEAD)
    return data[:, :OBS].astype(np.float64), data[:, OBS:].astype(np.float64)


def fit(spec, x, ahead, units):
    """The student: fixed tanh features on standardized inputs (folded back onto the raw
    observation), output weights by float64 ridge regression with lambda = 1e-3 x rows."""
    y = np.tanh(ahead[:, AHEAD - 1] / TEACHER_SCALE)
    rng = np.random.default_rng(spec["seed"])
    inputs = spec["inputs"]
    mean = x.mean(axis=0)
    sd = x.std(axis=0)
    sd[sd == 0] = 1.0
    w = rng.standard_normal((OBS, spec["units"])) / np.sqrt(len(inputs))
    b = rng.uniform(-1.0, 1.0, spec["units"])
    w, b = w[:, :units], b[:units]
    mask = np.zeros(OBS)
    mask[inputs] = 1.0
    w = w * mask[:, None] / sd[:, None]
    b = b - mean @ w
    f = np.tanh(x @ w + b)
    f = np.hstack([np.ones((len(f), 1)), f])
    rows = len(x)
    lam = 1e-3 * rows
    a = f.T @ f + lam * np.eye(units + 1)
    a[0, 0] -= lam  # the intercept is not shrunk
    out = np.linalg.solve(a, f.T @ y)
    prediction = f @ out
    corr = float(np.corrcoef(prediction, y)[0, 1])
    return w, b, out[1:], float(out[0]), corr


def entry(data, extra=None):
    row = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
    row.update(extra or {})
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--dump", required=True, help="the directory pick_off_market dump wrote")
    parser.add_argument("--out", default=str(HOUSE), help="the house directory")
    parser.add_argument("--fixtures", help="also write the harness's team files here")
    args = parser.parse_args()
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    manifest_path = out_dir / "manifest.json"
    old = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}

    dump = Path(args.dump)
    dumps = {name: load(dump / name) for name in ("observations.bin", "no_herds.bin")}
    rows = {name: len(x) for name, (x, _) in dumps.items()}
    print(", ".join(f"{name}: {n} rows" for name, n in rows.items()))
    manifest = {"layout": "maker/1", "rows": rows, "makers": {}}
    for name, spec in FIXED.items():
        data = linear(name, spec)
        (out_dir / f"{name}.onnx").write_bytes(data)
        manifest["makers"][name] = entry(data, {"kind": "fixed"})
    readers = {}
    for spec in FITTED:
        x, ahead = dumps[spec["data"]]
        w, b, w2, b2, corr = fit(spec, x, ahead, spec["units"])
        data = fitted_graph(spec["id"], w, b, w2, b2, spec)
        readers[spec["id"]] = spec
        (out_dir / f"{spec['id']}.onnx").write_bytes(data)
        manifest["makers"][spec["id"]] = entry(
            data,
            {"kind": "fitted", "inputs": spec["inputs"], "units": spec["units"],
             "seed": spec["seed"], "data": spec["data"], "fit_corr": round(corr, 4)},
        )
        print(f"{spec['id']}: {len(data)} bytes, prediction against teacher r = {corr:.3f}")
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    total = sum(m["bytes"] for m in manifest["makers"].values())
    print(f"all makers: {total} bytes")

    if args.fixtures:
        fixtures = Path(args.fixtures)
        fixtures.mkdir(parents=True, exist_ok=True)
        spec = readers["flow_reader"]
        x, ahead = dumps[spec["data"]]
        w, b, w2, b2, _ = fit(spec, x, ahead, SMALL_READER_UNITS)
        small = fitted_graph("reader_small", w, b, w2, b2, spec)
        (fixtures / "reader_small.onnx").write_bytes(small)
        # Just over the 64 KiB cap: 490 features.
        big_spec = dict(spec, units=OVER_CAP_UNITS)
        w, b, w2, b2, _ = fit(big_spec, x, ahead, OVER_CAP_UNITS)
        (fixtures / "over_cap.onnx").write_bytes(fitted_graph("over_cap", w, b, w2, b2, spec))
        (fixtures / "not_a_model.txt").write_text("This is a text file, not a model.\n")
        print(f"fixtures: reader_small {len(small)} bytes, over_cap, not_a_model.txt")

    if not old:
        print("no earlier manifest to compare with")
    elif old == manifest:
        print("identical to the earlier manifest")
    else:
        for name, row in manifest["makers"].items():
            was = old.get("makers", {}).get(name)
            if was != row:
                print(f"changed: {name}: {was} -> {row}")
        for key in ("layout", "rows"):
            if old.get(key) != manifest.get(key):
                print(f"changed: {key}: {old.get(key)} -> {manifest.get(key)}")


if __name__ == "__main__":
    main()
