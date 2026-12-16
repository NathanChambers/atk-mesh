"""Run the Mesh preservation suite against the current checkout."""
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SUITES = (
    "public_families", "preservation", "command_scope", "organic_guides", "guide_landmarks",
    "guide_opening", "weighted_construction", "chart_network", "edge_flow",
    "surface_intent", "refinement", "technique_help",
)

if __name__ == "__main__":
    subprocess.run(["cargo", "build", "--release", "--locked", "--bins"], cwd=ROOT, check=True)
    args = ["cargo", "test", "--release", "--locked", "--no-fail-fast"]
    for suite in SUITES:
        args.extend(["--test", suite])
    subprocess.run(args, cwd=ROOT, check=True)
