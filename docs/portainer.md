# Portainer GitOps deployment

Use a Docker Standalone environment. The `deploy` branch appears after the first successful validated publication. Its `compose.yml` selects a published multi-architecture image by digest. Confirm the GHCR package is public or configure the registry in Portainer before deployment.

## Register before first deploy

On the Docker host that Portainer manages, choose a stack name such as `chimera`. Clone the `deploy` branch into a separate directory and run native registration in that directory as shown below. Use exactly the same project name in the command and Portainer. Register additional runners with distinct names before deploy if needed.

```bash
git clone --branch deploy --single-branch https://github.com/GGLinnk/chimera-dockerized.git chimera-deploy
cd chimera-deploy
read -rsp 'GitHub registration token: ' registration_token
printf '\n'
docker compose --project-name chimera run --rm chimera register \
  --url https://github.com/OWNER/REPO \
  --token "$registration_token" \
  --name chimera-01 \
  --labels chimera
unset registration_token
```

The default stack uses a Docker named volume, so the registration stays available to Portainer regardless of where it clones the repository. Keep the same stack name across deployments. Use the Docker context for the Portainer environment if running the CLI from another host.

## Add the stack

In Portainer, open the target environment and choose **Stacks → Add stack → Git repository**. Use these settings. [Portainer stack instructions](https://docs.portainer.io/user/docker/stacks/add#option-3-git-repository)

| Portainer setting | Value |
| --- | --- |
| Stack name | `chimera`, or the project name used during registration |
| Repository URL | `https://github.com/GGLinnk/chimera-dockerized.git` |
| Repository reference | `refs/heads/deploy` |
| Compose path | `compose.yml` |
| GitOps updates | Enable for automatic replacement after a validated publication |
| Mechanism | Polling |
| Fetch interval | Choose a delay consistent with your maintenance policy |
| Re-pull image | On, if available in your Portainer version |
| Force redeployment | Off |

Deploy the stack and check its container's health and logs. Verify that GitHub shows the registered runner as idle. Leave `CHIMERA_IMAGE` unset to track the digest from Git. Polling checks the Git commit before evaluating a stack update, so a registry-only change to a mutable tag cannot drive this deployment. [Portainer update behavior](https://docs.portainer.io/faqs/troubleshooting/stacks-deployments-and-updates/how-do-automatic-updates-for-stacks-applications-work)

For trusted Docker-based jobs, add `compose.docker.yml` under **Additional paths** and set `DOCKER_SOCKET_GID` in the stack environment. Prepare the host bind and use both Compose files during registration. Keep the default stack for workloads that need no Docker API. [Docker configuration](configuration.md#enable-docker-for-trusted-workflows)

## Upgrade and roll back

Docker sends `SIGTERM` when Portainer replaces the runner. Chimera stops accepting new jobs and waits for in-flight jobs up to its configured timeout. Jobs still running at that point are cancelled. If jobs regularly exceed that window, turn off polling and use **Pull and redeploy** during an idle period, or increase both the daemon timeout and the stack's stop grace period. A spare runner in a separate stack can maintain capacity during a change.

To roll back, pause GitOps updates, set `CHIMERA_IMAGE` in the stack's environment to a prior known-good digest, and redeploy. Use the same stack and volume. Restore a protected pre-upgrade backup only if the previous image cannot read the updated state. After verifying the fix, clear the override and resume polling.

Freshdock detects registry-side image changes and uses the Docker socket to recreate containers. The pinned digest changes through Git and Portainer handles replacement. Use Portainer's polling as the stack's sole updater. [Freshdock](https://github.com/Turbootzz/freshdock)
