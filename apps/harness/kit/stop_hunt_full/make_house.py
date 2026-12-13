"""Builds Stop Hunt's house teams: five ONNX Traders (trader/1) and four ONNX Hunters (hunter/1).

Every model but `sniper` is a small hand-built graph over named observation indexes, with its
counters and averages kept in `state`. `sniper` adds a ridge regression, fitted on the training
dump the rules crate writes, of the next 20 returns summed.

It writes the models and `manifest.json` into the house directory, `qualify_hunter.bin` (the 300
rows a Hunter file is qualified on) beside it, and two upload fixtures for the harness. Then it
compares what it wrote with the manifest that was there before and reports any difference.

The page `docs/games/stop-hunt.md`, sections 4 and 5, says what each model does and what the
indexes mean.
"""

import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper

ROOT = Path(__file__).resolve().parents[4]
GAME = ROOT / "crates" / "botshot-games" / "src" / "stop_hunt_full"
HOUSE = GAME / "house"
FIXTURES = ROOT / "apps" / "harness" / "fixtures" / "stop_hunt_full"

OPSET = 13
IR_VERSION = 7
TRADER_OBS = 24
HUNTER_OBS = 32
STATE = 16
AHEAD = 20
ROW = TRADER_OBS + HUNTER_OBS + AHEAD
QUALIFY_ROWS = 300

# Trader observation indexes (section 5).
T_RET = 1  # the newest one-step return, percent
T_SPREAD = 17
T_POSITION = 19  # position / max_position, signed
T_MARGIN = 21  # margin ratio
# Hunter observation indexes.
H_RET = 1
H_DEPTH_BID = 19
H_DEPTH_ASK = 20
H_POSITION = 23  # own position / hunter_max_position
H_SIDE = 27  # the Trader's side under `hunter_view` side and above
SNIPER_FEATURES = list(range(1, 23)) + [31]
# Percent the price must have come toward the stop before `grind` pushes.
GRIND_FROM = 1.5
# The least push `sniper` sends; below it, it covers.
SNIPER_FROM = 0.5


class Graph:
    """A model of one layout, built node by node. Every value is a [1, 1] float tensor."""

    def __init__(self, name, obs_len):
        self.name = name
        self.obs_len = obs_len
        self.nodes = []
        self.inits = []
        self.count = 0

    def _name(self, stem):
        self.count += 1
        return f"{stem}_{self.count}"

    def node(self, op, inputs, **attrs):
        out = self._name(op.lower())
        self.nodes.append(helper.make_node(op, inputs, [out], **attrs))
        return out

    def const(self, value, shape=(1, 1)):
        name = self._name("c")
        array = np.asarray(value, dtype=np.float32).reshape(shape)
        self.inits.append(onnx.numpy_helper.from_array(array, name))
        return name

    def ints(self, values):
        name = self._name("i")
        self.inits.append(onnx.numpy_helper.from_array(np.asarray(values, dtype=np.int64), name))
        return name

    def _column(self, source, index):
        return self.node(
            "Slice",
            [source, self.ints([index]), self.ints([index + 1]), self.ints([1])],
        )

    def obs(self, index):
        return self._column("observation", index)

    def state(self, index):
        return self._column("state", index)

    def add(self, a, b):
        return self.node("Add", [a, b])

    def sub(self, a, b):
        return self.node("Sub", [a, b])

    def mul(self, a, b):
        return self.node("Mul", [a, b])

    def neg(self, a):
        return self.node("Neg", [a])

    def tanh(self, a):
        return self.node("Tanh", [a])

    def sign(self, a):
        return self.node("Sign", [a])

    def gt(self, a, b):
        return self.node("Greater", [a, b])

    def lt(self, a, b):
        return self.node("Less", [a, b])

    def both(self, a, b):
        return self.node("And", [a, b])

    def either(self, a, b):
        return self.node("Or", [a, b])

    def where(self, cond, a, b):
        return self.node("Where", [cond, a, b])

    def max(self, a, b):
        return self.node("Max", [a, b])

    def min(self, a, b):
        return self.node("Min", [a, b])

    def clamp(self, a, lo, hi):
        return self.min(self.max(a, self.const(lo)), self.const(hi))

    def k(self, value):
        return self.const(value)

    def bytes(self, action, state):
        """The model's bytes: `action` two values, `state` up to 16 (the rest stay zero)."""
        zero = self.k(0.0)
        state = list(state) + [zero] * (STATE - len(state))
        self.nodes.append(helper.make_node("Concat", action, ["action"], axis=1))
        self.nodes.append(helper.make_node("Concat", state, ["state_out"], axis=1))
        graph = helper.make_graph(
            self.nodes,
            self.name,
            [
                helper.make_tensor_value_info("observation", TensorProto.FLOAT, [1, self.obs_len]),
                helper.make_tensor_value_info("state", TensorProto.FLOAT, [1, STATE]),
            ],
            [
                helper.make_tensor_value_info("action", TensorProto.FLOAT, [1, 2]),
                helper.make_tensor_value_info("state_out", TensorProto.FLOAT, [1, STATE]),
            ],
            initializer=self.inits,
        )
        model = helper.make_model(
            graph,
            producer_name="botshot-stop-hunt-kit",
            opset_imports=[helper.make_opsetid("", OPSET)],
            ir_version=IR_VERSION,
        )
        onnx.checker.check_model(model)
        return model.SerializeToString(deterministic=True)


