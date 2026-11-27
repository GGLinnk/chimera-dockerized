# Configuration and runner lifecycle

Run the commands below from the `chimera-dockerized` repository root. Use the same Compose files, environment, and project name for registration and startup. A deployment that uses several runners still runs a single Chimera daemon, with one concurrent job per registration.

## Add a runner

Create a temporary token under **Settings → Actions → Runners → New self-hosted runner** in a repository or GitHub organization. A repository registration uses `https://github.com/OWNER/REPO`. An organization registration uses `https://github.com/ORG` and depends on the organization's runner group policy. Use a distinct name for every runner within the state volume. Use lower-case labels that match the workflow's `runs-on` values. [GitHub runner registration](https://docs.github.com/en/actions/how-tos/manage-runners/self-hosted-runners/add-runners)

If a daemon is running, wait for its jobs to finish and stop it with `docker compose stop chimera`. Complete one [registration](../README.md#quick-start) at a time, changing the name and token as needed. Start the daemon once all registrations are complete. The image locks the state during registration, removal, or daemon use. It rejects duplicate runner names and invalid configuration before registration. Keep one Compose service instance per state volume and leave `.chimera-docker.lock` in place.

If a registration fails after GitHub creates an entry, inspect the named runner in GitHub and the local configuration before retrying. Native registration uses a temporary token. GitHub can issue one through its registration-token API using a suitably authorized PAT or GitHub App, but Chimera accepts the resulting temporary token, and the distribution does not store or use the PAT or App key. [GitHub runner REST API](https://docs.github.com/en/rest/actions/self-hosted-runners)

## Persistent state

The default Compose deployment mounts a named volume at `/var/lib/chimera`. Keep this volume when stopping or recreating the service. `docker compose down -v` removes the named volume and its registrations. Back up the state with the service stopped, and protect the backup as you would a live credential store.

| Path under `/var/lib/chimera` | Contents |
| --- | --- |
| `config.toml` | Native runner names, daemon settings, and cache settings |
| `runners/<name>/runner.json` | Runner identity and endpoints |
| `runners/<name>/credentials.json` and `runners/<name>/rsa_params.json` | OAuth configuration and RSA private key |
| `cache/`, `tool-cache/`, and `actions/` | Cache data and downloaded action code |
| `work/`, `tmp/`, `externals/`, and `state.json` | Job and daemon runtime state, including external action runtimes |

The container launcher clears stale Chimera PID and status files before starting the daemon under its exclusive lock. Use the image entrypoint for registration, removal, and daemon startup and keep Docker's private PID namespace. Direct native CLI mutations bypass the launcher lock.

## Runtime settings

Set the following values in the root `.env` file or in Portainer's stack environment. See [`.env.example`](../.env.example).

| Variable | Use |
| --- | --- |
| `CHIMERA_IMAGE` | Complete GHCR image reference. Use a manifest digest to pin a release. |
| `RUST_LOG` | Chimera log filter. The default is `info`. |
| `CHIMERA_STOP_GRACE_PERIOD` | Time Docker gives the container to exit, default `420s`. Keep this greater than Chimera's shutdown timeout plus 60 seconds. |
| `DOCKER_SOCKET_GID` | Docker socket group ID when enabling the optional Docker override. |

The native TOML configuration lives at `/var/lib/chimera/config.toml`. To edit it in the default named volume, stop the service and run the commands below. Retain the `runners` list written by `register`. A host administrator can also edit the file directly when using an absolute host bind. Apply Compose CPU and memory limits in a local Compose override when workloads need a shared service limit. For sibling job and service containers, Chimera also accepts supported Docker options such as `--cpus` and `--memory` in the workflow's container or service `options`.

```bash
docker compose stop chimera
config_dir=$(mktemp -d)
docker compose run --rm -T --entrypoint cat chimera /var/lib/chimera/config.toml > "$config_dir/config.toml"
cp "$config_dir/config.toml" "$config_dir/config.toml.bak"
${EDITOR:-vi} "$config_dir/config.toml"
docker compose run --rm -T --entrypoint sh chimera -ec \
  'cat > /var/lib/chimera/config.toml.new && mv /var/lib/chimera/config.toml.new /var/lib/chimera/config.toml' \
  < "$config_dir/config.toml"
docker compose up -d
```

```toml
runners = ["chimera-01", "chimera-02"]

[daemon]
log_format = "text" # "text" or "json"
shutdown_timeout_secs = 300

[cache]
max_gb = 10
cache_port = 9999
```

## Remove a runner

Wait for active jobs to finish, stop the service, and remove the runner entry in the repository or organization's **Actions → Runners** settings. Once GitHub has removed it, run the native local removal command and restart the daemon if other registrations remain. Chimera v0.5.2's `unregister` removes the local credentials and registration from `config.toml`. GitHub-side deletion is a separate operation. [GitHub runner removal](https://docs.github.com/en/actions/how-tos/manage-runners/self-hosted-runners/remove-runners)

```bash
docker compose run --rm chimera unregister --name chimera-01
docker compose up -d
```

## Enable Docker for trusted workflows

The `compose.docker.yml` override mounts the host Docker socket and a host state directory. Use it only on a dedicated host with trusted workflows and repositories. The effective Docker daemon can create privileged containers or mount host files. A read-only socket mount would still allow write operations through the Docker API. See [security](security.md).

Prepare the bind directory on the Docker daemon's host as shown below. An existing named volume will require a separate, stopped-state migration if you intend to reuse its registrations with the override. Preserve ownership, modes, and the full state directory during migration.

```bash
sudo install -d -m 0700 -o 10001 -g 10001 /var/lib/chimera
export DOCKER_SOCKET_GID="$(stat -c '%g' /var/run/docker.sock)"
docker compose -f compose.yml -f compose.docker.yml config
```

Use the same `-f compose.yml -f compose.docker.yml` flags with `run`, `up`, `exec`, and `stop`. The absolute state path must match inside the runner container and on the daemon host because Chimera asks Docker to bind related workspace paths into sibling containers. Use a glibc-based job image for JavaScript actions that run inside it, since the bundled Node binaries target glibc.

Use a `container:` job and the service name for communication with a `services:` container. The runner container's `localhost` stays inside the runner container, so host-mode steps cannot use GitHub's usual `localhost` convention to reach sibling Docker ports exposed on the daemon host. The embedded Actions cache is available to host-mode jobs. The optional Docker override does not publish its cache port to the host gateway used by `container:` jobs. Chimera uses the Docker API. Workflows that explicitly run `docker` or `npm` must supply those CLIs.
