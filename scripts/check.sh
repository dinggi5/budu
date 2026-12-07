#!/usr/bin/env bash
# 크로스플랫폼 본체(`scripts/check.mjs`)의 셸 래퍼.
set -euo pipefail
exec node "$(dirname "$0")/check.mjs" "$@"
