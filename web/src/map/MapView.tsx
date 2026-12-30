"use client";

import type {
  AllPaintProperties,
  GeoJSONSource,
  Map,
  Marker,
  StyleSpecification,
} from "maplibre-gl";
import { useEffect, useRef, useState } from "react";

import type { Shape } from "./roads";

export type Line = { shape: Shape; kind: "route" | "changed" };
export type Dot = {
  id: string;
  at: [number, number];
  kind: "planned" | "done" | "changed" | "late" | "missed";
  picked: boolean;
};
export type Van = { initial: string; name: string; at: [number, number]; off: boolean };

type Props = {
  label: string;
  lines: Line[];
  dots: Dot[];
  vans: Van[];
  /** South-west and north-east corners to keep in view. */
  bounds: [[number, number], [number, number]] | null;
  onPick?: (job: string) => void;
};

const CENTRE: [number, number] = [-2.595, 51.46];
/** Road widths by class, motorway first, at the zoom the city fills. */
const WIDTHS = [4, 4, 3.4, 3, 2.2, 1.6, 0.9];

const features = (list: { geometry: GeoJSON.Geometry; properties: object }[]) => ({
  type: "FeatureCollection" as const,
  features: list.map((f) => ({ type: "Feature" as const, ...f })),
});

const lineData = (lines: Line[]) =>
  features(
    lines.map((l) => ({
      geometry: { type: "LineString", coordinates: l.shape },
      properties: { kind: l.kind },
    })),
  );

const dotData = (dots: Dot[]) =>
  features(
    dots.map((d) => ({
      geometry: { type: "Point", coordinates: d.at },
      properties: { id: d.id, kind: d.kind, picked: d.picked },
    })),
  );

/** The colours in use now, as the map needs them written out. */
function colours(near: HTMLElement) {
  const probe = document.createElement("i");
  near.append(probe);
  const read = (name: string) => {
    probe.style.color = `var(--${name})`;
    return getComputedStyle(probe).color;
  };
  const names = ["land", "park", "water", "road", "road-main", "road-case", "ink", "paper"];
  const found = Object.fromEntries(
    [...names, "done", "changed", "problem"].map((n) => [n, read(n)]),
  );
  probe.remove();
  return found;
}

function style(c: Record<string, string>, data: CityData): StyleSpecification {
  const width = (rank: number, extra: number) =>
    [
      "interpolate",
      ["exponential", 1.6],
      ["zoom"],
      11,
      WIDTHS[rank] * 0.6 + extra,
      16,
      WIDTHS[rank] * 4 + extra,
    ] as unknown as number;
  const road = (rank: number, casing: boolean) => ({
    id: `road-${rank}${casing ? "-case" : ""}`,
    type: "line" as const,
    source: "roads",
    filter: ["==", ["get", "rank"], rank] as ["==", ["get", string], number],
    layout: { "line-cap": "round" as const, "line-join": "round" as const },
    paint: {
      "line-color": casing ? c["road-case"] : c[rank < 3 ? "road-main" : "road"],
      "line-width": width(rank, casing ? 1.6 : 0),
    },
  });
  const ranks = WIDTHS.map((_, i) => i).reverse();
  const drive = (id: string, kind: string, colour: string, size: number) => ({
    id,
    type: "line" as const,
    source: "drives",
    filter: ["==", ["get", "kind"], kind] as ["==", ["get", string], string],
    layout: { "line-cap": "round" as const, "line-join": "round" as const },
    paint: { "line-color": colour, "line-width": size },
  });
  const byKind = [
    "match",
    ["get", "kind"],
    "changed",
    c.changed,
    ["late", "missed"],
    c.problem,
    "done",
    c.done,
    c.ink,
  ] as unknown as string;
  const picked = (yes: number, no: number) =>
    ["case", ["get", "picked"], yes, no] as unknown as number;

  return {
    version: 8,
    sources: {
      water: { type: "geojson", data: data.water },
      park: { type: "geojson", data: data.park },
      roads: { type: "geojson", data: data.roads },
      drives: { type: "geojson", data: features([]) },
      visits: { type: "geojson", data: features([]) },
    },
    layers: [
      { id: "land", type: "background", paint: { "background-color": c.land } },
      { id: "park", type: "fill", source: "park", paint: { "fill-color": c.park } },
      { id: "water", type: "fill", source: "water", paint: { "fill-color": c.water } },
      ...ranks.map((r) => road(r, true)),
      ...ranks.map((r) => road(r, false)),
      drive("route", "route", c.ink, 3.5),
      drive("changed-case", "changed", "#121412", 7),
      drive("changed", "changed", c.changed, 4),
      {
        id: "visits",
        type: "circle",
        source: "visits",
        paint: {
          "circle-color": byKind,
          "circle-radius": [
            "case",
            ["get", "picked"],
            9,
            ["match", ["get", "kind"], ["changed", "late", "missed"], 6.5, 4],
          ],
          "circle-stroke-color": [
            "match",
            ["get", "kind"],
            "changed",
            "#121412",
            c.paper,
          ] as unknown as string,
          "circle-stroke-width": picked(2.5, 1.5),
        },
      },
    ],
  };
}

