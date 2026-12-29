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

    def test_form_and_fit_example_builds_offline(self):
        reply = subprocess.check_output([CLI, "discover", "--topic", "form-and-fit"], cwd=self.root)
        guide = json.loads(reply)["result"]["text"]
        recipe = json.loads(guide.split("```json", 1)[1].split("```", 1)[0])
        self.assertEqual(self.build(recipe, True)["commands"], len(recipe))

    def test_new_workspace_only(self):
        result = self.build([BOX], True)
        self.assertEqual(result["revision"], 1)
        project = self.root / "one/mesh.toml"
        original = project.read_bytes()
        self.assertFalse((self.root / "one/project.json").exists())
        self.assertTrue((self.root / "assets/cube.glb").read_bytes().startswith(b"glTF"))
        self.build([BOX], False)
        self.assertEqual(project.read_bytes(), original)
        self.tree("legacy", "one", "portable")
        saved = json.loads((self.root / "portable/project.json").read_bytes())
        self.assertEqual(saved["revision"], 1)
        self.assertEqual(saved["mesh"]["objects"]["1"]["name"], "Cube")

    def tree(self, *args):
        result = subprocess.run([CLI, "tree", *args], cwd=self.root, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)["result"]

    def test_snapshot_formats_and_native_revision_agree(self):
        self.build([BOX], True)
        for writer in ("export-json", "export-pages", "export"):
            self.tree(writer, "one", writer)
            self.tree("apply", "one", writer, writer + "-copy")
            comparison = self.tree("compare", "one", writer + "-copy")[0]
            self.assertEqual(comparison["shared"], 8)
            for key in ("moved", "added", "removed"):
                self.assertEqual(comparison[key], 0)

        operations = ["select-box", "objects/1", "top", "-1", "-1", "1", "2", "2", "1",
                      "--", "move", "objects/1/selections/top", "0", "0", "0.25"]
        self.tree("edit", "one", "export", "snapshot", *operations)
        self.tree("revise", "one", "native", *operations)
        self.assertTrue((self.root / "snapshot/tree/manifest.toml").is_file())
        self.assertFalse((self.root / "native/tree").exists())
        self.tree("legacy", "snapshot", "old")
        self.tree("legacy", "native", "new")
        old = json.loads((self.root / "old/project.json").read_bytes())
        new = json.loads((self.root / "new/project.json").read_bytes())
        self.assertEqual(new["mesh"], old["mesh"])
        heights = [point[2] for point in new["mesh"]["vertices"].values()]
        self.assertEqual(heights.count(1.25), 4)

    def test_managed_updates_and_conversion(self):
        self.build([BOX], True)
        select = ["select-box", "objects/1", "top", "0", "0", "1", "1", "1", "1"]
        self.tree("revise", "one", "base", *select)
        self.tree("sparse", "base", "managed")
        managed = self.root / "managed"
        manifest = managed / "mesh.toml"
        generation, = managed.glob("tree-*")
        log = generation / "positions.log"
        original = {p: p.read_bytes() for p in generation.rglob("*") if p.is_file() and p != log}
        move = ["move", "objects/1/selections/top", "0", "0", "0.25"]
        for _ in range(3):
            result = self.tree("update", "managed", *move)
            files = result["tree_files"]
            self.assertEqual(files["written"], 1)
            self.assertEqual(files["reused"], 0)
            self.assertEqual(files["patches_processed"], 1)

        self.assertEqual(original, {p: p.read_bytes() for p in generation.rglob("*") if p.is_file() and p != log})
        committed = manifest.read_bytes()
        with log.open("ab") as output:
            output.write(b"incomplete unpublished data")
        failed = subprocess.run([CLI, "tree", "update", "managed", *move, "--", "unknown"],
                                cwd=self.root, capture_output=True)
        self.assertNotEqual(failed.returncode, 0)
        self.assertEqual(manifest.read_bytes(), committed)
        self.tree("update", "managed", *move)
        self.tree("migrate", "managed", "editable")
        self.assertIn("schema = 4", (self.root / "editable/mesh.toml").read_text())
        self.tree("legacy", "editable", "portable")
        vertices = json.loads((self.root / "portable/project.json").read_bytes())["mesh"]["vertices"]
        self.assertEqual(sum(p[2] == 2 for p in vertices.values()), 4)

        self.tree("update", "managed", "select-box", "objects/1", "bottom", "0", "0", "0", "1", "1", "0")
        self.assertIn("schema = 5", manifest.read_text())
        self.assertEqual(self.tree("compare", "editable", "managed")[0]["moved"], 0)
        self.tree("update", "managed", *move)
        current, = managed.glob("tree-*")
        (current / "positions.log").write_bytes(b"truncated")
        damaged = subprocess.run([CLI, "tree", "migrate", "managed", "bad"], cwd=self.root, capture_output=True)
        self.assertNotEqual(damaged.returncode, 0)
        self.assertFalse((self.root / "bad").exists())

    def test_sparse_topology_preserves_other_objects_and_followup_moves(self):
        boxes = [dict(BOX, name=f"Part {i}", min=[2*i, 0, 0], max=[2*i+1, 1, 1]) for i in range(12)]
        self.build(boxes, True)
        self.tree("revise", "one", "base", "select-box", "objects/1", "all", "0", "0", "0", "1", "1", "1")
        self.tree("sparse", "base", "managed")
        move = ["move", "objects/1/selections/all", "0", "0", "0.01"]
        inset = ["inset", "objects/1", "1", "0.1"]
        self.tree("update", "managed", *move)
        result = self.tree("update", "managed", *inset)
        self.assertEqual(result["tree_files"]["patches_processed"], 1)
        self.assertEqual(result["tree_files"]["written"], 1)
        self.tree("update", "managed", *move)
        self.tree("revise", "base", "reference", *move, "--", *inset, "--", *move)
        self.tree("legacy", "reference", "expected")
        self.tree("legacy", "managed", "actual")
        expected = json.loads((self.root / "expected/project.json").read_bytes())
        actual = json.loads((self.root / "actual/project.json").read_bytes())
        self.assertEqual(actual, expected)

    def test_pending_legacy_edits_survive_snapshot_upgrade_and_rollback(self):
        self.build([BOX], True)
        original = (self.root / "one/mesh.toml").read_bytes()
        for writer in ("export-json", "export-pages"):
            with self.subTest(writer=writer):
                self.tree(writer, "one", writer)
                folder = self.root / writer / "objects/1"
                if writer == "export-json":
                    (folder / "name.json").write_text(json.dumps("Panel"))
                else:
                    props = folder / "object.toml"
                    props.write_text(props.read_text().replace('"Cube"', '"Panel"'))

                edited = writer + "-edited"
                self.tree("apply", "one", writer, edited)
                for target in ("export", writer):
                    snapshot = writer + "-" + target
                    self.tree(target, edited, snapshot)
                    self.tree("apply", edited, snapshot, snapshot + "-copy")
                    self.tree("legacy", snapshot + "-copy", snapshot + "-saved")
                    saved = self.root / (snapshot + "-saved") / "project.json"
                    mesh = json.loads(saved.read_bytes())["mesh"]
                    self.assertEqual(mesh["objects"]["1"]["name"], "Panel")
                    if target == "export":
                        upgraded = mesh
                    else:
                        self.assertEqual(mesh, upgraded)
                self.assertEqual((self.root / "one/mesh.toml").read_bytes(), original)

    def test_tree_discovery_distinguishes_snapshots(self):
        usage = subprocess.run([CLI, "--help"], cwd=self.root, capture_output=True, text=True, check=True)
        help_text = self.tree("help")
        compatibility = self.tree("help", "compatibility")
        for text in (usage.stdout, help_text):
            for command in ("revise", "update", "help compatibility"):
                self.assertIn("tree " + command, text)
            for command in ("legacy", "edit", "export-pages", "export-json"):
                self.assertNotIn("tree " + command, text)
        for command in ("legacy", "apply", "edit", "export-pages", "export-json", "revise"):
            self.assertIn("tree " + command, compatibility)
        self.assertIn("deprecated for independent edits", compatibility)
        self.assertIn("checked snapshot exchanges", compatibility)
        self.assertIn("deprecated for new workflows", compatibility)
        result = subprocess.run([CLI, "tree", "unknown"], cwd=self.root, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("tree help", result.stderr)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_discovery_without_editor(self):
        command = dict(command="mesh_schema", name="object_scale")
        result = subprocess.run([CLI], input=json.dumps(command), cwd=self.root,
                                capture_output=True, text=True, check=True)
        self.assertIn("linked instance", json.loads(result.stdout)["result"]["description"])
        calls = [("help", {"intent": "resize a box"}), ("mesh_schema", {"name": "object_scale"}),
                 ("query_mesh", {"kind": "objects"})]
        lines = [json.dumps(dict(jsonrpc="2.0", id=i, method="tools/call",
                                 params=dict(name=name, arguments=args))) for i, (name, args) in enumerate(calls)]
        result = subprocess.run([CLI, "--mcp", "--compact", "--offline"], cwd=self.root,
                                input=chr(10).join(lines), capture_output=True, text=True, check=True)
        help_reply, schema, live = [json.loads(line)["result"] for line in result.stdout.splitlines()]
        self.assertFalse(help_reply["isError"])
        self.assertIn("linked instance", schema["structuredContent"]["result"]["description"])
        self.assertTrue(live["isError"])
        self.assertEqual(list(self.root.iterdir()), [])

    def test_failed_command_writes_nothing(self):
        self.build([BOX, {"command": "unknown"}], False)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_offline_profile_uses_named_object_and_ring_without_extra_geometry(self):
        body = {"command": "revolve", "as": "body", "name": "Vessel", "segments": 8,
                "profile": [[0, 0], [1, 0], [1, 1], [0, 1]]}
        paint = dict(command="vertex_color_set", object={"ref": "body.object"}, color=[1, 0, 0])
        band = dict(command="vertex_color_set", ranges=[{"ref": "body.rings.1"}], color=[0, 1, 0])
        result = self.build([body, paint, band], True)
        self.assertEqual(result["revision"], 3)
        self.tree("legacy", "one", "portable")
        mesh = json.loads((self.root / "portable/project.json").read_bytes())["mesh"]
        self.assertEqual(len(mesh["objects"]), 1)
        self.assertEqual(len(mesh["vertices"]), 18)
        colors = list(mesh["vertex_colors"].values())
        self.assertEqual(colors.count([0, 1, 0]), 8)
        self.assertEqual(colors.count([1, 0, 0]), 10)

    def test_invalid_offline_bindings_leave_both_destinations_fresh(self):
        box = {**BOX, "as": "part"}
        for step in [box, {"command": "vertex_color_set", "object": {"ref": "part.missing"}, "color": [1, 0, 0]}]:
            self.build([box, step], False)
            self.assertEqual(list(self.root.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
