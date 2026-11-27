# Chimera Dockerized

Chimera Dockerized packages the [Chimera GitHub Actions runner](https://github.com/quinck-io/chimera) for Docker Engine on Linux AMD64 and ARM64. Chimera is built from a pinned upstream release without source modifications. The published image contains the runner and its runtime dependencies, and Docker Compose keeps registrations across container replacements. GitHub Actions usage on self-hosted runners is included on GitHub Free. [GitHub Actions billing](https://docs.github.com/en/actions/concepts/billing-and-usage)

The publication target is `ghcr.io/gglinnk/chimera-docker`. The Compose stack runs as a non-root user, publishes no ports, and operates without access to the host Docker socket by default. The initial Chimera v0.5.2 pin has unresolved Rust dependency advisories that block stable publication. See [initial dependency findings](docs/security.md#initial-dependency-findings).

## Quick start

On the Linux Docker host, clone this repository and run the commands from its root. Wait for the first image publication before pulling the image.

```bash
git clone https://github.com/GGLinnk/chimera-dockerized.git
cd chimera-dockerized
docker compose pull
```

In your GitHub repository, open **Settings → Actions → Runners → New self-hosted runner**, choose Linux and the Docker host's CPU architecture, and copy the temporary registration token. Run the registration command below in Bash and enter the token at the prompt. [GitHub runner registration](https://docs.github.com/en/actions/how-tos/manage-runners/self-hosted-runners/add-runners)

```bash
read -rsp 'GitHub registration token: ' registration_token
printf '\n'
docker compose run --rm chimera register \
  --url https://github.com/OWNER/REPO \
  --token "$registration_token" \
  --name chimera-01 \
  --labels chimera
unset registration_token
```

After registration succeeds, start the stack and check the local runner state.

```bash
docker compose up -d
docker compose exec chimera chimera status --root /var/lib/chimera
```

Wait for GitHub to list the runner as idle. A trusted workflow can target it with `runs-on: [self-hosted, chimera]`. See [installation](docs/installation.md) for a representative workflow and troubleshooting. Use the same registration process with distinct runner names to run multiple jobs concurrently. See [configuration](docs/configuration.md) for organization registration, lifecycle commands, settings, and Docker workflow requirements.

## Workflow support

| Workflow feature | Deployment |
| --- | --- |
| Shell steps, JavaScript actions, and composite actions | Default stack. Shell commands run inside the runner image and use tools available there. |
| Docker container actions, `container:` jobs, and `services:` | Optional Docker override on a dedicated host. These paths use Chimera's native Docker integration. |
| Runner labels, concurrent jobs across registrations, cancellation, and log streaming | Native Chimera behavior. Each registered runner processes one job at a time. |
| GitHub Enterprise Server and Windows runner jobs | Outside this distribution's scope. |

Chimera implements the GitHub runner protocol independently. Validate the workflows you depend on with the packaged runner, especially actions that assume the libraries, tools, or runner internals of GitHub-hosted environments.

## Updates

Renovate proposes stable Chimera release updates. CI builds and validates both architectures on standard GitHub-hosted runners. Successful releases publish a revisioned image and update the digest-pinned Portainer deployment manifest. See [Portainer](docs/portainer.md) for Git-based deployment, [maintenance](docs/maintenance.md) for verification and rollback, and [CI run history](https://github.com/GGLinnk/chimera-dockerized/actions/workflows/ci.yml) for publication status.

## Security and license

Use one stack and state volume per trust boundary. A workflow that runs inside the default stack can access files readable by the runner user, including runner credentials. Docker-enabled workflows require a dedicated execution host. See [security](docs/security.md) for isolation, dependencies, and credential handling, and [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

This distribution uses the [MIT license](LICENSE). The runner is maintained by Quinck and distributed under its [upstream MIT license](https://github.com/quinck-io/chimera/blob/v0.5.2/LICENSE).
