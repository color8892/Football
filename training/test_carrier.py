import tempfile
import unittest
from pathlib import Path

import numpy as np
import torch

import football_sim
from carrier import CLOSEST, DEEP, NAMES, NEAR, VERSION, Carrier, Net, leads
from export_carrier import pack
from football_env import BUILT_IN, OBS, TEAM, FootballEnv
from opponents import BASE

IDEA, HAS = 22, 29  # in the view: whether this player has the ball


def model(folder, bias=0.):
    nets = [Net(67 + IDEA) for _ in range(2)]
    path = Path(folder) / "carrier.pt"
    torch.save(dict(version=VERSION, options=NAMES, seen=67 + IDEA, margin=bias, nets=[n.state_dict() for n in nets]), path)
    return Carrier(path)


def matches():
    env = FootballEnv(4, seconds=120, start="open,attack", both=True, seed=5, threads=2, composure=True, aerial_ai=BASE, square_up=True)
    return env, env.reset()[0], np.tile(BUILT_IN, (4, 2, TEAM, 1)).astype(np.float32)


class CarrierTest(unittest.TestCase):
    def setUp(self):
        torch.manual_seed(3)

    def test_the_game_chooses_what_torch_chooses(self):
        rng = np.random.default_rng(3)
        obs, idea = rng.uniform(-1.5, 1.5, (200, OBS)).astype(np.float32), rng.uniform(-1, 1, (200, IDEA)).astype(np.float32)
        with tempfile.TemporaryDirectory() as folder:
            net = model(folder)
            game = football_sim.LiveCarrier(pack(net))
            want, choice = net.values(obs, idea), net.choose(obs, idea)
        for k in range(len(obs)):
            values, taken = game.choose(obs[k].tolist(), idea[k].tolist())
            np.testing.assert_allclose(np.array(values) - np.mean(values), want[k], atol=2e-5)
            self.assertEqual(taken, choice[k])

    def test_a_damaged_file_or_view_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            raw = pack(model(folder))
        with self.assertRaisesRegex(ValueError, "damaged"):
            football_sim.LiveCarrier(raw[:900] + b"x" + raw[901:])
        with self.assertRaisesRegex(ValueError, "broken"):
            football_sim.LiveCarrier(raw).choose([float("nan")] * OBS, [0.] * IDEA)

    def test_a_copy_repeats_exactly_and_leaves_the_match_alone(self):
        env, obs, orders = matches()
        tried = 0
        for _ in range(300):
            lanes = [(i, max(c)) for i, c in enumerate(env.sim.carriers()) if max(c) >= 0]
            if lanes and tried < 5:
                tries = [(lanes[0][0], o, 7) for o in leads()]
                before = env.sim.ideas()
                self.assertEqual(env.sim.try_leads(tries, 1.5), env.sim.try_leads(tries, 1.5))
                self.assertEqual(before, env.sim.ideas())
                tried += 1
            obs, *_ = env.step(orders)
        self.assertEqual(tried, 5)

    def test_orders_of_the_game_are_those_given_from_outside(self):
        with tempfile.TemporaryDirectory() as folder:
            net = model(folder)
        (inside, _, usual), (outside, seen, _) = matches(), matches()
        inside.sim.lead_by(football_sim.LiveCarrier(pack(net)), [(i, 1) for i in range(4)])
        ready, until, who, way, led = np.zeros(4, int), np.zeros(4, int), np.zeros(4, int), np.zeros(4, int), 0
        for step in range(1100):
            orders, carrier = usual.copy(), np.array(outside.sim.carriers())[:, 1]
            view = seen[np.arange(4), 1, carrier.clip(0)]
            ideas = np.frombuffer(outside.sim.ideas(), np.float32).reshape(4, 2, IDEA)[:, 1]
            for i in np.flatnonzero((carrier >= 0) & (step >= ready) & (view[:, CLOSEST] * 5 < NEAR) & (view[:, 1] >= DEEP)):
                way[i], who[i], ready[i] = net.choose(view[i:i + 1], ideas[i:i + 1])[0], carrier[i], step + 40
                until[i], led = step + 10 * (way[i] > 0), led + (way[i] > 0)
            for i in np.flatnonzero(step < until):
                if seen[i, 1, who[i], HAS] <= 0:
                    until[i] = step
                    continue
                orders[i, 1, who[i], :4] = (*leads()[way[i]][:3], 0)
            seen, *_ = outside.step(orders)
            got, *_ = inside.step(usual)
            np.testing.assert_array_equal(got, seen)
        self.assertGreater(led, 3)


if __name__ == "__main__":
    unittest.main()
