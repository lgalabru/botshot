output "service_url" {
  description = "Where the service answers."
  value       = google_cloud_run_v2_service.server.uri
}

output "image_repository" {
  description = "Where images are pushed. infra/deploy.sh reads this."
  value       = local.image_repository
}

output "build_service_account" {
  value = google_service_account.build.email
}

output "build_source_bucket" {
  value = google_storage_bucket.build_source.name
}

output "access" {
  description = "Who can open the URL."
  value       = var.public ? "anyone with the URL" : "Google sign-in: ${join(", ", var.allowed_members)}"
}

output "github_workload_identity_provider" {
  description = "Set as the GitHub repository variable GCP_WORKLOAD_IDENTITY_PROVIDER. Null unless github_repository is set."
  value       = one(values(google_iam_workload_identity_pool_provider.github)[*].name)
}

output "github_deploy_service_account" {
  description = "Set as the GitHub repository variable GCP_DEPLOY_SERVICE_ACCOUNT. Null unless github_repository is set."
  value       = one(values(google_service_account.deploy)[*].email)
}
