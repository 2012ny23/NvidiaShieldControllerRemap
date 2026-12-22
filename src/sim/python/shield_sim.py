"""Simulated NVIDIA SHIELD controllers for Python tests. Needs only the shield-sim program.

    from shield_sim import Simulator

    with Simulator() as sim:
        pad = sim.connect(2015)
        result = pad.do("press A & trigger right 1")
        assert result["xbox"]["buttons"] == ["A"]
        print(result["reports"][0]["hex"])

Build the program with `cargo build --release -p nvidiashieldcontrollerremap-sim`. It is looked for
in the SHIELD_SIM environment variable, then in this repository's target folder, then in PATH.
The script commands are described in docs/simulator.md.
"""
import json
import os
import shutil
import subprocess
from pathlib import Path


class SimulatorError(Exception):
    pass


def find_program():
    if "SHIELD_SIM" in os.environ:
        return os.environ["SHIELD_SIM"]
    name = "shield-sim.exe" if os.name == "nt" else "shield-sim"
    for build in ("release", "debug"):
        path = Path(__file__).resolve().parents[3] / "target" / build / name
        if path.exists():
            return str(path)
    found = shutil.which("shield-sim")
    if not found:
        raise SimulatorError("shield-sim not found: run 'cargo build --release -p nvidiashieldcontrollerremap-sim'")
    return found


class Simulator:
    def __init__(self, program=None):
        self._process = subprocess.Popen([program or find_program(), "serve"], stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, encoding="utf-8")

    def request(self, **message):
        """Sends one message of the JSON protocol and returns the answer."""
        try:
            self._process.stdin.write(json.dumps(message) + "\n")
            self._process.stdin.flush()
        except OSError as e:
            raise SimulatorError("shield-sim has ended") from e
        line = self._process.stdout.readline()
        if not line:
            raise SimulatorError("shield-sim has ended")
        answer = json.loads(line)
        if not answer["ok"]:
            raise SimulatorError(answer["error"])
        return answer

    def connect(self, model, device=False, interval_ms=None, short_reports=False):
        """model: 2015 or 2017. device: Linux, as root: a device that every program can see."""
        return Controller(self, self.request(cmd="connect", model=str(model), device=device,
                                             interval_ms=interval_ms, short_reports=short_reports))

    def close(self):
        """Disconnects every controller."""
        try:
            self._process.stdin.close()
        except OSError:
            pass
        self._process.wait(timeout=10)
        self._process.stdout.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


class Controller:
    def __init__(self, simulator, info):
        self._simulator = simulator
        self.info = info

    def _request(self, cmd, **message):
        return self._simulator.request(cmd=cmd, controller=self.info["controller"], **message)

    def do(self, script):
        """Runs script lines. Returns the reports that were sent and the state afterwards."""
        return self._request("do", script=script)

    def output(self, data):
        """Sends an output report (bytes) to the controller, such as rumble."""
        return self._request("output", hex=bytes(data).hex())

    def state(self):
        """What a game sees (xbox), the motors (rumble) and new driver mistakes (problems)."""
        return self._request("state")

    def disconnect(self):
        self._request("disconnect")
