"""Builds the sample Stop Hunt Trader models in this directory.

Needs the `onnx` Python package. Keep the virtual environment outside the repository:

    python3 -m venv /tmp/onnx-venv && /tmp/onnx-venv/bin/pip install onnx
    /tmp/onnx-venv/bin/python crates/botshot-runner/samples/make_samples.py

Every model follows the Trader contract in `crates/botshot-proto/src/policy.rs`: inputs
`observation` [1, 24] and `state` [1, 16], outputs `action` [1, 2] (target, urgency) and
`state_out` [1, 16], all float32, at ONNX operator set 13. Running the script again writes the
same bytes, so a diff of the .onnx files means a model changed.
"""

from pathlib import Path

import onnx
from onnx import TensorProto, helper

OPSET = 13
# The IR version that goes with operator set 13.
IR_VERSION = 7

# Observation indexes, from TRADER_OBSERVATION_LAYOUT (layout version 1).
LAST_RETURN = 1
POSITION = 19
MARGIN_RATIO = 21

STATE_LEN = 16


def scalar(name, value):
    return helper.make_tensor(name, TensorProto.FLOAT, [], [value])


def matrix(name, value):
    """A [1, 1] constant, the shape a single action field has."""
    return helper.make_tensor(name, TensorProto.FLOAT, [1, 1], [value])


def indexes(name, value):
    return helper.make_tensor(name, TensorProto.INT64, [1], [value])


def take(nodes, initializers, source, start, end, out):
    """Appends a Slice of columns start..end of a [1, n] tensor."""
    initializers += [
        indexes(f"{out}_start", start),
        indexes(f"{out}_end", end),
    ]
    nodes.append(
        helper.make_node(
            "Slice", [source, f"{out}_start", f"{out}_end", "columns"], [out]
        )
    )


def model(name, nodes, initializers):
    initializers = [indexes("columns", 1)] + initializers
    graph = helper.make_graph(
        nodes,
        name,
        [
            helper.make_tensor_value_info("observation", TensorProto.FLOAT, [1, 24]),
            helper.make_tensor_value_info("state", TensorProto.FLOAT, [1, STATE_LEN]),
        ],
        [
            helper.make_tensor_value_info("action", TensorProto.FLOAT, [1, 2]),
            helper.make_tensor_value_info("state_out", TensorProto.FLOAT, [1, STATE_LEN]),
        ],
        initializer=initializers,
    )
    built = helper.make_model(
        graph,
        opset_imports=[helper.make_opsetid("", OPSET)],
        ir_version=IR_VERSION,
        producer_name="botshot samples",
    )
    onnx.checker.check_model(built, full_check=True)
    return built


def hold():
    """Targets the position it already holds, passively: it keeps what it starts with."""
    nodes, init = [], [matrix("passive", 0.0)]
    take(nodes, init, "observation", POSITION, POSITION + 1, "position")
    nodes += [
        helper.make_node("Concat", ["position", "passive"], ["action"], axis=1),
        helper.make_node("Identity", ["state"], ["state_out"]),
    ]
    return model("hold", nodes, init)


def deleverage():
    """Holds its position while the margin ratio is at most 0.5, then cuts it in proportion as
    the ratio rises toward 1, flat at 1. The closer to liquidation, the more urgently it cuts."""
    nodes, init = [], [scalar("zero", 0.0), scalar("one", 1.0), scalar("two", 2.0)]
    take(nodes, init, "observation", POSITION, POSITION + 1, "position")
    take(nodes, init, "observation", MARGIN_RATIO, MARGIN_RATIO + 1, "margin")
    nodes += [
        # keep = clip(2 - 2 * margin, 0, 1)
        helper.make_node("Mul", ["margin", "two"], ["twice_margin"]),
        helper.make_node("Sub", ["two", "twice_margin"], ["keep_unclipped"]),
        helper.make_node("Clip", ["keep_unclipped", "zero", "one"], ["keep"]),
        helper.make_node("Mul", ["position", "keep"], ["target"]),
        # urgency = clip(2 * margin - 1, 0, 1)
        helper.make_node("Sub", ["twice_margin", "one"], ["urgency_unclipped"]),
        helper.make_node("Clip", ["urgency_unclipped", "zero", "one"], ["urgency"]),
        helper.make_node("Concat", ["target", "urgency"], ["action"], axis=1),
        helper.make_node("Identity", ["state"], ["state_out"]),
    ]
    return model("deleverage", nodes, init)


def momentum():
    """Leans with recent returns. It keeps an exponential moving average of the last one-step
    return in state[0] (average' = 0.8 * average + 0.2 * return) and targets tanh(10 * average'),
    at normal urgency. The rest of the state passes through unchanged."""
    nodes, init = [], [
        scalar("decay", 0.8),
        scalar("weight", 0.2),
        scalar("lean", 10.0),
        matrix("normal", 0.5),
    ]
    take(nodes, init, "observation", LAST_RETURN, LAST_RETURN + 1, "last_return")
    take(nodes, init, "state", 0, 1, "average")
    take(nodes, init, "state", 1, STATE_LEN, "rest")
    nodes += [
        helper.make_node("Mul", ["average", "decay"], ["kept"]),
        helper.make_node("Mul", ["last_return", "weight"], ["added"]),
        helper.make_node("Add", ["kept", "added"], ["new_average"]),
        helper.make_node("Mul", ["new_average", "lean"], ["leaning"]),
        helper.make_node("Tanh", ["leaning"], ["target"]),
        helper.make_node("Concat", ["target", "normal"], ["action"], axis=1),
        helper.make_node("Concat", ["new_average", "rest"], ["state_out"], axis=1),
    ]
    return model("momentum", nodes, init)


def main():
    here = Path(__file__).resolve().parent
    for build in (hold, deleverage, momentum):
        path = here / f"{build.__name__}.onnx"
        data = build().SerializeToString(deterministic=True)
        path.write_bytes(data)
        print(f"{path.name}: {len(data)} bytes")


if __name__ == "__main__":
    main()
