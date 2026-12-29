"""Pack only native simulation and training code, or verify a completed run."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile


STAGES = ("base", "flight", "aerial", "team")


def pack(path):
    training = Path(__file__).resolve().parents[1]
    sources = [training.parent / "target/release/football_sim.so",
               *(training / file for file in ("train.py", "throughput.py", "football_env.py"))]
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "x", zipfile.ZIP_DEFLATED) as archive:
        for source in sources:
            archive.write(source, source.name)
    print(path, hashlib.sha256(path.read_bytes()).hexdigest())


def unpack(bundle, results, out):
    expected = {"cpu.json", "cuda.json", "host.json", "manifest.json"}
    expected.update(stage + suffix for stage in STAGES for suffix in (".pt", ".log"))
    with zipfile.ZipFile(results) as archive:
        if set(archive.namelist()) != expected or len(archive.namelist()) != len(expected):
            raise ValueError("Incomplete run or unexpected files")
        if sum(f.file_size for f in archive.infolist()) > 128 * 1024**2:
            raise ValueError("Unexpected archive size")
        data = {name: archive.read(name) for name in expected}
    report = json.loads(data["manifest.json"])
    if hashlib.sha256(bundle.read_bytes()).hexdigest() != report["bundle_sha256"]:
        raise ValueError("Run used a different simulation bundle")
    if tuple(s["name"] for s in report["stages"]) != STAGES:
        raise ValueError("Unexpected training stages")
    for stage in report["stages"]:
        if hashlib.sha256(data[stage["name"] + ".pt"]).hexdigest() != stage["sha256"]:
            raise ValueError("Checkpoint digest mismatch")
    out.mkdir(parents=True, exist_ok=False)
    for name, content in data.items():
        (out / name).write_bytes(content)
    for stage in report["stages"]:
        print(stage["name"], stage["env_steps"], round(stage["seconds"], 2), "s", stage["sha256"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    parser.add_argument("--results", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.results and args.out:
        unpack(args.bundle, args.results, args.out)
    elif args.results or args.out:
        parser.error("--results and --out must be given together")
    else:
        pack(args.bundle)
