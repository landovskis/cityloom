#!/usr/bin/env python3
"""Writes Statistics Canada's census metropolitan areas (2021 Census, cartographic boundary file) as GeoJSON:
    python3 scripts/metro-boundaries.py regions/cma-2021.geojson
`just places metro-areas` clips each province's named places to them. Contains information licensed under the
Statistics Canada Open Licence. The same answer from StatCan gives the same bytes."""

import json
import sys
import urllib.parse
import urllib.request

SERVICE = "https://geo.statcan.gc.ca/geo_wa/rest/services/2021/Cartographic_boundary_files/MapServer/6/query"
# 41 areas, Ottawa-Gatineau in a part for each of its provinces.
RECORDS = 42
QUERY = {
    "where": "CMATYPE='B'",  # census metropolitan areas; the others are census agglomerations
    "outFields": "CMAUID,CMANAME,PRUID",
    "outSR": "4326",
    "maxAllowableOffset": "0.001",  # degrees: the outlines are simplified by about 100 m at most
    "geometryPrecision": "5",
    "f": "geojson",
}


def fetch():
    features = []
    while True:
        query = urllib.parse.urlencode(QUERY | {"resultOffset": len(features)})
        with urllib.request.urlopen(f"{SERVICE}?{query}", timeout=300) as answer:
            page = json.load(answer)
        if "error" in page:
            sys.exit(f"StatCan answered: {page['error']}")
        features += page["features"]
        more = page.get("exceededTransferLimit") or page.get("properties", {}).get("exceededTransferLimit")
        if not more or not page["features"]:
            return features


def main():
    if len(sys.argv) != 2:
        sys.exit(f"usage: {sys.argv[0]} OUT.geojson")
    features = fetch()
    if len(features) != RECORDS:
        sys.exit(f"expected {RECORDS} records, got {len(features)}")
    kept = [
        {
            "type": "Feature",
            "properties": {
                "cmauid": f["properties"]["CMAUID"],
                "name": f["properties"]["CMANAME"],
                "pruid": f["properties"]["PRUID"],
            },
            "geometry": f["geometry"],
        }
        for f in features
    ]
    kept.sort(key=lambda f: (f["properties"]["pruid"], f["properties"]["cmauid"]))
    lines = ",\n".join(json.dumps(f, ensure_ascii=False, separators=(",", ":")) for f in kept)
    with open(sys.argv[1], "w", encoding="utf-8") as out:
        out.write(f'{{"type":"FeatureCollection","features":[\n{lines}\n]}}\n')


if __name__ == "__main__":
    main()
