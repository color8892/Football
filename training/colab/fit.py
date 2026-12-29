"""Run on Colab after benchmark.py. No allocation or remote calls here."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import zipfile


def fit(work):
    host = json.loads((work / "host.json").read_text())
    if not host["gpu"]:
        raise RuntimeError("GPU training requires a CUDA benchmark")
    report = json.loads((work / "cuda.json").read_text())
    row = max((r for r in report["results"] if r["count"] >= 8),
              key=lambda r: r["closed_loop"]["env_steps_per_s"])
    count = row["count"]
    print("Training on", host["gpu"], "with", count, "pitches", flush=True)
    common = ["--count", str(count), "--steps", "64", "--device", "cuda",
              "--composure", "--threads", str(host["threads"])]
    stages = [
        ("base", "imitate --start open --seconds 32 --iterations 20 --seed 171 "
         "--memory 6 --batch 2048 --updates 24"),
        ("flight", "imitate --policy base.pt --start header-1,header-2 --seconds 24 "
         "--iterations 10 --seed 10171 --memory 5 --batch 2048 --updates 16"),
        ("aerial", "improve --policy flight.pt --start header-1,header-2 --seconds 24 "
         "--seed 20171 --iterations 20 --warm 2 --epochs 2 --lr 0.00005 --anchor 0.02 "
         "--built-in 0 --near 12 --batch 1024 "
         "--rewards headed=0.35,progress=0,completed=0,won=0,lost=0"),
        ("team", "improve --policy aerial.pt --start attack --seconds 24 --seed 30171 "
         "--iterations 8 --warm 1 --epochs 2 --lr 0.00003 --anchor 0.02 --built-in 0 "
         "--batch 2048 --mirror 0.5 --refresh 4 --red wide,press --rewards completed=0.03,headed=0.2"),
    ]
    files = ["cpu.json", "cuda.json", "host.json", "manifest.json"]
    manifest = dict(count=count, stages=[], bundle_sha256=hashlib.sha256(
        (work.parent / "sim.zip").read_bytes()).hexdigest())
    env = dict(os.environ, OMP_NUM_THREADS="1", MKL_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1")
    deadline = time.monotonic() + 280
    for name, options in stages:
        weights = name + ".pt"
        argv = ["-B", "-u", "train.py", *options.split(), *common, "--out", weights]
        log = work / (name + ".log")
        begin = time.monotonic()
        with log.open("w") as stream:
            result = subprocess.run([sys.executable, *argv], cwd=work, env=env,
                                    stdout=stream, stderr=subprocess.STDOUT,
                                    timeout=max(1, deadline - begin))
        elapsed = time.monotonic() - begin
        print(name, round(elapsed, 2), "s", log.read_text()[-1500:], flush=True)
        result.check_returncode()
        manifest["stages"].append(dict(name=name, seconds=elapsed, argv=argv,
            env_steps=count * 64 * int(argv[argv.index("--iterations") + 1]),
            sha256=hashlib.sha256((work / weights).read_bytes()).hexdigest()))
        (work / "manifest.json").write_text(json.dumps(manifest, indent=2))
        files.extend([log.name, weights])
        with zipfile.ZipFile(work / "results.tmp", "w", zipfile.ZIP_DEFLATED) as archive:
            for filename in files:
                archive.write(work / filename, filename)
        (work / "results.tmp").replace(work / "results.zip")


if __name__ == "__main__":
    fit(Path("/content/football"))