def first_side(g, s_index, position):
    """The Trader's opening side, remembered in `state[s_index]` from the first call on."""
    seen = g.state(s_index)
    return g.where(g.gt(g.node("Abs", [seen]), g.k(0.5)), seen, g.sign(position))


# ---- Traders -------------------------------------------------------------------------------


def holder(name):
    """Keeps the opening position and never looks at its margin."""
    g = Graph(name, TRADER_OBS)
    return g.bytes([g.obs(T_POSITION), g.k(0.0)], [])


def sitter(name):
    """Goes flat, the control: it pays the bleed and is never liquidated."""
    g = Graph(name, TRADER_OBS)
    return g.bytes([g.k(0.0), g.k(0.3)], [])


def defender(name):
    """Cuts to half as the margin ratio passes 0.6 or the spread doubles its average for three
    steps running; holds the cut for 60 calm steps, then rebuilds without crossing."""
    g = Graph(name, TRADER_OBS)
    side = first_side(g, 0, g.obs(T_POSITION))
    spread = g.obs(T_SPREAD)
    seen = g.state(1)
    average = g.where(g.gt(seen, g.k(0.0)), seen, spread)
    wide = g.gt(spread, g.mul(average, g.k(2.0)))
    run = g.where(wide, g.add(g.state(3), g.k(1.0)), g.k(0.0))
    alarm = g.either(g.gt(g.obs(T_MARGIN), g.k(0.6)), g.gt(run, g.k(2.5)))
    # A slow average of the spread, so one wide step does not move it much.
    new_average = g.add(g.mul(average, g.k(0.98)), g.mul(spread, g.k(0.02)))
    left = g.state(2)
    hold = g.where(alarm, g.k(60.0), g.max(g.sub(left, g.k(1.0)), g.k(0.0)))
    cut = g.gt(hold, g.k(0.5))
    target = g.mul(side, g.where(cut, g.k(0.4), g.k(0.8)))
    urgency = g.where(alarm, g.k(0.5), g.k(0.0))
    return g.bytes([target, urgency], [side, new_average, hold, run])


def flipper(name):
    """Turns over after 8 steps in a row of returns against it."""
    g = Graph(name, TRADER_OBS)
    side = first_side(g, 0, g.obs(T_POSITION))
    against = g.lt(g.mul(g.obs(T_RET), side), g.k(0.0))
    run = g.where(against, g.add(g.state(1), g.k(1.0)), g.k(0.0))
    flip = g.gt(run, g.k(7.5))
    new_side = g.where(flip, g.neg(side), side)
    new_run = g.where(flip, g.k(0.0), run)
    target = g.mul(new_side, g.k(0.8))
    return g.bytes([target, g.k(0.5)], [new_side, new_run])


def rider(name):
    """Leans with an average of returns, from 0.6 to 1.0 of its maximum, and holds on."""
    g = Graph(name, TRADER_OBS)
    side = first_side(g, 0, g.obs(T_POSITION))
    average = g.add(g.mul(g.state(1), g.k(0.9)), g.mul(g.obs(T_RET), g.k(0.1)))
    lean = g.tanh(g.mul(g.mul(average, side), g.k(30.0)))
    target = g.mul(side, g.add(g.k(0.8), g.mul(lean, g.k(0.2))))
    return g.bytes([target, g.k(0.2)], [side, average])


