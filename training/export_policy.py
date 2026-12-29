"""Export a deterministic football policy to ONNX and verify it on live pitches.

PYTHONPATH=target/release python3 training/export_policy.py --policy target/policy.pt \
    --out target/policy.onnx --only 9

Each float32 batch item is one team. Flatten the match and side dimensions of
FootballEnv before inference, and restore them before passing actions to step().
Export needs onnx. Verification also needs onnxruntime.
"""
import argparse
from pathlib import Path
import tempfile
from types import SimpleNamespace

import numpy as np
import torch

from football_env import ACTION, BUILT_IN, MASK, OBS, TEAM, FootballEnv
from train import Policy, decide


class Orders(torch.nn.Module):
    """Keep the same legal choices as train.decide(calm=True)."""

    def __init__(self, policy, built_in):
        super().__init__()
        self.policy = policy
        self.register_buffer("override", torch.tensor([i in built_in for i in range(TEAM)])[:, None])
        self.register_buffer("fallback", torch.from_numpy(BUILT_IN))

    def forward(self, obs, mask):
        actions = self.policy.sample(self.policy.heads(obs, mask), calm=True)
        return torch.where(self.override, self.fallback, actions)


@torch.no_grad()
def verify(path, policy, built_in):
    """Feed ORT orders back to Rust. Compare both backends on identical states."""
    import onnxruntime as ort

    options = ort.SessionOptions()
    options.intra_op_num_threads = 1
    session = ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])
    args = SimpleNamespace(built_in=built_in)
    teams, error = 0, 0.0
    for count, start, both in [(1, "open", False), (2, "header-1,corner", True)]:
        env = FootballEnv(count, start=start, both=both, composure=True, threads=1)
        obs, mask = env.reset()
        for _ in range(8):
            inputs = {"obs": obs.reshape(-1, TEAM, OBS), "mask": mask.reshape(-1, TEAM, MASK)}
            actions, = session.run(["actions"], inputs)
            expected = decide(args, policy, torch.tensor(obs), torch.tensor(mask),
                              calm=True).numpy().reshape(-1, TEAM, ACTION)
            if actions.dtype != np.float32 or actions.shape != expected.shape:
                raise ValueError(f"unexpected ONNX actions {actions.dtype} {actions.shape}")
            if not np.isfinite(actions).all() or not np.isfinite(expected).all():
                raise FloatingPointError("non-finite orders during parity check")
            np.testing.assert_array_equal(actions[..., 2:], expected[..., 2:])
            np.testing.assert_allclose(actions[..., :2], expected[..., :2], atol=1e-5, rtol=1e-5)
            error = max(error, float(np.abs(actions - expected).max()))
            teams += len(actions)
            obs, mask, *_ = env.step(actions.reshape(count, env.sides, TEAM, ACTION))
    return teams, error


@torch.no_grad()
def export(policy, out, built_in, check=True):
    import onnx

    model = Orders(policy, built_in).eval()
    sample = (torch.zeros(1, TEAM, OBS), torch.ones(1, TEAM, MASK))
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    # Publish only a complete, checked graph. Preserve an earlier export on failure.
    with tempfile.TemporaryDirectory(dir=out.parent) as folder:
        path = Path(folder) / "policy.onnx"
        torch.onnx.export(model, sample, str(path), opset_version=17, dynamo=False,
                          input_names=["obs", "mask"], output_names=["actions"],
                          dynamic_axes={name: {0: "batch"} for name in ("obs", "mask", "actions")})
        onnx.checker.check_model(str(path))
        result = verify(path, policy, built_in) if check else None
        path.replace(out)
        return result


def players(text):
    ids = [int(x) for x in text.split(",")] if text else []
    if len(set(ids)) != len(ids) or any(i not in range(TEAM) for i in ids):
        raise argparse.ArgumentTypeError(f"expected distinct players 0 through {TEAM - 1}")
    return ids


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--policy", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--only", type=players, help="policy players, e.g. 9 or 7,9")
    group.add_argument("--built-in", type=players, default=[0],
                       help="players left to tactics (default 0, empty for none)")
    parser.add_argument("--reflex", action="store_true", help="leave jump timing to the body")
    parser.add_argument("--skip-verify", action="store_true", help="omit the ONNX Runtime check")
    args = parser.parse_args(argv)
    if args.policy.resolve() == args.out.resolve():
        parser.error("output would overwrite the checkpoint")
    built_in = args.built_in
    if args.only is not None:
        built_in = [i for i in range(TEAM) if i not in args.only]
    if len(built_in) == TEAM:
        parser.error("select at least one policy player")
    torch.set_num_threads(1)
    policy = Policy()
    policy.restore(args.policy, "cpu")
    policy.reflex = args.reflex
    try:
        result = export(policy, args.out, built_in, check=not args.skip_verify)
    except ModuleNotFoundError as exc:
        parser.error(f"missing optional package {exc.name}. Export needs onnx and verification needs onnxruntime")
    if result:
        teams, error = result
        print(f"ORT CPU parity on {teams} teams, exact discrete orders, max run error {error:.3g}")
    print(f"wrote {args.out} (built-in players {built_in}, reflex={policy.reflex})")


if __name__ == "__main__":
    main()
