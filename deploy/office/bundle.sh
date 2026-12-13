#!/usr/bin/env bash
# 📦 Makes an offline bundle for a court Docker host that can't pull from ghcr.io or Docker Hub:
# both images (saved with `docker save`), the stack files, and checksums.
#
#   deploy/office/bundle.sh [image]        default image: ghcr.io/imcmurray/openboard-server:latest
#
# Writes deploy/office/dist/openboard-office-<date>-<digest>.tar.gz. On the court host:
#   tar xzf openboard-office-*.tar.gz && cd openboard-office-* && sha256sum -c SHA256SUMS
#   gunzip -c images.tar.gz | docker load
# then follow README.md from "Configure".
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
image=${1:-ghcr.io/imcmurray/openboard-server:latest}
caddy=$(sed -n 's/^ *image: \(caddy:.*\)$/\1/p' "$here/compose.yaml")
[ -n "$caddy" ] || { echo "No caddy image in compose.yaml" >&2; exit 1; }

docker pull --platform linux/amd64 "$image"
docker pull --platform linux/amd64 "$caddy"
digest=$(docker image inspect --format '{{index .RepoDigests 0}}' "$image")
short=${digest##*sha256:}
short=${short:0:12}

name="openboard-office-$(date +%Y-%m-%d)-$short"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
out="$work/$name"
mkdir -p "$out/certs"

# `docker load` doesn't always keep registry digests, so the bundle pins a local tag instead.
local_tag="openboard-server:bundle-$short"
docker tag "$image" "$local_tag"
docker save "$local_tag" "$caddy" | gzip -6 > "$out/images.tar.gz"
cp "$here/compose.yaml" "$here/Caddyfile" "$here/.env.example" "$here/team.example.json" "$here/make-team.sh" "$here/README.md" "$out/"
touch "$out/certs/.keep"
# The bundle carries the exact image it was made from, so pin it.
sed -i "s|^# OPENBOARD_IMAGE=.*|OPENBOARD_IMAGE=$local_tag|" "$out/.env.example"
image_id=$(docker image inspect --format '{{.Id}}' "$image")
printf 'tag:    %s\nfrom:   %s\nid:     %s\ncaddy:  %s\n' "$local_tag" "$digest" "$image_id" "$caddy" > "$out/IMAGE-DIGEST"
(cd "$out" && sha256sum images.tar.gz compose.yaml Caddyfile .env.example team.example.json make-team.sh README.md IMAGE-DIGEST > SHA256SUMS)

mkdir -p "$here/dist"
tar -C "$work" -czf "$here/dist/$name.tar.gz" "$name"
echo "Wrote $here/dist/$name.tar.gz"
echo "OpenBoard image: $digest"
