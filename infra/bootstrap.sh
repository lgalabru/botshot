#!/usr/bin/env bash
# One-time setup for a botshot deployment. Safe to run again: every step checks first.
#
# Creates the Google Cloud project (if missing), links billing, turns on the few services
# Terraform needs before it can manage the rest, creates the sign-in proxy's identity, and
# creates the bucket that holds Terraform's state. Everything else is in infra/terraform.
#
# Reads its settings from infra/.env (see infra/.env.example).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=/dev/null
[ -f "$here/.env" ] && . "$here/.env"

: "${PROJECT_ID:?set PROJECT_ID in infra/.env}"
: "${REGION:?set REGION in infra/.env}"
PROJECT_NAME="${PROJECT_NAME:-botshot}"
STATE_BUCKET="${STATE_BUCKET:-${PROJECT_ID}-tfstate}"

say() { printf '\n== %s\n' "$*"; }

say "Project $PROJECT_ID"
if gcloud projects describe "$PROJECT_ID" --format='value(projectId)' >/dev/null 2>&1; then
  echo "exists"
else
  : "${ORG_ID:?set ORG_ID in infra/.env to create the project}"
  gcloud projects create "$PROJECT_ID" --organization="$ORG_ID" --name="$PROJECT_NAME" \
    --no-enable-cloud-apis
fi

say "Billing"
if [ "$(gcloud billing projects describe "$PROJECT_ID" --format='value(billingEnabled)')" = "True" ]; then
  echo "already linked"
else
  : "${BILLING_ACCOUNT:?set BILLING_ACCOUNT in infra/.env to link billing}"
  gcloud billing projects link "$PROJECT_ID" --billing-account="$BILLING_ACCOUNT" \
    --format='value(billingAccountName)'
fi

say "Base services"
gcloud services enable --project="$PROJECT_ID" \
  cloudresourcemanager.googleapis.com \
  serviceusage.googleapis.com \
  iam.googleapis.com \
  iap.googleapis.com \
  storage.googleapis.com

say "Sign-in proxy identity"
# Google's own account for Identity-Aware Proxy in this project. Terraform lets it call the
# service; Terraform's provider cannot create it.
gcloud beta services identity create --service=iap.googleapis.com --project="$PROJECT_ID" 2>&1 | tail -1

say "Terraform state bucket gs://$STATE_BUCKET"
if gcloud storage buckets describe "gs://$STATE_BUCKET" --project="$PROJECT_ID" >/dev/null 2>&1; then
  echo "exists"
else
  gcloud storage buckets create "gs://$STATE_BUCKET" --project="$PROJECT_ID" \
    --location="$REGION" --uniform-bucket-level-access --public-access-prevention
  gcloud storage buckets update "gs://$STATE_BUCKET" --versioning
fi

say "Done. Next: infra/README.md, \"First deployment\"."
