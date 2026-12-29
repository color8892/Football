"""Export the option scorer, verify ORT on live decisions and record four drills."""
import argparse
import json
from pathlib import Path
import tempfile

import numpy as np
import torch

from cross_bundle import GRID
from cross_learner import Selector
from cross_options import Approach, releases, FEATURES
from evaluate_headers import LEVELS
from football_env import OBS, MASK, TEAM, football_sim
from policy_replay import measure


def export(checkpoint, out):
    import onnx
    import onnxruntime as ort

    model = Selector([checkpoint])
    if not np.array_equal(model.choices[:, :4].numpy(), GRID):
        raise ValueError("incompatible grid")
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        temp = Path(tmp)
        path = temp / "cross.onnx"
        torch.onnx.export(model, torch.zeros(1, FEATURES), str(path),
                          input_names=["release"], output_names=["probabilities"],
                          dynamic_axes={"release": {0: "batch"}, "probabilities": {0: "batch"}},
                          opset_version=17, dynamo=False)
        onnx.checker.check_model(str(path))
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = 1
        ort_model = ort.InferenceSession(str(path), opts, providers=["CPUExecutionProvider"])
        report = dict(max_error=0., decisions=0, drills={})

        @torch.inference_mode()
        def choose(x):
            expected = model(torch.from_numpy(x)).numpy()
            actual, = ort_model.run(None, {"release": x})
            np.testing.assert_allclose(actual, expected, rtol=1e-5, atol=1e-6)
            np.testing.assert_array_equal(actual.argmax(1), expected.argmax(1))
            report["max_error"] = max(report["max_error"], float(abs(actual - expected).max()))
            report["decisions"] += len(x)
            return actual.argmax(1)

        contexts = []

        def act(o, m):
            obs = np.frombuffer(o, np.float32).reshape(1, 1, TEAM, OBS)
            mask = np.frombuffer(m, np.float32).reshape(1, 1, TEAM, MASK)
            if releases(obs)[0]:
                x, choice = ctrl.begin(obs, np.array([0]), choose)
                contexts.append(x)
                decisions.append(dict(player=int(ctrl.player[0]), option=int(choice[0])))
            return ctrl.orders(obs, mask).tobytes()

        for level in LEVELS:
            ctrl = Approach(1, GRID)
            decisions = []
            text = football_sim.record(act, seconds=20, start=level, blue="balanced",
                                       red="balanced", seed=7300000, composure=True)
            game = json.loads(text)
            kpi = measure(game, range(1, TEAM))
            if kpi["drill_starts"] != len(decisions):
                raise ValueError("replay is missing a release")
            report["drills"][level] = dict(choices=decisions, kpi=kpi)
            prefix = json.dumps(dict(title=f"A187 / {level}", start=level))
            (temp / (level + ".json")).write_text(prefix[:-1] + "," + text[1:])
        choose(np.concatenate(contexts))
        report["releases"] = len(contexts)
        (temp / "parity.json").write_text(json.dumps(report, indent=2, allow_nan=False))
        for file in temp.iterdir():
            file.replace(out / file.name)
    print(report["releases"], "releases, max error", report["max_error"])


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("model", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    torch.set_num_threads(1)
    export(args.model, args.out)
