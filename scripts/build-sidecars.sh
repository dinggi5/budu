#!/usr/bin/env bash
# 크로스플랫폼 본체(`scripts/build-sidecars.mjs`)의 셸 래퍼 — release.sh 등 기존 호출 호환용.
set -euo pipefail
exec node "$(dirname "$0")/build-sidecars.mjs" "$@"
