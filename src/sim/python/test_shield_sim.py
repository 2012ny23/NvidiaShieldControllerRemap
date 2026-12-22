"""python3 src/sim/python/test_shield_sim.py   (after building shield-sim)"""
import unittest

from shield_sim import Simulator, SimulatorError


class SimulatorTest(unittest.TestCase):
    def test_both_controllers(self):
        with Simulator() as sim:
            for model, first in ((2015, "01 01 00 80"), (2017, "01 01 80 01")):
                pad = sim.connect(model)
                result = pad.do("press A & trigger right 1\nwait 20ms\nstick left 0 1")
                self.assertEqual([r["at_ms"] for r in result["reports"]], [0, 20])
                self.assertTrue(result["reports"][0]["hex"].startswith(first), result)
                self.assertEqual(result["xbox"]["buttons"], ["A"])
                self.assertEqual((result["xbox"]["rt"], result["xbox"]["ly"]), (255, 32767))

    def test_rumble(self):
        with Simulator() as sim:
            pad = sim.connect(2017)
            answer = pad.output(bytes([4, 0x39, 0, 1, 32, 16]) + bytes(27))
            self.assertEqual(answer["rumble"], {"left": 1.0, "right": 0.5})
            self.assertTrue(answer["reports"][0]["hex"].startswith("03 39"))
            pad.do("wait 2s")
            self.assertEqual(pad.state()["rumble"], {"left": 0.0, "right": 0.0})

    def test_errors(self):
        with Simulator() as sim:
            with self.assertRaisesRegex(SimulatorError, "2015 or 2017"):
                sim.connect(2016)
            with self.assertRaisesRegex(SimulatorError, "no VolumeUp button"):
                sim.connect(2017).do("press volume-up")


if __name__ == "__main__":
    unittest.main()
