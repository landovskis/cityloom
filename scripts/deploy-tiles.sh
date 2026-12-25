#!/bin/sh
# The middle of a deploy: takes the cities' tiles and the places out of STAGE, which scripts/deploy-build.sh filled,
# and has its Dockerfile copy them from container images instead. Railway refuses an upload of three cities' tiles
# (413, 218 MB); the places of the metropolitan areas are 144 MB compressed.
#   scripts/deploy-tiles.sh STAGE
# Each city's folder (web/data/metro, web/data/metro-<id>) and places/ is an image of its files alone, named by a hash
# of them, so what has not changed is not published again. It needs docker with buildx and, to publish, a login to the
# registry that may write packages: `docker login ghcr.io`, or GHCR_USER and GHCR_TOKEN. The images must be public:
# Railway pulls them without an account. Like the upload, it runs nothing from STAGE.
set -eu
[ "$#" -eq 1 ] || { echo "usage: $0 STAGE (a folder scripts/deploy-build.sh filled)" >&2; exit 2; }
stage=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
images=${TILES_IMAGES:-ghcr.io/landovskis/cityloom-tiles}
marker='# scripts/deploy-tiles.sh'
grep -q "^$marker" "$stage/Dockerfile" || { echo "$1/Dockerfile has no line '$marker' to copy the tiles at" >&2; exit 2; }
[ -n "$(find "$stage/web/data" -path '*/metro*/index.json' 2>/dev/null)" ] || { echo "$1 has no tiles in web/data" >&2; exit 2; }
[ -f "$stage/places/places.json" ] && [ -d "$stage/places/cuts" ] || { echo "$1 has no places in places/" >&2; exit 2; }

work=$(mktemp -d)
registry=
trap '[ -z "$registry" ] || docker logout "$registry" >/dev/null; rm -rf "$work"' EXIT
if [ -n "${GHCR_TOKEN:-}" ]; then
  registry=${images%%/*}
  printf '%s' "$GHCR_TOKEN" | docker login "$registry" --username "$GHCR_USER" --password-stdin
  unset GHCR_TOKEN
fi

publish() { # REF FOLDER DESCRIPTION
  publish_ref=$1
  publish_folder=$2
  publish_description=$3
  printf 'FROM scratch\nCOPY . /\n' | docker buildx build --platform linux/amd64 --provenance=false --push \
    --label org.opencontainers.image.source=https://github.com/landovskis/cityloom \
    --label org.opencontainers.image.description="$publish_description" \
    --label org.opencontainers.image.licenses=ODbL-1.0 \
    --file - --tag "$publish_ref" "$publish_folder"
}
digest() { # REF
  digest_ref=$1
  docker buildx imagetools inspect "$digest_ref" --format '{{.Manifest.Digest}}' 2>/dev/null
}

: > "$work/copies"
# Publishes FOLDER, unless it already is, and notes the line that copies it to DEST in the image.
image() { # NAME FOLDER DEST DESCRIPTION
  image_name=$1
  image_folder=$2
  image_dest=$3
  image_description=$4
  hash=$(cd "$image_folder" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 | shasum -a 256 | cut -d' ' -f1)
  ref="$images:$image_name-$hash"
  if sum=$(digest "$ref"); then
    echo "$image_name: already published"
  else
    echo "$image_name: publishing $ref"
    # Three attempts, after 10 and 20 s.
    for pause in 10 20 0; do
      publish "$ref" "$image_folder" "$image_description" && break
      [ "$pause" -gt 0 ] || { echo "$image_name could not be published" >&2; exit 1; }
      sleep "$pause"
    done
    sum=$(digest "$ref") || { echo "$ref was published and cannot be read back" >&2; exit 1; }
  fi
  echo "COPY --from=$ref@$sum / $image_dest" >> "$work/copies"
}

for folder in "$stage"/web/data/metro*/; do
  folder=${folder%/}
  name=$(basename "$folder")
  image "$name" "$folder" "web/data/$name/" "CityLoom's map tiles, made from OpenStreetMap data"
done
image places "$stage/places" places/ "CityLoom's places and the roads near each, from OpenStreetMap data and Statistics Canada's boundaries"

# Every image is published before this, so a new package is made public once. An empty configuration has no login.
mkdir "$work/no-login"
sed 's/^COPY --from=\([^ ]*\) .*/\1/' "$work/copies" | while read -r ref; do
  DOCKER_CONFIG="$work/no-login" docker manifest inspect "$ref" >/dev/null || {
    echo "$ref cannot be pulled without an account, as Railway pulls it (the reason is above)." >&2
    echo "GitHub makes a new package private. If it is, make it public, once, then run the deploy job again:" >&2
    echo "https://github.com/orgs/landovskis/packages/container/cityloom-tiles/settings" >&2
    exit 1
  }
done

sed "/^$(printf '%s' "$marker" | sed 's|/|\\/|g')/r $work/copies" "$stage/Dockerfile" > "$work/Dockerfile"
cp "$work/Dockerfile" "$stage/Dockerfile"
rm -rf "$stage"/web/data/metro*/ "$stage/places"
