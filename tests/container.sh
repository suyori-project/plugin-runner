#!/usr/bin/env bash
# Exercise the exact production build, including its default configuration.
set -euo pipefail

cd "$(dirname "$0")/.."
runtime="${CONTAINER_RUNTIME:-docker}"
work=$(mktemp -d)
trap 'rm -f "$work/image"; rmdir "$work"' EXIT

"$runtime" build -f Dockerfile --iidfile "$work/image" .
image=$(cat "$work/image")
printf 'Production test image: %s\n' "$image"
python3 -B tests/container_runner.py "$image" --engine "$runtime"
