"""Ways to defend a cross, to train against and to keep back for the test (A198).

A keeper and a defence make an opponent. They are settings of `aerial_ai` for the
team that defends. Models never see which one they face, only where players are.
"""
import numpy as np

from football_env import AERIAL, AERIAL_AI

BASE = AERIAL_AI | AERIAL["guard"]
KEEPERS = dict(usual=0, line=AERIAL["line"], bold=AERIAL["bold"], fists=AERIAL["fists"])
DEFENCES = dict(read=0, plain=-AERIAL["defend"], share=AERIAL["share"], lane=AERIAL["lane"])
EVERY = {f"{k}+{d}": BASE + a + b for k, a in KEEPERS.items() for d, b in DEFENCES.items()}
# New pairs of parts that were met one by one, and a keeper that was never met at all.
HELD_OUT = {name: EVERY.pop(name) for name in ("line+lane", "bold+plain", "fists+share", "bold+lane")}
HELD_OUT.update({f"bold fists+{d}": BASE + KEEPERS["bold"] + KEEPERS["fists"] + DEFENCES[d] for d in ("read", "share")})
TRAINING = EVERY


def deal(pool, count, seed):
    """One setting for every match, all about equally often."""
    values = np.resize(np.array(list(pool.values())), count)
    return np.random.default_rng(seed).permutation(values).tolist()
