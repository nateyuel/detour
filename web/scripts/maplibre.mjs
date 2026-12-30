// MapLibre runs its tile work in a worker it cannot find inside a bundle, so the
// file is served as it is.

import { copyFile, mkdir } from "node:fs/promises";

const file = "maplibre-gl-worker.mjs";
await mkdir("public/map/maplibre", { recursive: true });
await copyFile(`node_modules/maplibre-gl/dist/${file}`, `public/map/maplibre/${file}`);
