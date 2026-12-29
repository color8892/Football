"""Offline contextual bandit. Portable NumPy training data, no native simulator on GPU."""
import hashlib
import json
from pathlib import Path
from time import perf_counter
import zipfile

import numpy as np
import torch
from torch import nn
from torch.nn import functional as F


def network():
    # 15 context features, 4 candidate parameters and a separate reflex flag.
    return nn.Sequential(nn.Linear(20, 96), nn.SiLU(), nn.Linear(96, 96), nn.SiLU(),
                         nn.Linear(96, 48), nn.SiLU(), nn.Linear(48, 1))


def validate(data, options):
    if (data.ndim != 2 or data.shape[1] != 18 or len(data) < 1 or
            options.ndim != 2 or options.shape[1] != 4 or len(options) < 1 or
            not np.isfinite(data).all() or not np.isfinite(options).all() or
            not np.isin(data[:, 15], np.arange(len(options))).all() or
            not np.isin(data[:, 16], [0, 1]).all() or
            not np.isin(data[:, 17], [1, 2, 3, 4]).all()):
        raise ValueError("invalid samples or options")


def train(source, out, device, seeds=(187, 188, 189), steps=1200, batch=512):
    started = perf_counter()
    with np.load(source, allow_pickle=False) as archive:
        data, options = archive["data"], archive["options"]
    validate(data, options)
    if len(set(seeds)) != len(seeds) or not seeds or min(steps, batch) < 1:
        raise ValueError("invalid training plan")
    out.mkdir(parents=True, exist_ok=False)
    x = torch.tensor(data, dtype=torch.float32, device=device)
    choices = torch.tensor(options, dtype=torch.float32, device=device)
    choices = torch.cat((choices, (choices[:, 2:3] == 0).float()), 1)
    raw = torch.cat((x[:, :15], choices[x[:, 15].long()]), 1)
    # Never use the outcome, trial id or level as an inference feature.
    mean = raw.mean(0)
    std = raw.std(0, unbiased=False).clamp_min(.04)
    features = (raw - mean) / std
    targets = x[:, 16]
    report = dict(device=device, torch=str(torch.__version__), rows=len(data), updates=steps,
                  gpu=torch.cuda.get_device_name() if device == "cuda" else None, batch=batch,
                  sha256=hashlib.sha256(source.read_bytes()).hexdigest(), runs=[])
    for seed in seeds:
        torch.manual_seed(seed)
        model = network().to(device)
        opt = torch.optim.AdamW(model.parameters(), lr=.003)
        scheduler = torch.optim.lr_scheduler.CosineAnnealingLR(opt, steps, eta_min=.00015)
        begin = perf_counter()
        losses = []
        for step in range(steps):
            idx = torch.randint(len(features), (batch,), device=device)
            logits = model(features[idx]).squeeze(-1)
            loss = F.binary_cross_entropy_with_logits(logits, targets[idx])
            opt.zero_grad(set_to_none=True)
            loss.backward()
            nn.utils.clip_grad_norm_(model.parameters(), 1.)
            opt.step()
            scheduler.step()
            if step == 0 or (step + 1) % 200 == 0 or step == steps - 1:
                losses.append(float(loss.detach()))
                if not np.isfinite(losses[-1]):
                    raise ValueError("nonfinite training loss")
        elapsed = perf_counter() - begin
        state = dict(weights={k: v.detach().cpu() for k, v in model.state_dict().items()},
                     mean=mean.cpu(), std=std.cpu(), choices=choices.cpu())
        if not all(torch.isfinite(t).all() for t in state["weights"].values()):
            raise ValueError("nonfinite weights")
        path = out / f"model-{seed}.pt"
        torch.save(state, path)
        run = dict(seed=seed, seconds=elapsed, losses=losses, file=path.name,
                   sha256=hashlib.sha256(path.read_bytes()).hexdigest())
        report["runs"].append(run)
        print(seed, "loss", losses[0], losses[-1], "seconds", elapsed, flush=True)
    report["seconds"] = perf_counter() - started
    (out / "fit.json").write_text(json.dumps(report, indent=2, allow_nan=False))
    with zipfile.ZipFile(out / "models.zip", "x", zipfile.ZIP_DEFLATED) as z:
        for name in ["fit.json", *(r["file"] for r in report["runs"])]:
            z.write(out / name, name)
    return report


class Selector(nn.Module):
    """Expected header goal probability for each legal approach at release."""
    def __init__(self, paths):
        super().__init__()
        if not paths:
            raise ValueError("no models")
        self.models = nn.ModuleList()
        for path in paths:
            state = torch.load(path, weights_only=True, map_location="cpu")
            model = network()
            model.load_state_dict(state["weights"])
            if not all(torch.isfinite(p).all() for p in model.parameters()):
                raise ValueError("invalid model")
            for name, shape in (("mean", (20,)), ("std", (20,)), ("choices", (96, 5))):
                t = state[name]
                if (t.shape != shape or t.dtype != torch.float32 or not torch.isfinite(t).all()
                        or (name == "std" and not (t > 0).all())):
                    raise ValueError("invalid normalization or choices")
                if not self.models:
                    self.register_buffer(name, t)
                elif not torch.equal(getattr(self, name), t):
                    raise ValueError("mismatched model configurations")
            self.models.append(model)
        self.eval()

    def forward(self, x):
        state = x[:, None, :].expand(-1, self.choices.size(0), -1)
        choices = self.choices[None].expand(x.size(0), -1, -1)
        inputs = (torch.cat((state, choices), -1) - self.mean) / self.std
        return torch.stack([m(inputs).squeeze(-1).sigmoid() for m in self.models]).mean(0)

    @torch.inference_mode()
    def choose(self, x):
        return self(torch.from_numpy(x)).argmax(1).numpy()


if __name__ == "__main__":
    # colab exec -f runs in an IPython kernel, whose argv belongs to the kernel.
    if Path.cwd() == Path("/content") and Path("cross.npz").is_file():
        train(Path("/content/cross.npz"), Path("/content/cross-fit"), "cuda")
    else:
        import argparse
        p = argparse.ArgumentParser(description=__doc__)
        p.add_argument("source", type=Path)
        p.add_argument("out", type=Path)
        p.add_argument("--threads", type=int, default=2)
        args = p.parse_args()
        torch.set_num_threads(args.threads)
        train(args.source, args.out, "cpu")
