"""Run inside a fresh Colab session after uploading /content/sim.zip."""
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import zipfile

import torch


def benchmark():
    work = Path("/content/football")
    work.mkdir(exist_ok=True)
    with zipfile.ZipFile("/content/sim.zip") as archive:
        names = {"football_sim.so", "train.py", "football_env.py", "throughput.py"}
        if set(archive.namelist()) != names:
            raise ValueError("unexpected training bundle")
        archive.extractall(work)
    cpu = len(os.sched_getaffinity(0))
    threads = min(cpu, 4)
    gpu = torch.cuda.get_device_name() if torch.cuda.is_available() else None
    host = dict(cpu=cpu, threads=threads, gpu=gpu, python=platform.python_version(),
                libc=platform.libc_ver(), torch=torch.__version__)
    print(host, flush=True)
    (work / "host.json").write_text(json.dumps(host, indent=2))
    for device in (["cpu", "cuda"] if gpu else ["cpu"]):
        output = work / (device + ".json")
        subprocess.run([sys.executable, "-B", "throughput.py", "--counts", "4,8,16,32",
                        "--threads", str(threads), "--steps", "32", "--warmup", "4",
                        "--repeats", "3", "--device", device, "--start", "header-1",
                        "--out", str(output)], env=dict(os.environ, OPENBLAS_NUM_THREADS="1"),
                       cwd=work, check=True, timeout=180)
        report = json.loads(output.read_text())
        for row in report["results"]:
            print(device, row["count"], "simulation/s", round(row["simulation"]["env_steps_per_s"]),
                  "closed loop/s", round(row["closed_loop"]["env_steps_per_s"]),
                  "update ms", round(row["update"]["ms_per_update"], 3), flush=True)


benchmark()
