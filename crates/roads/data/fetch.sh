#!/bin/sh
# Downloads the road extract for central Bristol from the Overpass API.
set -eu

classes='^(motorway|trunk|primary|secondary|tertiary|unclassified)(_link)?$'
query="[out:json][timeout:90];way[highway~\"$classes\"](51.420,-2.660,51.500,-2.530);out tags geom;"

file="$(dirname "$0")/bristol.json.gz"
part="$file.part"
trap 'rm -f "$part" "$part.json"' EXIT

# Downloaded whole before the old copy is replaced, so a failure keeps it.
curl --fail --silent --show-error --max-time 180 --user-agent detour-map-fetch \
  --data-urlencode "data=$query" --output "$part.json" \
  https://overpass-api.de/api/interpreter
grep -q '"elements"' "$part.json"
gzip -9nc "$part.json" >"$part"
mv "$part" "$file"