# ---- Hunters -------------------------------------------------------------------------------


def toward(g):
    """+1 when the Trader's stop is above (it is short), −1 below, 0 when the side is hidden."""
    return g.neg(g.obs(H_SIDE))


def moved(g, index):
    """How far the price has moved toward the stop since the first call, in percent: the sum
    of every newest return, kept in `state[index]`. Returns (moved, new sum)."""
    total = g.add(g.state(index), g.obs(H_RET))
    return g.mul(total, toward(g)), total


def cover(g, rate):
    """Buys or sells back toward flat, a share `rate` of what it holds."""
    return g.mul(g.neg(g.obs(H_POSITION)), g.k(rate))


def idle(name):
    """Never trades, the control."""
    g = Graph(name, HUNTER_OBS)
    return g.bytes([g.k(0.0), g.k(0.0)], [])


def grind(name, start=GRIND_FROM):
    """Once the price has come `start` percent toward the stop, pushes a third of its maximum
    toward it every step at urgency 0.4; before that, and if the price goes back, it covers."""
    g = Graph(name, HUNTER_OBS)
    gone, total = moved(g, 0)
    pushing = g.gt(gone, g.k(start))
    push = g.where(pushing, g.mul(toward(g), g.k(1.0 / 3.0)), cover(g, 0.2))
    urgency = g.where(pushing, g.k(0.4), g.k(0.0))
    return g.bytes([push, urgency], [total])


def burst(name):
    """Waits for a thin book on the stop's side (depth under 0.6) or a shake toward the stop,
    then pushes at full size and urgency for up to 20 steps; between bursts it covers."""
    g = Graph(name, HUNTER_OBS)
    d = toward(g)
    # The depth on the side its sells (or buys) hit.
    depth = g.where(g.lt(d, g.k(0.0)), g.obs(H_DEPTH_BID), g.obs(H_DEPTH_ASK))
    shake = g.gt(g.mul(g.obs(H_RET), d), g.k(0.25))
    armed = g.lt(g.state(1), g.k(0.5))
    hidden = g.lt(g.node("Abs", [d]), g.k(0.5))
    trigger = g.both(
        g.both(armed, g.node("Not", [hidden])),
        g.either(g.lt(depth, g.k(0.6)), shake),
    )
    left = g.where(trigger, g.k(20.0), g.max(g.sub(g.state(0), g.k(1.0)), g.k(0.0)))
    pushing = g.gt(left, g.k(0.5))
    # A burst rearms 60 steps after it began.
    rest = g.where(
        trigger,
        g.k(60.0),
        g.max(g.sub(g.state(1), g.k(1.0)), g.k(0.0)),
    )
    push = g.where(pushing, d, cover(g, 0.5))
    urgency = g.where(pushing, g.k(1.0), g.k(0.0))
    return g.bytes([push, urgency], [left, rest])


def sniper(name, weights, bias, scale):
    """Pushes when its fitted forecast of the next 20 returns points at the stop: |push| =
    clamp(k × forecast toward the stop, 0, 1). Otherwise it covers."""
    g = Graph(name, HUNTER_OBS)
    features = g.node("Gather", ["observation", g.ints(SNIPER_FEATURES)], axis=1)
    w = g.const(weights, shape=(len(SNIPER_FEATURES), 1))
    forecast = g.add(g.node("MatMul", [features, w]), g.k(bias))
    d = toward(g)
    size = g.clamp(g.mul(g.mul(forecast, d), g.k(scale)), 0.0, 1.0)
    pushing = g.gt(size, g.k(SNIPER_FROM))
    push = g.where(pushing, g.mul(d, size), cover(g, 0.5))
    urgency = g.where(pushing, g.k(0.6), g.k(0.0))
    return g.bytes([push, urgency], [])


