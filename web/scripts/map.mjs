// Builds public/map/city.json, the drawn map: roads, water and parks of central
// Bristol from OpenStreetMap (ODbL). Routing does not read it.
//
//   node scripts/map.mjs [folder]
//
// Downloads are kept in the folder, so a failed run carries on where it stopped.

import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { gunzipSync } from "node:zlib";

const BOX = "(51.420,-2.660,51.500,-2.530)";
const SERVERS = [
  "https://overpass-api.de/api/interpreter",
  "https://overpass.kumi.systems/api/interpreter",
  "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
];
const QUERIES = {
  streets: `way[highway~"^(residential|living_street)$"]${BOX};`,
  land: `(way[natural=water]${BOX};relation[natural=water]${BOX};way[leisure=park]${BOX};relation[leisure=park]${BOX};);`,
};

const folder = process.argv[2] ?? "node_modules/.cache/detour-map";
await mkdir(folder, { recursive: true });

async function download(name) {
  const file = `${folder}/${name}.json`;
  try {
    return JSON.parse(await readFile(file, "utf8")).elements;
  } catch {
    // Not there yet.
  }
  for (const server of SERVERS) {
    try {
      const response = await fetch(server, {
        method: "POST",
        headers: { "User-Agent": "detour-map-fetch" },
        body: new URLSearchParams({
          data: `[out:json][timeout:180];${QUERIES[name]}out tags geom;`,
        }),
        signal: AbortSignal.timeout(240_000),
      });
      if (!response.ok) throw new Error(`${response.status}`);
      const body = await response.json();
      // Overpass reports a query that ran out of time inside a good answer.
      if (body.remark) throw new Error(body.remark);
      await writeFile(`${file}.part`, JSON.stringify(body));
      await rename(`${file}.part`, file);
      return body.elements;
    } catch (error) {
      console.error(`${name} from ${server}: ${error.message}`);
    }
  }
  throw new Error(`could not download ${name}`);
}

/** Drop points that move a line by less than about `metres`. */
function simplify(points, metres) {
  if (points.length < 3) return points;
  const scale = [69_400, 110_574];
  const [a, b] = [points[0], points.at(-1)];
  const dx = (b[0] - a[0]) * scale[0];
  const dy = (b[1] - a[1]) * scale[1];
  const length = Math.hypot(dx, dy);
  let far = 0;
  let at = 0;
  for (let i = 1; i < points.length - 1; i++) {
    const x = (points[i][0] - a[0]) * scale[0];
    const y = (points[i][1] - a[1]) * scale[1];
    const off = length > 1 ? Math.abs(dx * y - dy * x) / length : Math.hypot(x, y);
    if (off > far) [far, at] = [off, i];
  }
  if (far <= metres) return [a, b];
  return [
    ...simplify(points.slice(0, at + 1), metres).slice(0, -1),
    ...simplify(points.slice(at), metres),
  ];
}

const round = (n) => Math.round(n * 1e5) / 1e5;
const line = (geometry) => geometry.map((p) => [round(p.lon), round(p.lat)]);
const same = (a, b) => a[0] === b[0] && a[1] === b[1];

/** The outer rings of a way or of a relation's joined-up members. */
function rings(element) {
  if (element.type === "way") return [line(element.geometry)];
  const parts = element.members
    .filter((m) => m.geometry && m.role !== "inner")
    .map((m) => line(m.geometry.filter(Boolean)));
  const done = [];
  while (parts.length) {
    let ring = parts.pop();
    while (!same(ring[0], ring.at(-1))) {
      const end = ring.at(-1);
      const next = parts.findIndex((p) => same(p[0], end) || same(p.at(-1), end));
      if (next < 0) break;
      const [part] = parts.splice(next, 1);
      ring = ring.concat((same(part[0], end) ? part : part.reverse()).slice(1));
    }
    done.push(ring);
  }
  return done;
}

/** Square metres inside a ring. */
const area = (ring) =>
  Math.abs(
    ring.reduce((sum, a, i) => {
      const b = ring[(i + 1) % ring.length];
      return sum + a[0] * b[1] - b[0] * a[1];
    }, 0) / 2,
  ) *
  69_400 *
  110_574;

const CLASSES = ["motorway", "trunk", "primary", "secondary", "tertiary", "unclassified"];
const feature = (type, coordinates, properties = {}) => ({
  type: "Feature",
  properties,
  geometry: { type, coordinates },
});
const collection = (features) => ({ type: "FeatureCollection", features });

const main = JSON.parse(
  gunzipSync(await readFile("../crates/roads/data/bristol.json.gz")),
).elements;
const roads = [...main, ...(await download("streets"))].map((way) => {
  const rank = CLASSES.indexOf(way.tags.highway.replace(/_link$/, ""));
  return feature("LineString", simplify(line(way.geometry), 4), {
    rank: rank < 0 ? CLASSES.length : rank,
  });
});

const water = [];
const park = [];
for (const element of await download("land")) {
  const [into, smallest] =
    element.tags.natural === "water"
      ? [water, 4000]
      : element.tags.leisure === "park"
        ? [park, 40_000]
        : [null, 0];
  if (!into) continue;
  for (const ring of rings(element)) {
    if (ring.length < 4 || area(ring) < smallest) continue;
    const half = ring.length >> 1;
    const thin = [
      ...simplify(ring.slice(0, half + 1), 5).slice(0, -1),
      ...simplify(ring.slice(half), 5),
    ];
    if (thin.length >= 4) into.push(feature("Polygon", [thin]));
  }
}

await writeFile(
  "public/map/city.json",
  JSON.stringify({ roads: collection(roads), water: collection(water), park: collection(park) }),
);
console.log(`${roads.length} roads, ${water.length} water, ${park.length} parks`);
