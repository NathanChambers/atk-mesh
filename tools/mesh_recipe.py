"""Compile small design recipes into ordinary atk-mesh commands and replay in a fresh workspace."""
import argparse
import ast
import base64
from contextlib import contextmanager
import json
import math
import operator
import os
from pathlib import Path
import random
import re
import subprocess

BIN = Path(__file__).resolve().parents[1] / "target" / "release"
EXT = ".exe" if os.name == "nt" else ""
OPS = {ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul, ast.Div: operator.truediv}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def number(value):
    require(type(value) in (int, float) and abs(value) < 1e9, f"Invalid number: {value}")
    return float(value)


def dimensions(parameters, overrides):
    values = {}
    require(all(k.isidentifier() for k in parameters), "Use identifier parameter names")
    require(overrides.keys() <= parameters.keys(), f"Unknown overrides: {overrides.keys() - parameters.keys()}")
    pending = []

    def resolve(key):
        require(key in parameters, f"Unknown dimension {key}")
        require(key not in pending, f"Circular dimension: {pending + [key]}")
        if key not in values:
            pending.append(key)
            values[key] = expr(overrides.get(key, parameters[key]))
            pending.pop()
        return values[key]

    def visit(node):
        if isinstance(node, ast.Constant):
            return number(node.value)
        if isinstance(node, ast.Name):
            return resolve(node.id)
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
            return -visit(node.operand)
        if isinstance(node, ast.BinOp) and type(node.op) in OPS:
            return number(OPS[type(node.op)](visit(node.left), visit(node.right)))
        raise ValueError("Expected dimensions, parentheses and + - * / only")

    def expr(x):
        if not isinstance(x, str):
            return number(x)
        require(len(x) <= 160, "Dimension expression too long")
        return visit(ast.parse(x, mode="eval").body)

    for key in parameters:
        resolve(key)
    return values, expr


def outline(w, h, c):
    x, y = w / 2, h / 2
    require(0 <= c < min(x, y), f"Invalid cut corner {c} on {w} x {h}")
    if not c:
        return [[-x, -y], [x, -y], [x, y], [-x, y]]
    return [[-x+c, -y], [x-c, -y], [x, -y+c], [x, y-c],
            [x-c, y], [-x+c, y], [-x, y-c], [-x, -y+c]]


def geometry(p):
    """Dimensions in metres, origin at centre of rear plane, front along +Z."""
    kind = p["kind"]
    x, y, z = p["at"]
    w, h, depth = p["width"], p["height"], p["depth"]
    require(min(w, h, depth) > 0, "Dimensions must be positive")
    if kind == "organic":
        # Low harmonics preserve section correspondence and avoid per-vertex jitter.
        seed, strength = p["seed"], p["variation"]
        require(seed.is_integer() and 0 <= strength <= .15, "Use integer seed and variation in [0,.15]")
        rng = random.Random(int(seed))
        a, b, c = [rng.uniform(0, math.tau) for _ in range(3)]
        profile = []
        for i in range(32):
            t = math.tau * i / 32
            r = .5 * (1 + strength * (.7 * math.sin(3*t+a) + .3 * math.cos(5*t+b)))
            profile.append([w * r * math.cos(t), h * r * math.sin(t)])
        scales = []
        for i in range(13):
            t = math.pi * i / 12
            swell = .67 + .33 * math.sin(t)
            change = .42 * strength * math.sin(t) * math.cos(2*t+c)
            scales.append([swell + change, swell - change])
        yield "", dict(command="sweep", profile=profile, scales=scales, up=[1,0,0],
                       path=[[x, y, z + depth*i/12] for i in range(13)])
        return

    corner = p.get("corner", 0)
    outer = outline(w, h, corner)

    def extrude(points, start, length, **extra):
        return dict(command="extrude_polygon", points=points, axis="Z",
                    center=[x, y, z+start], depth=length, **extra)

    if kind == "panel":
        bevel = p.get("bevel", 0)
        require(0 <= 2 * bevel < min(depth, w, h), "Invalid bevel")
        yield "", extrude(outer, 0, depth, bevel=bevel, bevel_segments=3)
        return

    band = p["band"]
    require(0 < 2 * band < min(w, h), "Band must leave a positive opening")
    # Insetting a 45 degree corner by d shortens its leg by (2 - sqrt(2))*d.
    inner = outline(w-2*band, h-2*band, max(0, corner-(2-math.sqrt(2))*band))
    if kind == "recess":
        cut = p["cut"]
        require(0 < cut < depth, "Recess depth must leave a floor")
        yield ".floor", extrude(outer, 0, depth-cut)
        yield ".rim", extrude(outer, depth-cut, cut, holes=[inner])
    else:
        yield "", extrude(outer, 0, depth, holes=[inner])


