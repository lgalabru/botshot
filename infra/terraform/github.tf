# Keyless deploys from GitHub Actions. Nothing here exists unless `github_repository` is set.
#
# GitHub signs a short-lived token for each workflow run. Google exchanges it for credentials of
# the deploy account below, but only when the token says it is this repository's main branch.
# No key is ever stored in GitHub.

locals {
  github = var.github_repository != "" ? { enabled = true } : {}
}

resource "google_iam_workload_identity_pool" "github" {
  for_each = local.github

  project                   = var.project_id
  workload_identity_pool_id = "github"
  display_name              = "GitHub Actions"

  depends_on = [google_project_service.enabled]
}

resource "google_iam_workload_identity_pool_provider" "github" {
  for_each = local.github

  project                            = var.project_id
  workload_identity_pool_id          = google_iam_workload_identity_pool.github["enabled"].workload_identity_pool_id
  workload_identity_pool_provider_id = "github-actions"
  display_name                       = "GitHub Actions"

  oidc {
    issuer_uri = "https://token.actions.githubusercontent.com"
  }

  attribute_mapping = {
    "google.subject"       = "assertion.sub"
    "attribute.repository" = "assertion.repository"
    "attribute.ref"        = "assertion.ref"
  }

  # Tokens from any other repository, from a pull request, or from another branch are refused
  # here, before any account is involved.
  attribute_condition = "assertion.repository == \"${var.github_repository}\" && assertion.ref == \"refs/heads/main\""
}

resource "google_service_account" "deploy" {
  for_each = local.github

  project      = var.project_id
  account_id   = "${var.service_name}-deploy"
  display_name = "botshot deploys from GitHub Actions"
}

resource "google_service_account_iam_member" "github_is_deploy" {
  for_each = local.github

  service_account_id = google_service_account.deploy["enabled"].name
  role               = "roles/iam.workloadIdentityUser"
  member             = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github["enabled"].name}/attribute.repository/${var.github_repository}"
}

# What a deploy does, and so what the deploy account may do: start a build as the build
# account, upload its source, and roll the service to the new image.

resource "google_project_iam_member" "deploy" {
  for_each = var.github_repository != "" ? toset([
    "roles/cloudbuild.builds.editor",
    "roles/serviceusage.serviceUsageConsumer",
    "roles/run.developer",
  ]) : toset([])

  project = var.project_id
  role    = each.value
  member  = google_service_account.deploy["enabled"].member
}

resource "google_storage_bucket_iam_member" "deploy_uploads_source" {
  for_each = local.github

  bucket = google_storage_bucket.build_source.name
  role   = "roles/storage.objectUser"
  member = google_service_account.deploy["enabled"].member
}

resource "google_artifact_registry_repository_iam_member" "deploy_reads_images" {
  for_each = local.github

  project    = var.project_id
  location   = google_artifact_registry_repository.images.location
  repository = google_artifact_registry_repository.images.name
  role       = "roles/artifactregistry.reader"
  member     = google_service_account.deploy["enabled"].member
}

resource "google_service_account_iam_member" "deploy_uses_build" {
  for_each = local.github

  service_account_id = google_service_account.build.name
  role               = "roles/iam.serviceAccountUser"
  member             = google_service_account.deploy["enabled"].member
}

resource "google_service_account_iam_member" "deploy_uses_run" {
  for_each = local.github

  service_account_id = google_service_account.run.name
  role               = "roles/iam.serviceAccountUser"
  member             = google_service_account.deploy["enabled"].member
}
