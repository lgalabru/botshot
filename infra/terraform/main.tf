data "google_project" "this" {
  project_id = var.project_id
}

locals {
  # Services beyond the few infra/bootstrap.sh turns on.
  services = [
    "run.googleapis.com",
    "artifactregistry.googleapis.com",
    "cloudbuild.googleapis.com",
    "iap.googleapis.com",
    "iamcredentials.googleapis.com",
    "sts.googleapis.com",
    "logging.googleapis.com",
  ]

  image_repository = "${var.region}-docker.pkg.dev/${var.project_id}/${google_artifact_registry_repository.images.repository_id}"

  # Google's own account for Identity-Aware Proxy in this project. bootstrap.sh creates it.
  iap_agent = "serviceAccount:service-${data.google_project.this.number}@gcp-sa-iap.iam.gserviceaccount.com"

  llm_on_vertex = var.llm != null && try(var.llm.auth, "") == "gcp"

  # The service's settings. Nothing here is a secret.
  env = merge(
    # Organizers are recognised by the address the sign-in proxy vouches for. Without the proxy
    # that header could be forged, so it is not used on a public service.
    var.public || length(var.admin_emails) == 0 ? {} : {
      BOTSHOT_ADMIN_EMAILS = join(",", var.admin_emails)
    },
    var.llm == null ? {} : {
      BOTSHOT_LLM_URL   = var.llm.url
      BOTSHOT_LLM_MODEL = var.llm.model
    },
    local.llm_on_vertex ? { BOTSHOT_LLM_AUTH = "gcp" } : {},
    # The instance's own disk is empty at every start; matches are kept in the bucket mounted
    # here and copied back.
    { BOTSHOT_ARCHIVE_DIR = local.archive_mount },
    var.mtx_max_arenas == null ? {} : { BOTSHOT_MTX_MAX_ARENAS = tostring(var.mtx_max_arenas) },
  )

  archive_mount = "/archive"
}

resource "google_project_service" "enabled" {
  for_each = toset(local.services)

  project            = var.project_id
  service            = each.value
  disable_on_destroy = false
}

# --- Images ---------------------------------------------------------------------------------

resource "google_artifact_registry_repository" "images" {
  project       = var.project_id
  location      = var.region
  repository_id = var.service_name
  format        = "DOCKER"
  description   = "botshot container images and their build cache"

  # Every deploy pushes an image. Keep the recent ones and let the rest go.
  cleanup_policies {
    id     = "keep-recent"
    action = "KEEP"
    most_recent_versions {
      keep_count = 10
    }
  }
  cleanup_policies {
    id     = "delete-old"
    action = "DELETE"
    condition {
      older_than = "14d"
    }
  }

  depends_on = [google_project_service.enabled]
}

# --- Building -------------------------------------------------------------------------------

# Cloud Build runs as this account, not as the project's broad default one.
resource "google_service_account" "build" {
  project      = var.project_id
  account_id   = "${var.service_name}-build"
  display_name = "botshot image builds"

  depends_on = [google_project_service.enabled]
}

resource "google_artifact_registry_repository_iam_member" "build_pushes" {
  project    = var.project_id
  location   = google_artifact_registry_repository.images.location
  repository = google_artifact_registry_repository.images.name
  role       = "roles/artifactregistry.writer"
  member     = google_service_account.build.member
}

resource "google_project_iam_member" "build_logs" {
  project = var.project_id
  role    = "roles/logging.logWriter"
  member  = google_service_account.build.member
}

# Where `gcloud builds submit` uploads the source it is about to build.
resource "google_storage_bucket" "build_source" {
  project                     = var.project_id
  name                        = "${var.project_id}-build-src"
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  force_destroy               = true

  lifecycle_rule {
    action {
      type = "Delete"
    }
    condition {
      age = 7
    }
  }
}

resource "google_storage_bucket_iam_member" "build_reads_source" {
  bucket = google_storage_bucket.build_source.name
  role   = "roles/storage.objectViewer"
  member = google_service_account.build.member
}

# --- Running --------------------------------------------------------------------------------

# The service's own identity. It may read and write the matches bucket, and call Vertex AI
# when the prompt model is served there. Nothing else.
resource "google_service_account" "run" {
  project      = var.project_id
  account_id   = "${var.service_name}-run"
  display_name = "botshot service"

  depends_on = [google_project_service.enabled]
}

