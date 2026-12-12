#!/usr/bin/env bash
# Builds this checkout into an image on Cloud Build and rolls the Cloud Run service to it.
#
#   infra/deploy.sh
#
# Run by a person from a checkout, or by .github/workflows/deploy.yml. Settings come from the
# environment, or from infra/.env when it exists.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
# shellcheck source=/dev/null
[ -f "$here/.env" ] && . "$here/.env"

: "${PROJECT_ID:?set PROJECT_ID (infra/.env)}"
: "${REGION:?set REGION (infra/.env)}"
SERVICE="${SERVICE:-botshot}"
REPOSITORY="${REPOSITORY:-$REGION-docker.pkg.dev/$PROJECT_ID/$SERVICE}"
BUILD_SERVICE_ACCOUNT="${BUILD_SERVICE_ACCOUNT:-$SERVICE-build@$PROJECT_ID.iam.gserviceaccount.com}"
BUILD_SOURCE_BUCKET="${BUILD_SOURCE_BUCKET:-$PROJECT_ID-build-src}"
# Cargo features of botshot-server, separated by spaces. Add `sandbox` for a service that
# should offer Coin Toss, the reference game, and replay its recorded runs.
SERVER_FEATURES="${SERVER_FEATURES:-mtx}"
SERVER_FEATURES="${SERVER_FEATURES//,/ }"

# The image is named after the commit. A checkout with uncommitted changes says so, in the tag
# and on the status page, so a test build is never mistaken for a commit.
revision="$(git -C "$root" rev-parse HEAD)"
tag="${revision:0:12}"
if [ -n "$(git -C "$root" status --porcelain)" ]; then
  revision="$revision-dirty"
  tag="$tag-dirty-$(date -u +%Y%m%d%H%M%S)"
fi
image="$REPOSITORY/server:$tag"

echo "== Building $image"
gcloud builds submit "$root" \
  --project "$PROJECT_ID" \
  --config "$here/cloudbuild.yaml" \
  --service-account "projects/$PROJECT_ID/serviceAccounts/$BUILD_SERVICE_ACCOUNT" \
  --gcs-source-staging-dir "gs://$BUILD_SOURCE_BUCKET/source" \
  --substitutions "_REPOSITORY=$REPOSITORY,_TAG=$tag,_REVISION=$revision,_SERVER_FEATURES=$SERVER_FEATURES"

echo "== Rolling $SERVICE to it"
gcloud run services update "$SERVICE" \
  --project "$PROJECT_ID" --region "$REGION" \
  --image "$image" --quiet

echo "== Live at"
gcloud run services describe "$SERVICE" \
  --project "$PROJECT_ID" --region "$REGION" --format 'value(status.url)'
