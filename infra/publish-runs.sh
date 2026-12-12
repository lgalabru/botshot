#!/usr/bin/env bash
# Puts recorded harness runs on the deployed service, so they can be replayed there.
#
# The harness keeps each run's match in the layout the server restores from
# (runs/<game>/<stamp>/archive/matches/<match id>/). This copies those folders into the
# service's match bucket. The service reads the bucket when an instance starts, so the runs
# appear after the next deploy or restart.
#
#   infra/publish-runs.sh                # every run under runs/
#   infra/publish-runs.sh runs/burn_rate # only the runs under one folder
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
[ -f "$here/.env" ] && . "$here/.env"

: "${PROJECT_ID:?set PROJECT_ID (infra/.env)}"
MATCHES_BUCKET="${MATCHES_BUCKET:-$PROJECT_ID-matches}"
from="${1:-$root/runs}"

count=0
while IFS= read -r -d '' dir; do
  id="$(basename "$dir")"
  [ -f "$dir/match.json" ] || continue
  echo "== $id  ($(du -sh "$dir" | cut -f1))"
  gcloud storage rsync --recursive --project "$PROJECT_ID" "$dir" "gs://$MATCHES_BUCKET/matches/$id" >/dev/null
  count=$((count + 1))
done < <(find "$from" -type d -path '*/archive/matches/*' -mindepth 1 -maxdepth 6 -prune -print0)

echo "== Copied $count match(es). They load when the service next starts an instance."
