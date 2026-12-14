"""The kit against the game: run twice, chef.py writes the same bytes, and its tasting agrees
with the Rust tasting to the credit on a dumped validation stream.

    SI_MARKET=target/release/examples/secret_ingredient_market \
    OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1 "$VENV/bin/python" \
        -m unittest apps/harness/kit/secret_ingredient/test_chef.py

SI_MARKET is the example `secret_ingredient_market`, built in release.
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
CHEF = os.path.join(HERE, "chef.py")


def run(*args):
    out = subprocess.run(args, check=True, capture_output=True, text=True)
    return out.stdout


class Chef(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.market = os.environ.get("SI_MARKET")
        if not cls.market:
            raise unittest.SkipTest("set SI_MARKET to the secret_ingredient_market example")
        cls.dir = tempfile.TemporaryDirectory()
        run(cls.market, "dump", "--seed", "7", "--preset", "quick_test", "--hidden",
            "--out", cls.dir.name)

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

    def path(self, name):
        return os.path.join(self.dir.name, name)

    def train(self, recipe, budget, out, *extra):
        run(sys.executable, CHEF, "train", "--data", self.path("si-dataset.csv"),
            "--recipe", recipe, "--budget", str(budget), "--out", out, *extra)
        with open(out, "rb") as f:
            return f.read()

    def test_the_same_inputs_give_the_same_bytes(self):
        for recipe, budget, extra in [("linear", 0, []), ("rff", 64, []), ("select", 48, []),
                                      ("linear", 0, ["--weight-tail", "120:5"])]:
            a = self.train(recipe, budget, self.path(f"{recipe}-a.onnx"), *extra)
            b = self.train(recipe, budget, self.path(f"{recipe}-b.onnx"), *extra)
            self.assertEqual(a, b, recipe)
        # A pit stop's retrain: the dataset, then a correction fitted on a service tape.
        tape = ["--tape", self.path("si-service-tape.csv"), "--weight-tail", "100:10"]
        a = self.train("rff", 64, self.path("refit-a.onnx"), *tape)
        b = self.train("rff", 64, self.path("refit-b.onnx"), *tape)
        self.assertEqual(a, b, "rff --tape")
        self.assertNotEqual(a, self.train("rff", 64, self.path("plain.onnx")), "the tape counts")

    def test_the_tasting_agrees_with_the_game(self):
        for recipe, budget in [("linear", 0), ("rff", 64), ("select", 48)]:
            model = self.path(f"{recipe}-taste.onnx")
            self.train(recipe, budget, model)
            data = self.path("si-validation.csv")
            ours = json.loads(run(sys.executable, CHEF, "taste", "--model", model, "--data", data))
            game = json.loads(run(self.market, "taste", "--model", model, "--data", data))
            self.assertEqual(len(ours["slices"]), len(game["slices"]))
            for a, b in zip(ours["slices"], game["slices"]):
                self.assertEqual(a["episode"], b["episode"])
                self.assertLess(abs(a["profit"] - b["profit"]), 1.0, (recipe, a, b))
            self.assertLess(abs(ours["val"] - game["val"]), 1.0, recipe)


if __name__ == "__main__":
    unittest.main()