def coating(name, spec):
    require(re.fullmatch(r"[A-Za-z][\w.-]{0,48}", name), f"Invalid coating name {name}")
    require(spec.keys() <= {"rgb","metallic","roughness"} and re.fullmatch("[0-9a-fA-F]{6}", spec["rgb"]),
            f"Invalid coating {name}")

    def define(key, rgb):
        return dict(command="texture_define", name=key, width=1, height=1,
                    rgba_base64=base64.b64encode(rgb + b"\xff").decode())

    yield define(name, bytes.fromhex(spec["rgb"]))
    for channel in ("roughness", "metallic"):
        if channel in spec:
            v = number(spec[channel])
            require(0 <= v <= 1, f"{channel} outside [0,1]")
            temp = "0-recipe-map"
            yield define(temp, bytes([round(v*255)]*3))
            yield dict(command="texture_map_set", texture=name, channel=channel, source_texture=temp)
            yield dict(command="texture_remove", texture=temp)


FIELDS = {"panel": {"corner","bevel"}, "trim": {"corner","band"}, "seal": {"corner","band"},
          "recess": {"corner","band","cut"}, "organic": {"variation","seed"}}


def compile_recipe(data, overrides):
    require(set(data) - {"fits"} == {"version","parameters","materials","parts","views"} and data["version"] == 1,
            "Expected recipe v1 with parameters, materials, parts and views")
    dims, expr = dimensions(data["parameters"], overrides)
    for fit in data.get("fits", []):
        require(set(fit) == {"label","available","required"}, "Expected label, available and required")
        available, required = expr(fit["available"]), expr(fit["required"])
        require(available + 1e-10 >= required, f"{fit['label']}: need {required:g}, have {available:g}")
    parts, bindings = [], {}
    require(1 <= len(data["parts"]) <= 128 and 1 <= len(data["materials"]) <= 32, "Invalid recipe size")
    for p in data["parts"]:
        kind = p["kind"]
        require(kind in FIELDS, f"Unknown part kind {kind}")
        require(set(p) <= FIELDS[kind] | {"name","kind","at","material","width","height","depth"},
                f"Unexpected parameter for {p['name']}")
        require(p["material"] in data["materials"], f"Unknown coating on {p['name']}")
        args = {k: expr(v) for k, v in p.items() if k not in ("kind","name","material","at")}
        args.update(kind=kind, at=[expr(v) for v in p.get("at",[0,0,0])])
        for suffix, command in geometry(args):
            name = p["name"] + suffix
            require(name.strip() and name not in bindings, f"Empty or duplicate name: {name}")
            bindings[name] = p["material"]
            parts.append(dict(command, name=name))
    coatings = [cmd for name, spec in data["materials"].items() for cmd in coating(name, spec)]
    views = {}
    require(len(data["views"]) <= 8, "At most eight cameras")
    for key, v in data["views"].items():
        require(re.fullmatch("[a-z][a-z0-9-]{0,36}", key), "Invalid view name")
        require(set(v) == {"center","zoom","yaw","pitch"} and len(v["center"]) == 3, "Invalid camera")
        views[key] = dict(command="capture", width=1200, height=720, mode="material", clean=True,
                          center=list(map(expr,v["center"])), zoom=expr(v["zoom"]),
                          yaw=expr(v["yaw"]), pitch=expr(v["pitch"]))
        require(views[key]["zoom"] > 0, "Zoom must be positive")
    return dims, parts, bindings, coatings, views


