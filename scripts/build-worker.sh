#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../site"
worker-build --release --locked