type CityData = Record<"roads" | "water" | "park", GeoJSON.FeatureCollection>;

let city: Promise<CityData> | null = null;
function loadCity(): Promise<CityData> {
  city ??= fetch("/map/city.json").then((response) => {
    if (!response.ok) throw new Error("no map");
    return response.json() as Promise<CityData>;
  });
  return city.catch((error) => {
    city = null;
    throw error;
  });
}

function fit(map: Map, bounds: NonNullable<Props["bounds"]>) {
  // More room at the bottom, where the legend is.
  map.fitBounds(bounds, { padding: { top: 28, right: 28, bottom: 46, left: 28 }, animate: false, maxZoom: 15.5 });
}

export function MapView({ label, lines, dots, vans, bounds, onPick }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [map, setMap] = useState<Map | null>(null);
  const [failed, setFailed] = useState(false);
  const markers = useRef<Marker[]>([]);
  const library = useRef<typeof import("maplibre-gl") | null>(null);
  const pick = useRef(onPick);
  const view = useRef(bounds);
  useEffect(() => {
    pick.current = onPick;
    view.current = bounds;
  });

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    let made: Map | null = null;
    let left = false;
    const scheme = window.matchMedia("(prefers-color-scheme: dark)");
    let repaint = () => {};

    Promise.all([import("maplibre-gl"), loadCity()]).then(([gl, data]) => {
      if (left) return;
      library.current = gl;
      gl.setWorkerUrl("/map/maplibre/maplibre-gl-worker.mjs");
      try {
        made = new gl.Map({
          container: element,
          style: style(colours(element), data),
          center: CENTRE,
          zoom: 12,
          attributionControl: false,
          dragRotate: false,
          pitchWithRotate: false,
          // A page is scrolled past the map far more often than it is zoomed.
          cooperativeGestures: true,
        });
      } catch {
        setFailed(true);
        return;
      }
      made.touchZoomRotate.disableRotation();
      made.on("click", "visits", (event) => {
        const id = event.features?.[0]?.properties.id;
        if (id !== undefined) pick.current?.(String(id));
      });
      made.on("mouseenter", "visits", () => {
        if (pick.current) made!.getCanvas().style.cursor = "pointer";
      });
      made.on("mouseleave", "visits", () => (made!.getCanvas().style.cursor = ""));
      made.once("load", () => {
        if (!left) setMap(made);
      });
      // Only the colours change, so the roads are not loaded a second time.
      repaint = () => {
        for (const layer of style(colours(element), data).layers) {
          for (const [name, value] of Object.entries(layer.paint ?? {})) {
            made?.setPaintProperty(layer.id, name as keyof AllPaintProperties, value);
          }
        }
      };
      scheme.addEventListener("change", repaint);
    }, () => setFailed(true));

    const resized = new ResizeObserver(() => {
      made?.resize();
      if (made && view.current) fit(made, view.current);
    });
    resized.observe(element);
    return () => {
      left = true;
      resized.disconnect();
      scheme.removeEventListener("change", repaint);
      made?.remove();
      setMap(null);
    };
  }, []);

  useEffect(() => {
    map?.getSource<GeoJSONSource>("drives")?.setData(lineData(lines));
  }, [map, lines]);

  useEffect(() => {
    map?.getSource<GeoJSONSource>("visits")?.setData(dotData(dots));
  }, [map, dots]);

  useEffect(() => {
    const gl = library.current;
    if (!map || !gl) return;
    // Markers are moved rather than remade, as the vans move many times a second.
    while (markers.current.length > vans.length) markers.current.pop()!.remove();
    vans.forEach((van, i) => {
      let marker = markers.current[i];
      if (!marker) {
        const element = document.createElement("span");
        marker = markers.current[i] = new gl.Marker({ element }).setLngLat(van.at).addTo(map);
      }
      const element = marker.getElement();
      element.classList.add("van");
      element.classList.toggle("off", van.off);
      if (element.textContent !== van.initial) element.textContent = van.initial;
      element.title = van.name;
      marker.setLngLat(van.at);
    });
  }, [map, vans]);

  useEffect(
    () => () => {
      markers.current = [];
    },
    [],
  );

  // Refit only when what should be in view changes, not on every new day.
  const key = bounds?.flat().join();
  useEffect(() => {
    if (map && view.current) fit(map, view.current);
  }, [map, key]);

  return (
    <div className="map" role="region" aria-label={label} data-ready={map ? "" : undefined}>
      <div ref={box} />
      {failed ? (
        <p>The map cannot be drawn in this browser. Everything else works.</p>
      ) : map ? null : (
        <p>Drawing the map.</p>
      )}
    </div>
  );
}
