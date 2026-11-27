# Installation and verification

Use Docker Engine and the Docker Compose v2 plugin on a Linux AMD64 or ARM64 host. The runner connects outbound to GitHub over HTTPS. Workflow steps also need access to the hosts that supply their actions, packages, images, and files. [GitHub network requirements](https://docs.github.com/en/actions/reference/runners/self-hosted-runners#requirements-for-communication-with-github)

## Install with Compose

Follow the [quick start](../README.md#quick-start) from the repository root, using the root `compose.yml`. For a reproducible installation, copy `.env.example` to `.env` and set `CHIMERA_IMAGE` to the desired revision tag or manifest digest from GHCR. Keep the same Compose project name and volume across updates. Use a separate project and volume for each group of repositories that should share a trust boundary.

## Run a GitHub workflow

Register an isolated runner against a trusted private test repository with the label `chimera-smoke`. Copy [the live smoke fixture](../tests/github-actions-smoke.yml) to `.github/workflows/chimera-smoke.yml` on the test repository's default branch. Dispatch **Chimera live smoke test** in its Actions tab. This exercises GitHub registration and job delivery, a Node 24 checkout action, Git, Bash, step outputs, and job completion. Keep live runner registrations out of the public packaging repository.

To verify persistence, check the runner name in GitHub, replace the container, and rerun the workflow. Run this command from the packaging repository root when the runner is idle.

```bash
docker compose up -d --force-recreate
docker compose exec chimera chimera status --root /var/lib/chimera
```

For two registrations, give both the same smoke-test label and dispatch a matrix with two jobs. Confirm two runners go active and inspect each job's runner name in GitHub. For shutdown, run a job with a trusted bounded wait, then call `docker compose stop chimera` once the job is running and check its conclusion. Use a waiting job shorter than the daemon drain timeout to verify normal completion.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Image cannot be pulled | Confirm GHCR contains the selected revision and that your Docker host has access. A newly published package may still be private. |
| The container exits with no registered runners | Run native registration using the same project and state volume as the service, then start it again. |
| The daemon runs but GitHub jobs stay queued | Check `docker compose logs --tail=200 chimera`, look for the runner in GitHub Settings, and compare the job's labels and organization runner group with the registration. |
| Registration returns an authentication error | Generate a fresh temporary token for the repository or organization URL you supplied. |
| A workflow tool is missing | Install it in the workflow or use a compatible job container in the optional Docker deployment. |
| Docker job sees an empty workspace | Check that the host and runner see the same absolute paths and that the Docker daemon can read them. |

If local registration succeeds on GitHub but the container never receives jobs after a restart, verify `docker compose exec chimera chimera status --root /var/lib/chimera` before trying another registration. Preserve the state and inspect the GitHub runner entry before removing or replacing either copy.

Chimera v0.5.2 reports runner protocol version `2.337.0` and disables runner updates in its v2 registration flow. GitHub can stop accepting registrations or assigning jobs for a protocol version. From an authorized GitHub CLI session, check the applicable `registration_deprecates_at` and `runtime_deprecates_at` values before relying on this version. Use `orgs/ORG` in place of `repos/OWNER/REPO` for an organization registration. [GitHub runner version policy](https://docs.github.com/en/actions/reference/runners/self-hosted-runners#runner-software-updates-on-self-hosted-runners)

```bash
gh api repos/OWNER/REPO/actions/runners/deprecations/2.337.0 \
  -H 'X-GitHub-Api-Version: 2026-03-10'
```
