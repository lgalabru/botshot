variable "project_id" {
  description = "The Google Cloud project to deploy into. Created by infra/bootstrap.sh."
  type        = string
}

variable "region" {
  description = "Where the service, the image repository and the build bucket live."
  type        = string
}

variable "service_name" {
  description = "Name of the Cloud Run service, the image repository and the service accounts' prefix."
  type        = string
  default     = "botshot"
}

variable "allowed_members" {
  description = <<-EOT
    Who may open the service's URL, after signing in with Google. IAM member strings:
    "user:alice@example.com", "group:team@example.com", "domain:example.com".
    Ignored when `public` is true. People outside the project's own organization cannot be
    admitted this way without extra OAuth configuration.
  EOT
  type        = list(string)
  default     = []
}

variable "public" {
  description = "Open the URL to anyone, with no sign-in. Off by default: this is a test deployment."
  type        = bool
  default     = false
}

variable "cpu" {
  description = "CPUs per instance."
  type        = string
  default     = "2"
}

variable "memory" {
  description = <<-EOT
    Memory per instance. The data directory lives in it, and every MTX arena that is running
    takes about 1 GiB: allow 2 GiB plus 1 GiB for each of `mtx_max_arenas`.
  EOT
  type        = string
  default     = "4Gi"
}

variable "mtx_max_arenas" {
  description = <<-EOT
    The most MTX arenas the service runs at once (one per seat per run in a Fine Print heat).
    A heat needing more is refused when it is locked. Null leaves the server's default of 4,
    which needs more than the default memory: raise `memory` and `cpu` with it. Each arena
    uses most of a CPU while it steps.
  EOT
  type        = number
  default     = null
}

variable "max_instances" {
  description = "Upper limit on instances. One is enough for testing and caps the cost."
  type        = number
  default     = 1
}

variable "github_repository" {
  description = <<-EOT
    "owner/name" of the GitHub repository whose main branch may deploy, without keys, through
    workload identity federation. Empty (the default) creates none of that: deploys are then
    run by a person with infra/deploy.sh.
  EOT
  type        = string
  default     = ""
}

variable "admin_emails" {
  description = <<-EOT
    Addresses the service treats as organizers, read from the sign-in proxy's identity header.
    Only meaningful while `public` is false. Empty means everyone who passes the sign-in is an
    organizer.
  EOT
  type        = list(string)
  default     = []
}

variable "llm" {
  description = <<-EOT
    The language model behind Fine Print prompts: any OpenAI-compatible chat-completions
    endpoint. `url` is the base URL ending in /v1 (or Vertex AI's .../endpoints/openapi).
    `auth = "gcp"` signs requests as the service's own account, which is how an open model on
    Vertex AI is called; it also grants that account permission to call Vertex AI.
    Leave null to run with the test model only. A key, if the endpoint needs one, is not set
    here: it belongs in Secret Manager.
  EOT
  type = object({
    url   = string
    model = string
    auth  = optional(string, "")
  })
  default = null
}

