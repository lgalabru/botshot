#!/usr/bin/env bash
# Runs Terraform for this deployment, signed in as whoever is signed in to gcloud.
#
#   infra/tf.sh plan
#   infra/tf.sh apply
#
# Settings come from infra/.env and infra/terraform/terraform.tfvars (both git-ignored).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=/dev/null
[ -f "$here/.env" ] && . "$here/.env"
: "${PROJECT_ID:?set PROJECT_ID in infra/.env}"

cd "$here/terraform"
[ -f terraform.tfvars ] || {
  echo "infra/terraform/terraform.tfvars is missing: copy terraform.tfvars.example and fill it in" >&2
  exit 1
}

# A one-hour token from the gcloud login, so no separate application-default login is needed.
GOOGLE_OAUTH_ACCESS_TOKEN="$(gcloud auth print-access-token)"
export GOOGLE_OAUTH_ACCESS_TOKEN

terraform init -input=false -backend-config="bucket=${STATE_BUCKET:-${PROJECT_ID}-tfstate}" >/dev/null
exec terraform "$@"
