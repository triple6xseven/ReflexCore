"""Replay installed lobby corridors against the BSP and sample reachable spawn cells."""
import argparse
from collections import deque
import hashlib
import json
import math
from pathlib import Path
import sys

from plan_cs16_bsp_route import Bsp, vector, walk_segment


def read_route(file):
    if file.stat().st_size > 16384:
        raise ValueError("route exceeds its input bound")
    points = [vector(line) for line in file.read_text(encoding="ascii").splitlines()]
    if not 2 <= len(points) <= 128 or not all(math.isfinite(x) for p in points for x in p):
        raise ValueError("invalid lobby route")
    return points


def sample(bsp, start, routes, limit):
    queue = deque([start])
    visited = {tuple(round(v) for v in start)}
    checked = attached = 0
    while queue and checked < limit:
        point = queue.popleft()
        checked += 1
        # A usable attachment includes a clear, directed walk to a retained
        # graph node. This excludes empty cells behind walls at the same XY.
        options = sorted((math.dist(point, n), n) for route in routes for n in route)
        if any(d <= 352 and walk_segment(bsp, point, n, 16) for d, n in options):
            attached += 1
        for dx, dy in ((32, 0), (0, 32), (-32, 0), (0, -32)):
            mid = bsp.walk(point, point[0] + dx / 2, point[1] + dy / 2)
            nxt = bsp.walk(mid, point[0] + dx, point[1] + dy) if mid else None
            if nxt:
                key = tuple(round(v) for v in nxt)
                if key not in visited:
                    visited.add(key)
                    queue.append(nxt)
    return {"reachable_cells_checked": checked, "cells_with_attachment": attached,
            "frontier_remaining": len(queue)}


def measure(map_file, route_dir, limit):
    bsp = Bsp(map_file)
    files = [route_dir / f"route{i}.txt" for i in range(4)]
    routes = [read_route(file) for file in files]
    segments = [(p, q) for route in routes for p, q in zip(route, route[1:])]
    targets = bsp.target_models()
    result = {
        "schema": "reflexcore.cs16.static-route-coverage.v1",
        "map_sha256": hashlib.sha256(map_file.read_bytes()).hexdigest(),
        "route_sha256": [hashlib.sha256(file.read_bytes()).hexdigest() for file in files],
        "corridor_points": list(map(len, routes)),
        "segments": len(segments),
        "walkable_forward": sum(walk_segment(bsp, p, q, 16) for p, q in segments),
        "walkable_reverse": sum(walk_segment(bsp, q, p, 16) for p, q in segments),
        "endpoints_in_expected_site": [
            bsp.goal(targets[i % 2], route[-1]) for i, route in enumerate(routes)
        ],
        "spawn_samples": {},
    }
    for team, classname in (("t", "info_player_deathmatch"), ("ct", "info_player_start")):
        spawn = next(vector(e["origin"]) for e in bsp.entities if e.get("classname") == classname)
        start = bsp.floor((spawn[0], spawn[1], spawn[2] + 8.0), 96.0)
        if start is None:
            raise ValueError("missing standable spawn floor")
        result["spawn_samples"][team] = sample(bsp, start, routes, limit)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map", type=Path)
    parser.add_argument("route_dir", type=Path)
    parser.add_argument("--cells-per-team", default=256, type=int, choices=range(1, 16385), metavar="N")
    args = parser.parse_args()
    result = measure(args.map, args.route_dir, args.cells_per_team)
    print(json.dumps(result))
    sys.exit(0 if all(result["endpoints_in_expected_site"]) else 1)
