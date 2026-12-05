"""Replay the installed Dust II shortcut geometry without launching a game."""

import argparse
import hashlib
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "examples"))
from plan_cs16_bsp_route import Bsp, walk_segment


def verify(map_path):
    source = (ROOT / "games/cs16-practice/reflexcore_lobby_navigation.inc").read_text()
    digest = hashlib.sha256(map_path.read_bytes()).hexdigest()
    if f'equali(digest,"{digest}")' not in source:
        raise ValueError("This map has no matching surveyed connector")
    table = source.split("Float:SHORT_TUNNEL[][3]={", 1)[1].split("};", 1)[0]
    points = [tuple(map(float, data.split(","))) for data in re.findall(r"\{([^}]+)\}", table)]
    bsp = Bsp(map_path)
    if len(points) < 5:
        raise ValueError("Incomplete short, crate and lower tunnel connector")
    for point in points:
        floor = bsp.floor((*point[:2], point[2] + 2), 4)
        if floor is None or math.dist(floor, point) > 1:
            raise ValueError(f"No standing support at {point}")

    takeoff, rail, crate, ground = points[:4]
    if walk_segment(bsp, takeoff, rail, 8):
        raise ValueError("The fixture no longer exercises a raised railing")
    # A sampled ordinary jump with a 268-unit vertical impulse, gravity 800,
    # and 180 units/s lateral speed. This checks only static hull clearance.
    direction = tuple((b - a) / math.dist(takeoff[:2], rail[:2])
                      for a, b in zip(takeoff[:2], rail[:2]))
    previous = takeoff
    for tick in range(1, 24):
        t = tick * 0.02
        travel = min(180 * t, math.dist(takeoff[:2], rail[:2]))
        current = (takeoff[0] + travel * direction[0], takeoff[1] + travel * direction[1],
                   takeoff[2] + 268 * t - 400 * t * t)
        if bsp.first_hit(previous, current) is not None:
            raise ValueError("The sampled jump intersects a solid hull")
        previous = current
    if (landing := bsp.floor(previous, 30)) is None or math.dist(landing, rail) > 1:
        raise ValueError("No landing on the railing")

    for upper, lower in ((rail, crate), (crate, ground)):
        if not 18 < upper[2] - lower[2] <= 96.01 or walk_segment(bsp, lower, upper, 8):
            raise ValueError("Expected a one-way descent")
        above = (*lower[:2], upper[2])
        if bsp.first_hit(upper, above) is not None or bsp.first_hit(above, lower) is not None:
            raise ValueError("Descent obstructed")
    for start, end in zip(points[3:], points[4:]):
        if not walk_segment(bsp, start, end, 16):
            raise ValueError(f"Lower tunnel segment obstructed: {start} -> {end}")
    print(f"{digest}: {len(points)} supported points, a sampled vault, two descents and a tunnel walk")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map", type=Path)
    verify(parser.parse_args().map)
