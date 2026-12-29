"""Audit a current imitation or PPO Policy state_dict on a CPU.

PYTHONPATH=target/release python3 training/check_policy.py --policy new.pt \
    --before old.pt --out target/policy-audit.json
"""
import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
import torch

import football_sim
from football_env import ACTION, MASK, OBS, TEAM, FootballEnv
from train import HEADS, Policy


MATCH = dict(seconds=8, start="kickoff", seed=1, blue="balanced", red="balanced", composure=True)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def load_policy(path):
    # The trainer writes a bare state_dict. Do not unpickle arbitrary models
    # or silently pad/truncate historical heads during validation.
    model = Policy().cpu()
    expected = model.state_dict()
    state = torch.load(path, map_location="cpu", weights_only=True)
    require(isinstance(state, dict) and state.keys() == expected.keys(), "unexpected state_dict keys")
    for key, spec in expected.items():
        t = state[key]
        require(isinstance(t, torch.Tensor) and t.device.type == "cpu" and t.layout == torch.strided
                and t.shape == spec.shape and t.dtype == spec.dtype, f"invalid shape or dtype for {key}")
        require(torch.isfinite(t).all(), f"nonfinite weights in {key}")
    sigma = state["spread"].exp()
    require((sigma > 0).all() and torch.isfinite(sigma).all(), "invalid running deviation")
    model.load_state_dict(state, strict=True)
    return model.eval()


def delta(before, after):
    count, squared, maximum = 0, 0., 0.
    changes = dict(actor=0, critic=0, spread=0)
    old = before.state_dict()
    for name, t in after.state_dict().items():
        d = t.double() - old[name].double()
        changed = torch.count_nonzero(d).item()
        changes[name.split(".")[0]] += changed
        count += changed
        squared += d.square().sum().item()
        maximum = max(maximum, d.abs().max().item())
    return dict(changed_parameters=count, by_module=changes, l2=squared ** .5, max_abs=maximum)


def infer(model, obs, mask):
    x = torch.from_numpy(obs.copy()).reshape(TEAM, OBS)
    legal = torch.from_numpy(mask.copy()).reshape(TEAM, MASK)
    require(torch.isfinite(x).all() and ((legal == 1) | (legal == 0)).all(), "invalid observation/mask")
    heads = model.heads(x, legal)
    values = model.critic(x)
    require(all(torch.isfinite(h).all() for h in [*heads, values]), "nonfinite inference")
    orders = model.sample(heads, calm=True)
    require(orders.shape == (TEAM, ACTION), "wrong order shape")
    for k, allowed in enumerate(legal.split(HEADS[2:], -1), start=3):
        chosen = orders[:, k:k + 1].long()
        require((allowed.gather(1, chosen) == 1).all(), f"illegal masked order at column {k}")
    return orders.numpy(), torch.cat([*heads, values], -1).numpy()


def episode(model):
    env = FootballEnv(1, threads=1, **MATCH)
    obs, mask = env.reset()
    trace = hashlib.sha256()
    timeline = []
    for _ in range(60 * MATCH["seconds"]):
        orders, predictions = infer(model, obs, mask)
        timeline.append((obs.tobytes(), mask.tobytes(), orders.tobytes()))
        obs, mask, reward, done, info = env.step(orders[None, None])
        for a in (predictions, orders, obs, mask, reward, done, info["signals"], info["score"]):
            require(np.isfinite(a).all(), "nonfinite episode output")
            trace.update(a.tobytes())
        if done[0]:
            break
    else:
        raise ValueError("episode failed to terminate")

    index = 0

    def act(o, m):
        nonlocal index
        require(index < len(timeline), "extra replay decision")
        orders, _ = infer(model, np.frombuffer(o, np.float32), np.frombuffer(m, np.float32))
        actual = orders.tobytes()
        require(timeline[index] == (o, m, actual), f"replay divergence at decision {index}")
        index += 1
        return actual

    text = football_sim.record(act, **MATCH)
    replay = json.loads(text)
    score = info["score"][0].tolist()
    frames = replay["frames"]
    require(index == len(timeline) and index > 0, "incomplete replay")
    require(replay["options"]["composure"] and replay["outcome"]["score"] == score,
            "replay mode or score mismatch")
    require(len(frames) >= MATCH["seconds"] * 30 + 1
            and all(len(f["players"]) == 2 * TEAM for f in frames), "incomplete frames")
    for field, data, shape in (
        ("ball", [f["ball"] for f in frames], (len(frames), 3)),
        ("players", [[p["points"] for p in f["players"]] for f in frames],
         (len(frames), 2 * TEAM, 7, 3)),
    ):
        positions = np.asarray(data, dtype=np.float64)
        require(positions.shape == shape and np.isfinite(positions).all(),
                f"invalid replay positions for {field}")
    return dict(decisions=index, checked_orders=index * TEAM, score=score, frames=len(frames),
                episode_sha256=trace.hexdigest(), replay_sha256=hashlib.sha256(text.encode()).hexdigest())


@torch.inference_mode()
def audit(policy, before=None):
    model = load_policy(policy)
    weights = hashlib.sha256()
    for key, value in model.state_dict().items():
        weights.update(key.encode())
        weights.update(value.numpy().tobytes())
    report = dict(device="cpu", match=MATCH, parameters=sum(t.numel() for t in model.parameters()),
                  weights_sha256=weights.hexdigest(), obs=OBS, mask=MASK, action=ACTION)
    if before is not None:
        report["delta"] = delta(load_policy(before), model)
        require(report["delta"]["changed_parameters"] > 0, "unchanged checkpoint")
        require(report["delta"]["by_module"]["actor"] > 0, "actor did not change")
    first = episode(model)
    reloaded = load_policy(policy)
    require(delta(model, reloaded)["changed_parameters"] == 0, "weights changed during reload")
    require(first == episode(reloaded), "non-reproducible inference or replay")
    return dict(report, **first, reload_identical=True, ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--policy", type=Path, required=True)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    for source in (args.policy, args.before):
        if source and (source.resolve() == args.out.resolve()
                       or source.exists() and args.out.exists() and source.samefile(args.out)):
            parser.error("output would overwrite a checkpoint")
    torch.set_num_threads(1)
    try:
        report = audit(args.policy, args.before)
    except Exception as exc:
        report = dict(ok=False, error=f"{type(exc).__name__}: {exc}")
    report.update(policy=str(args.policy), before=str(args.before) if args.before else None)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print("Policy audit", "OK" if report["ok"] else report["error"], args.out)
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