@contextmanager
def editor(workspace):
    process = subprocess.Popen([BIN / ("atk-mesh"+EXT), "--workspace", workspace, "--port", "0"],
                               stdout=subprocess.PIPE, text=True)
    try:
        port = int(process.stdout.readline().strip().split(":")[-1])

        def send(commands, output=None):
            args = [BIN / ("atk-mesh-cli"+EXT), "--port", str(port)]
            if output:
                args.extend(["--output", output])
            result = subprocess.run(args, input=json.dumps(commands), text=True, capture_output=True, timeout=90)
            if result.returncode:
                raise RuntimeError(result.stdout[-500:] + result.stderr)
            if output:
                require(output.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"), "Invalid capture")
                return
            replies = [json.loads(line) for line in result.stdout.splitlines()]
            require(len(replies) == len(commands) and all(r["ok"] for r in replies), "Incomplete batch")
            return [r["result"] for r in replies]

        yield send
    finally:
        process.terminate()
        process.wait(timeout=10)
        process.stdout.close()


def save(path, data):
    path.write_text(json.dumps(data, indent=2)+"\n", encoding="utf-8")


def build(data, overrides, out):
    dims, parts, bindings, coatings, views = compile_recipe(data, overrides)
    out.mkdir(parents=True, exist_ok=False)
    workspace = out / "model"
    save(out / "recipe.json", {**data, "parameters": {**data["parameters"], **overrides}})
    save(out / "construction.json", parts)
    objects = dict(command="query_mesh", kind="objects", limit=256)
    with editor(workspace) as send:
        require(send([objects])[0]["total"] == 0, "Expected fresh editor")
        created = send(parts)
        for p, r in zip(parts, created):
            checks = r["validation"]
            require(not (checks["boundary_edges"] or checks["non_manifold_edges"]), f"Open part: {p['name']}")
            ident = r["operation"]["object"]
            if p["command"] == "sweep":
                coatings.append(dict(command="shade_smooth", object=ident, angle=45))
            coatings.extend([dict(command="uv_project", object=ident, mode="box"),
                             dict(command="texture_assign", object=ident, texture=bindings[p["name"]])])
        save(out / "appearance.json", coatings)
        send(coatings)
    with editor(workspace) as send:
        actual, report = send([objects, dict(command="material_handoff", limit=64)])
        require([p["name"] for p in actual["items"]] == list(bindings), "Saved parts mismatch")

        require(report["glb"]["texture_faces"] == report["faces"], "Missing UVs or finish")
        require({r["texture"] for r in report["items"]} == set(bindings.values()), "Missing material")
        for row in report["items"]:
            expected = (set(data["materials"][row["texture"]]) - {"rgb"}) | {"base_color"}
            require(set(row["glb"]["channels_if_bound"]) == expected, "Missing source channel")
        for name, camera in views.items():
            send(camera, out / (name+".png"))
    save(out / "receipt.json", dict(dimensions=dims, objects=actual, handoff=report,
                                    cameras=views, validation=[r["validation"] for r in created]))
    print(f"{workspace}: {len(parts)} solids, {report['faces']} mapped faces, {len(views)} reopened views")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("--set", action="append", default=[], metavar="NAME=NUMBER")
    parser.add_argument("--out", type=Path, help="New directory (default ATK_RUN_PROJECT/result)")
    parser.add_argument("--check", action="store_true", help="Resolve only, no editor or writes")
    args = parser.parse_args()
    try:
        data = json.loads(args.recipe.read_text(encoding="utf-8-sig"))
        overrides = {}
        for arg in args.set:
            name, value = arg.split("=", 1)
            overrides[name] = number(float(value))
        if args.check:
            dims, parts, bindings, _, _ = compile_recipe(data, overrides)
            print(json.dumps(dict(dimensions=dims, commands=parts, bindings=bindings), indent=2))
            return
        out = args.out or Path(os.environ["ATK_RUN_PROJECT"]) / "result"
        build(data, overrides, out.resolve())
    except (OSError, ValueError, KeyError, SyntaxError, TypeError, ArithmeticError,
            RuntimeError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
