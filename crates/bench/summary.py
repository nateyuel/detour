#!/usr/bin/env python3
"""Sums up one results file: vehicles, and distance against the best known."""
import collections
import csv
import sys

for path in sys.argv[1:]:
    with open(path) as file:
        rows = list(csv.DictReader(file, delimiter="\t"))
    by_name = collections.defaultdict(dict)
    for row in rows:
        by_name[row["instance"]][row["solver"]] = row
    print(f"{path}: {len(by_name)} instances")
    for solver in dict.fromkeys(row["solver"] for row in rows):
        mine = [pair[solver] for pair in by_name.values()]
        extra = [int(r["vehicles"]) - int(r["best_vehicles"]) for r in mine]
        # Distance only compares fairly when the number of vehicles is the same.
        gaps = [
            100 * (float(r["distance"]) / float(r["best_distance"]) - 1)
            for r, more in zip(mine, extra)
            if more == 0
        ]
        print(
            f"  {solver:12} vehicles {sum(int(r['vehicles']) for r in mine)} "
            f"(best known {sum(int(r['best_vehicles']) for r in mine)}), "
            f"best count on {extra.count(0)}, "
            f"distance gap on those {sum(gaps) / len(gaps):.2f}%"
        )
    if "detour" not in rows[0]["solver"]:
        continue
    # The same instances for both, where both used as few vehicles as each other.
    level = [p for p in by_name.values() if p["detour"]["vehicles"] == p["vrp-core"]["vehicles"]]
    shorter = sum(float(p["detour"]["distance"]) < float(p["vrp-core"]["distance"]) - 0.01 for p in level)
    longer = sum(float(p["detour"]["distance"]) > float(p["vrp-core"]["distance"]) + 0.01 for p in level)
    fewer = sum(int(p["detour"]["vehicles"]) < int(p["vrp-core"]["vehicles"]) for p in by_name.values())
    more = sum(int(p["detour"]["vehicles"]) > int(p["vrp-core"]["vehicles"]) for p in by_name.values())
    print(
        f"  head to head: Detour fewer vehicles on {fewer}, more on {more}; "
        f"at equal vehicles shorter on {shorter}, longer on {longer}"
    )
