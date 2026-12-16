"""Exercise the checkout release binary against fresh temporary workspaces."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


CLI = Path(__file__).resolve().parents[1] / "target/release" / ("atk-mesh-cli.exe" if os.name == "nt" else "atk-mesh-cli")
BOX = dict(command="object_create_box", name="Cube", min=[0, 0, 0], max=[1, 1, 1])


class OfflineBuild(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def build(self, commands, success):
        args = [CLI, "--new-workspace", "one", "--output", "assets/cube.glb"]
        result = subprocess.run(args, input=json.dumps(commands), cwd=self.root, text=True, capture_output=True)
        self.assertEqual(result.returncode == 0, success, result.stderr)
        self.assertEqual(json.loads(result.stdout)["ok"], success)
        return json.loads(result.stdout).get("result")

    def test_offline_discovery_and_construction_summary(self):
        lookup = subprocess.run([CLI, "discover", "layered padding"], cwd=self.root,
                                text=True, capture_output=True, check=True)
        card = json.loads(lookup.stdout)["result"]["techniques"][0]
        self.assertEqual(card["technique"], "Layered contact")
        self.assertEqual(list(self.root.iterdir()), [])

        parts = [dict(BOX, name=f"Panel {x}", min=[x, 0, 0], max=[x+1, 1, 1])
                 for x in range(0, 16, 2)]
        result = self.build(parts, True)
        self.assertEqual(result["commands"], len(parts))
        self.assertEqual(result["suggestion"]["request"]["intent"], "layered contact")

    def test_new_workspace_only(self):
        self.build([BOX], True)
        project = self.root / "one/project.json"
        original = project.read_bytes()
        self.assertEqual(json.loads(original)["revision"], 1)
        self.assertTrue((self.root / "assets/cube.glb").read_bytes().startswith(b"glTF"))
        self.build([BOX], False)
        self.assertEqual(project.read_bytes(), original)

    def test_failed_command_writes_nothing(self):
        self.build([BOX, {"command": "unknown"}], False)
        self.assertEqual(list(self.root.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