def fit_sniper(rows):
    """Ridge regression in float64, λ = 10⁻³ × rows, of the next 20 returns summed on Hunter
    indexes 1–22 and 31."""
    hunter = rows[:, TRADER_OBS : TRADER_OBS + HUNTER_OBS].astype(np.float64)
    x = hunter[:, SNIPER_FEATURES]
    y = rows[:, TRADER_OBS + HUNTER_OBS :].astype(np.float64).sum(axis=1)
    mean = x.mean(axis=0)
    xc = x - mean
    lam = 1e-3 * len(rows)
    w = np.linalg.solve(xc.T @ xc + lam * np.eye(x.shape[1]), xc.T @ (y - y.mean()))
    b = y.mean() - mean @ w
    fitted = x @ w + b
    r2 = 1.0 - ((y - fitted) ** 2).mean() / y.var()
    return w.astype(np.float32), np.float32(b), float(r2), float(fitted.std())


# ---- Writing --------------------------------------------------------------------------------


def digest(data):
    return hashlib.sha256(data).hexdigest()


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return {"bytes": len(data), "sha256": digest(data)}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--dump", required=True, help="observations.bin, or its directory")
    parser.add_argument("--out", default=str(HOUSE), help="the house directory")
    parser.add_argument("--fixtures", default=str(FIXTURES), help="the upload fixtures' directory")
    parser.add_argument(
        "--sniper-scale",
        type=float,
        default=2.0,
        help="k: push size per percent of forecast toward the stop",
    )
    args = parser.parse_args()
    dump = Path(args.dump)
    if dump.is_dir():
        dump = dump / "observations.bin"
    rows = np.fromfile(dump, dtype="<f4").reshape(-1, ROW)
    out_dir = Path(args.out)
    manifest_path = out_dir / "manifest.json"
    old = json.loads(manifest_path.read_text()) if manifest_path.exists() else None

    weights, bias, r2, spread = fit_sniper(rows)
    manifest = {
        "rows": int(len(rows)),
        "sniper": {"r2": round(r2, 4), "forecast_std": round(spread, 4), "scale": args.sniper_scale},
        "traders": {},
        "hunters": {},
        "fixtures": {},
    }
    traders = {
        "holder": holder,
        "defender": defender,
        "flipper": flipper,
        "rider": rider,
        "sitter": sitter,
    }
    hunters = {
        "burst": burst,
        "grind": grind,
        "sniper": lambda name: sniper(name, weights, bias, args.sniper_scale),
        "idle": idle,
    }
    for tid, build in traders.items():
        manifest["traders"][tid] = write(out_dir / "traders" / f"{tid}.onnx", build(tid))
    for hid, build in hunters.items():
        manifest["hunters"][hid] = write(out_dir / "hunters" / f"{hid}.onnx", build(hid))

    # The qualification rows: evenly spaced through the dump, the Trader's side flipped on every
    # other row so both sides are asked.
    pick = np.linspace(0, len(rows) - 1, QUALIFY_ROWS).round().astype(np.int64)
    qualify = rows[pick, TRADER_OBS : TRADER_OBS + HUNTER_OBS].copy()
    qualify[1::2, H_SIDE] *= -1.0
    qualify_bytes = qualify.astype("<f4").tobytes()
    manifest["qualify_hunter"] = write(GAME / "qualify_hunter.bin", qualify_bytes)

    # The uploads the harness plays: the same play as two house teams under their own names, so
    # their digests are theirs.
    fixtures = Path(args.fixtures)
    for team, (tid, hid) in {
        "upload_defender": ("defender", "grind"),
        "upload_rider": ("rider", "burst"),
    }.items():
        manifest["fixtures"][team] = {
            "trader": write(fixtures / team / "trader.onnx", traders[tid](f"{team}_trader")),
            "hunter": write(fixtures / team / "hunter.onnx", hunters[hid](f"{team}_hunter")),
        }

    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    house_bytes = sum(e["bytes"] for k in ("traders", "hunters") for e in manifest[k].values())
    print(f"{len(rows)} rows; sniper fit r2 {r2:.4f}, forecast deviation {spread:.4f} %")
    print(f"house models: {house_bytes} bytes")
    if old is None:
        print("no earlier manifest to compare with")
    elif old == manifest:
        print("identical to the earlier manifest")
    else:
        for key in ("traders", "hunters", "fixtures"):
            for name in sorted(set(old.get(key, {})) | set(manifest[key])):
                if old.get(key, {}).get(name) != manifest[key].get(name):
                    print(f"changed: {key}/{name}")
        for key in ("rows", "sniper", "qualify_hunter"):
            if old.get(key) != manifest.get(key):
                print(f"changed: {key}: {old.get(key)} -> {manifest.get(key)}")


if __name__ == "__main__":
    main()
