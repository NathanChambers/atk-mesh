"""Run from atk-mesh with python -B tests/test_mesh_recipe.py."""
import json
from pathlib import Path
import sys
import unittest

TESTS = Path(__file__).resolve().parent
sys.path.insert(0, str(TESTS.parent / "tools"))
from mesh_recipe import compile_recipe, build


class RecipeTests(unittest.TestCase):
    def setUp(self):
        self.data = json.loads((TESTS / "fixtures/mesh-recipe.json").read_text(encoding="utf-8-sig"))

    def compile(self, **options):
        return compile_recipe(self.data, options)

    def test_dependencies_and_interfaces(self):
        self.data["parameters"] = dict(reversed(list(self.data["parameters"].items())))
        dims, parts, _, _, _ = self.compile(width=.46, cut=.031)
        self.assertAlmostEqual(dims["clear"], .422)
        _, floor, rim, trim, seal, liner, grip = parts
        self.assertAlmostEqual(max(x for x, _ in rim["holes"][0]), .211)
        self.assertAlmostEqual(max(x for x, _ in seal["points"]), .211)
        self.assertAlmostEqual(floor["depth"], rim["center"][2])
        self.assertAlmostEqual(floor["depth"], seal["center"][2])
        self.assertAlmostEqual(trim["center"][2], floor["depth"]+rim["depth"])
        self.assertAlmostEqual(grip["path"][0][2], liner["center"][2]+liner["depth"])

    def test_variation_is_local_and_deterministic(self):
        a, b = self.compile(seed=17), self.compile(seed=18)
        self.assertEqual(a, self.compile(seed=17))
        self.assertEqual(a[1][:-1], b[1][:-1])
        self.assertNotEqual(a[1][-1]["profile"], b[1][-1]["profile"])
        self.assertEqual(self.compile(seed=1, drift=0)[1], self.compile(seed=2, drift=0)[1])

    def test_reject_before_editing(self):
        for args in (dict(cut=.06), dict(land=.01), dict(drift=.3), dict(seed=1.5),
                     dict(misspelled=9), dict(width=float("nan")), dict(cut=.007)):
            with self.subTest(args=args), self.assertRaises(ValueError):
                self.compile(**args)
        for bad in ("width*2", "height.__class__", "foo()", "unknown"):
            self.data["parameters"]["width"] = bad
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.compile()

    def test_no_overwrite(self):
        with self.assertRaises(FileExistsError):
            build(self.data, {}, TESTS)

    def test_coating_and_name_validation(self):
        self.data["materials"]["steel"]["metallic"] = -1
        with self.assertRaises(ValueError):
            self.compile()
        self.data["materials"]["steel"]["metallic"] = .25
        self.data["parts"][-1]["name"] = "pocket.rim"
        with self.assertRaises(ValueError):
            self.compile()


if __name__ == "__main__":
    unittest.main()
