#!/usr/bin/env bash
# Job offline: strace -f -e trace=network of a scripted session; no connect to a
# non-local socket may appear.
# Usage: scripts/ci/offline.sh OUTPUT_DIR
# Evidence: PARTIAL (offline) until a CI run exists.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

out=${1:?usage: offline.sh OUTPUT_DIR}
mkdir -p -- "$out"
trace="$out/strace-network.log"
cli=$PWD/target/release/wordledger-cli
test -x "$cli"

profile=$(mktemp -d)
trap 'rm -rf -- "$profile"' EXIT
export XDG_DATA_HOME=$profile/data XDG_CONFIG_HOME=$profile/config XDG_CACHE_HOME=$profile/cache
export WORDLEDGER_DEV_PROFILE=ci-offline
export WL_OFFLINE_CLI=$cli

# A fresh profile denies the CLI: create its dataset and allow reads first.
cargo test -p wordledger-cli --locked --test offline_setup -- \
  --ignored --exact prepare_offline_profile

# strace follows every child (-f); only the network calls are recorded. The
# script is single-quoted on purpose: the inner shell expands the variable.
# shellcheck disable=SC2016
strace -f -e trace=network -o "$trace" bash -c '
  "$WL_OFFLINE_CLI" clients list --format json
  "$WL_OFFLINE_CLI" invoices list --format json
  "$WL_OFFLINE_CLI" jobs list --format json
'

python3 -I scripts/ci/offline_check.py "$trace" | tee "$out/offline-verdict.txt"
