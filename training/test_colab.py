"""Exercise the local Colab archive handoff without network access."""
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import zipfile

from colab.bundle import STAGES, pack, unpack


class Bundle(unittest.TestCase):
    def test_upload_allowlist(self):
        with TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "sim.zip"
            pack(bundle)
            with self.assertRaises(FileExistsError):
                pack(bundle)
            with zipfile.ZipFile(bundle) as z:
                self.assertEqual(set(z.namelist()),
                                 {"football_sim.so", "train.py", "football_env.py", "throughput.py"})

    def test_validate_before_writing_and_no_overwrite(self):
        with TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "sim.zip"
            bundle.write_bytes(b"sim")
            dest = Path(tmp) / "run"
            results = Path(tmp) / "results.zip"
            stages = [dict(name=name, env_steps=1, seconds=1,
                           sha256=hashlib.sha256(name.encode()).hexdigest()) for name in STAGES]
            manifest = dict(stages=stages, bundle_sha256=hashlib.sha256(b"sim").hexdigest())

            def generate(inject=False, corrupt=False):
                with zipfile.ZipFile(results, "w") as z:
                    if inject:
                        z.writestr("../extra", "invalid")
                    z.writestr("manifest.json", json.dumps(manifest))
                    for file in ("host", "cpu", "cuda"):
                        z.writestr(file + ".json", "{}")
                    for name in STAGES:
                        z.writestr(name + ".log", "")
                        z.writestr(name + ".pt", "bad" if corrupt else name)

            for kwargs in (dict(inject=True), dict(corrupt=True)):
                generate(**kwargs)
                with self.assertRaises(ValueError):
                    unpack(bundle, results, dest)
                self.assertFalse(dest.exists())
            generate()
            unpack(bundle, results, dest)
            self.assertEqual((dest / "aerial.pt").read_bytes(), b"aerial")
            with self.assertRaises(FileExistsError):
                unpack(bundle, results, dest)
