# Deployment

How botshot is deployed to Google Cloud, and how to do it again.

What is deployed is `botshot-server` as a test service: the web app, the API behind it, and the
match engine, in one container. It is built with MTX linked in, so Fine Print can run on real
MTX sessions as well as on the practice market. It is a test deployment: one instance, play
money, no sandbox around uploaded models. See [docs/api.md](../docs/api.md) for what the service
does and [docs/architecture.md](../docs/architecture.md#11-milestones) for what comes next.

## What exists in the project

| Piece | What it is | Defined in |
| --- | --- | --- |
| Project, billing, Terraform state bucket | One-time setup | [bootstrap.sh](bootstrap.sh) |
| Cloud Run service `botshot` | The running service: at most one instance, none when idle. 2 CPU and 4 GiB unless `terraform.tfvars` says otherwise | [terraform/main.tf](terraform/main.tf) |
| Bucket `<project>-matches` | Where matches are kept between instances, mounted into the service at `/archive` | [terraform/main.tf](terraform/main.tf) |
| Sign-in in front of the URL | Google's Identity-Aware Proxy: only listed people get through | [terraform/main.tf](terraform/main.tf) |
| Artifact Registry repository `botshot` | Images, and the build's compile cache | [terraform/main.tf](terraform/main.tf) |
| Build account and source bucket | What Cloud Build runs as, and where source is uploaded | [terraform/main.tf](terraform/main.tf) |
| Service account for the service | The service's own identity. It may read and write the matches bucket, and call Vertex AI when the prompt model is set to one there | [terraform/main.tf](terraform/main.tf) |
| Keyless deploys from GitHub Actions | Off by default | [terraform/github.tf](terraform/github.tf) |

No project name, account or address is written in the repository. They live in two git-ignored
files, `infra/.env` and `infra/terraform/terraform.tfvars`, and in Terraform's state.

## Deploying a change

```
infra/deploy.sh
```

This uploads the checkout, builds the image on Cloud Build, pushes it, and rolls the service to
it. It prints the service's URL at the end. The image is named after the commit; a checkout with
uncommitted changes is marked as such in the tag and on the status page.

A first build compiles MTX's whole dependency tree, about a thousand crates: such a deploy
took nine to ten minutes end to end on the 32-CPU build machine. Later builds reuse those layers
from a cache stored beside the image, until `Cargo.lock` or a crate manifest changes: those
deploys took three to four minutes.

The server is built with its `mtx` feature. `SERVER_FEATURES="mtx sandbox"` in `infra/.env`
adds Coin Toss, the reference game. A test service that shows recorded Coin Toss runs needs it:
a server built without a game answers "This server does not run sandbox" where a match's page
needs the game itself. Changing the features recompiles everything once.

## Putting recorded runs on the service

The [harness](../apps/harness/README.md) records whole matches locally. To replay them on the
deployed service:

```
infra/publish-runs.sh     # copies every run's match into the service's match bucket
infra/deploy.sh           # a new instance reads the bucket when it starts
```

Each run folder holds its match in the layout the server restores from, so nothing is converted.
The runs then appear on the service's "Recorded runs" page with their replay and their video.
The model key the harness used is not part of a run and is not on the service.

To try the image without deploying:

```
docker build -f infra/Dockerfile -t botshot-server .
docker run --rm -p 8080:8080 botshot-server
```

Run like that, anyone who can reach the port is an organizer; add
`-e BOTSHOT_ADMIN_KEY=<a key>` to ask for one. `--build-arg SERVER_FEATURES=` builds without
MTX: a much smaller build, with the practice market only.

## What the image holds

- The server, built with its `mtx` feature.
- The web app, served by the server. Bun installs its packages and starts the build; the image
  has Node as well so that Vite runs under Node, because Vite under Bun's own runtime crashed at
  the end of some builds.
- MTX's snapshots and the scenario files botshot offers, copied during the build from cargo's
  checkout of the pinned MTX revision. They are in the image, which is private, and not in
  this repository, which is public: MTX has no licence file.

## Matches and restarts

A Cloud Run instance's disk is memory, and it is empty every time an instance starts: after a
deploy, or after about a quarter of an hour with nobody connected. The service therefore copies
each match to the matches bucket shortly after every change, and a new instance copies them
back before it serves anything. Media (a run's video and poster) is not copied back: it would
fill the instance's memory, so it is read from the bucket when somebody plays it.

- A match that was finished, waiting or between stages comes back as it was.
- A stage that was live when the instance stopped is void: the match comes back `locked`, ready
  to start that stage again, with a ruling in its record.
- Changes from the last second or so before an instance is killed without warning can be lost.
  A normal stop (a deploy, scaling to zero) waits for the copy.
- The bucket keeps replaced and deleted files for 14 days.

Keep `max_instances` at 1. The bucket is a backup for one server, not storage two can share.

## Organizers

Everyone who gets through the sign-in can watch and can join a match with its code. Organizers
are the addresses in `admin_emails` in `terraform.tfvars`; the service reads who is signed in
from the header the sign-in proxy adds. Leave `admin_emails` empty and everyone who signs in is
an organizer.

When the service is public (`public = true`) there is no proxy to vouch for anyone, so that
setting is not applied and **everyone is an organizer**. Do not make it public as it stands:
give the service an organizer key first (`BOTSHOT_ADMIN_KEY`, from Secret Manager), which is
not wired into the Terraform here yet.

## The model behind Fine Print

Without one, Fine Print offers only the test model, which ignores prompts and answers at
random. Set `llm` in `terraform.tfvars` to any OpenAI-compatible endpoint. For an open model
served by Vertex AI, `auth = "gcp"` signs requests as the service's own account and grants it
permission to call Vertex AI; the model itself must first be enabled once, by hand, on its page
in Vertex AI's Model Garden. **This has not been tried against a real endpoint yet.**

## MTX matches and instance size

Every MTX arena is its own copy of the simulated chain: just under 1 GiB of memory, and most of
a CPU while it steps. A Fine Print heat needs one arena per run of every seat, baselines
included. Set `mtx_max_arenas`, and size the instance for it: 2 GiB plus 1 GiB per arena, and
about one CPU for every two arenas at one step a second. A heat that needs more arenas than
the limit is refused when the organizer locks it, with the reason shown.

Five arenas (two teams and the three baselines, one run each) ran a 60-step heat in the
container with 4 CPUs and 8 GiB, peaking at 4.75 GiB.

## Who can open the URL

By default the URL is behind Google sign-in. Whoever is listed in `allowed_members` in
`terraform.tfvars` may pass; everyone else is turned away after signing in.

- **Add a person or a group:** add `"user:someone@example.com"` or `"group:team@example.com"`,
  or a whole domain with `"domain:example.com"`, then `infra/tf.sh apply`.
- **People outside the project's own organization** cannot be admitted this way without extra
  OAuth configuration.
- **Open it to anyone:** set `public = true`, then `infra/tf.sh apply`. This removes the sign-in.
  Do it knowingly: the service is unfinished and every request costs something.
- **Scripts.** The sign-in is built for browsers. A plain `gcloud auth print-identity-token` is
  refused. For now, test from a browser, or run the image locally.

## First deployment, from nothing

Needs `gcloud` (signed in), `terraform` 1.9 or later, and permission to create a project and
attach billing.

1. Copy `infra/.env.example` to `infra/.env` and fill it in. Project IDs are global, so the
   name you want may be taken.
2. `infra/bootstrap.sh` creates the project, links billing, turns on the base services, creates
   the sign-in proxy's identity and the Terraform state bucket. It is safe to run again.
3. Copy `infra/terraform/terraform.tfvars.example` to `terraform.tfvars` and fill it in.
4. `infra/tf.sh apply` creates everything in the table above. The service starts on Google's
   placeholder image.
5. `infra/deploy.sh` replaces the placeholder with the real image.

`infra/tf.sh` is Terraform with two things done for you: it points at the state bucket, and it
signs in as whoever is signed in to `gcloud`.

Terraform owns the service's settings (size, scaling, access) but not which image it runs.
`deploy.sh` owns the image. So `infra/tf.sh apply` never rolls a deploy back.

## Deploys from GitHub Actions

[.github/workflows/deploy.yml](../.github/workflows/deploy.yml) runs the same `deploy.sh` on
every push to `main`. It does nothing until it is switched on, and **it has not been run yet**:
the workflow and the Terraform behind it are written and validated, not exercised.

To switch it on:

1. Set `github_repository = "owner/name"` in `terraform.tfvars` and run `infra/tf.sh apply`.
   This creates a deploy account and tells Google to accept GitHub's short-lived tokens for it,
   only from that repository's `main` branch. No key is stored in GitHub.
2. Set four repository variables (not secrets) in GitHub: `GCP_PROJECT_ID`, `GCP_REGION`,
   `GCP_WORKLOAD_IDENTITY_PROVIDER` and `GCP_DEPLOY_SERVICE_ACCOUNT`. The last two are printed
   by `infra/tf.sh output`.
3. Push to `main`, or run the workflow by hand from the Actions tab.

On a public repository the workflow's log is public, and it shows the project name and the
service's URL.

## Cost

The service keeps no instance running when nobody is using it, and is capped at one instance,
so an idle test deployment costs close to nothing. What does cost money:

- **The instance while it is up.** Its CPU stays on between requests, because a match runs on
  the server's own clock. It is billed for its whole size from the first request until about
  a quarter of an hour after the last connection closes. An open browser tab on a match keeps
  a connection, and so keeps the instance up.
- Each cold build: a few minutes of a 32-CPU machine.
- Stored images (the ten most recent are kept, older ones are deleted after 14 days) and the
  matches bucket, which is small.

## What this does not cover yet

- **More than one instance, or matches larger than one instance.** Arenas run inside the
  service. A full-size Fine Print field on MTX needs machines of its own for the arenas.
- **The hosted model plane.** No GPU and no model server: the prompt model is whatever endpoint
  `llm` names.
- **A sandbox for uploaded models.** Stop Hunt models run inside the service's own process.
  Only let people you trust upload them.
- **Secrets.** There are none yet. When there are (an organizer key, a model key), they belong
  in Secret Manager, not in this repository or in `terraform.tfvars`.
- **Monitoring and alerts.** Cloud Run's own logs and metrics only.
- **A domain name.** The service answers on its `run.app` address.

## Removing it

`infra/tf.sh destroy` removes everything Terraform created. The project itself, its billing
link and the state bucket were created by `bootstrap.sh` and are removed by deleting the
project: `gcloud projects delete <project>`.