resource "google_project_service" "vertex" {
  count = local.llm_on_vertex ? 1 : 0

  project            = var.project_id
  service            = "aiplatform.googleapis.com"
  disable_on_destroy = false
}

resource "google_project_iam_member" "run_calls_vertex" {
  count = local.llm_on_vertex ? 1 : 0

  project = var.project_id
  role    = "roles/aiplatform.user"
  member  = google_service_account.run.member

  depends_on = [google_project_service.vertex]
}

# Matches: their state, records and uploaded models. The service copies each match here after
# it changes and reads them back when an instance starts.
resource "google_storage_bucket" "matches" {
  project                     = var.project_id
  name                        = "${var.project_id}-matches"
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"

  # A mistaken overwrite or delete can be undone for a while.
  versioning {
    enabled = true
  }
  lifecycle_rule {
    action {
      type = "Delete"
    }
    condition {
      days_since_noncurrent_time = 14
      with_state                 = "ARCHIVED"
    }
  }
}

resource "google_storage_bucket_iam_member" "run_keeps_matches" {
  bucket = google_storage_bucket.matches.name
  role   = "roles/storage.objectUser"
  member = google_service_account.run.member
}

resource "google_cloud_run_v2_service" "server" {
  project  = var.project_id
  name     = var.service_name
  location = var.region

  ingress             = "INGRESS_TRAFFIC_ALL"
  iap_enabled         = !var.public
  deletion_protection = false

  template {
    service_account       = google_service_account.run.email
    execution_environment = "EXECUTION_ENVIRONMENT_GEN2"
    # The live feed is one long request per viewer. This is the longest Cloud Run allows; the
    # web app reconnects when it is cut.
    timeout = "3600s"

    scaling {
      min_instance_count = 0
      max_instance_count = var.max_instances
    }

    volumes {
      name = "matches"
      gcs {
        bucket    = google_storage_bucket.matches.name
        read_only = false
      }
    }

    containers {
      # Only used to create the service the first time. infra/deploy.sh rolls out real images,
      # and the lifecycle rule below stops Terraform from rolling them back.
      image = "us-docker.pkg.dev/cloudrun/container/hello"

      ports {
        container_port = 8080
      }

      resources {
        limits = {
          cpu    = var.cpu
          memory = var.memory
        }
        # Keep the CPU on between requests: a stage runs on the server's own clock, whether or
        # not anyone is watching. The instance still stops when it has been idle for a while.
        cpu_idle          = false
        startup_cpu_boost = true
      }

      dynamic "env" {
        for_each = local.env
        content {
          name  = env.key
          value = env.value
        }
      }

      volume_mounts {
        name       = "matches"
        mount_path = local.archive_mount
      }
    }
  }

  lifecycle {
    ignore_changes = [
      template[0].containers[0].image,
      template[0].labels,
      template[0].revision,
      client,
      client_version,
    ]
  }

  depends_on = [
    google_project_service.enabled,
    google_storage_bucket_iam_member.run_keeps_matches,
  ]
}

# --- Who may open the URL -------------------------------------------------------------------
#
# Default: Google sign-in in front of the service (Identity-Aware Proxy). Only the members
# listed may pass. The proxy then calls the service as its own account, which is the only
# caller Cloud Run itself accepts.

resource "google_cloud_run_v2_service_iam_member" "iap_invokes" {
  count = var.public ? 0 : 1

  project  = var.project_id
  location = google_cloud_run_v2_service.server.location
  name     = google_cloud_run_v2_service.server.name
  role     = "roles/run.invoker"
  member   = local.iap_agent
}

resource "google_iap_web_cloud_run_service_iam_member" "allowed" {
  for_each = var.public ? toset([]) : toset(var.allowed_members)

  project                = var.project_id
  location               = google_cloud_run_v2_service.server.location
  cloud_run_service_name = google_cloud_run_v2_service.server.name
  role                   = "roles/iap.httpsResourceAccessor"
  member                 = each.value
}

# The alternative, when `public` is set: anyone with the URL.
resource "google_cloud_run_v2_service_iam_member" "anyone_invokes" {
  count = var.public ? 1 : 0

  project  = var.project_id
  location = google_cloud_run_v2_service.server.location
  name     = google_cloud_run_v2_service.server.name
  role     = "roles/run.invoker"
  member   = "allUsers"
}
