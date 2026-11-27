# Maintenance and publication

## Repository setup

The source branch is `main`. The publication target is `ghcr.io/gglinnk/chimera-docker`. GitHub-hosted Linux runners provide the build and validation environment, independent of the packaged runner.

The GitHub Free setup below assumes a public packaging repository, where standard hosted Actions runners, protected branches, and artifact attestations are available without a paid plan.

For a private packaging repository, standard hosted runners use the plan's included Actions minutes, with additional usage subject to billing. Private branch protection requires a supported paid plan. This workflow's GitHub artifact attestation step requires GitHub Enterprise Cloud for private repositories. [GitHub Actions billing](https://docs.github.com/en/actions/concepts/billing-and-usage) · [Branch protection availability](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches) · [Artifact attestation availability](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations#who-can-use-this-feature)

1. Enable GitHub Actions on the packaging repository and let the first CI run register its `Validation gate` check.
2. Protect `main` in **Settings → Branches** or **Settings → Rules → Rulesets**. Require a pull request and the `Validation gate` status check, require the branch to be up to date, and apply the policy to administrators without bypass exceptions. [GitHub branch protection](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)
3. Enable **Allow auto-merge** in **Settings → General → Pull Requests** only after the required check is enforced. [GitHub auto-merge](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-auto-merge-for-pull-requests-in-your-repository)
4. Install the hosted Mend Renovate Community app for this repository. Review any initial onboarding pull request. The installation token lets Renovate trigger regular pull request CI and keeps routine updates independent of a maintainer's account token. [Renovate onboarding](https://docs.renovatebot.com/getting-started/installing-onboarding/)
5. After the first successful publish, open the package's settings and set its visibility to **Public** if anonymous pulls are intended. GHCR starts new personal packages as private, and GitHub makes the visibility change permanent. [GHCR package visibility](https://docs.github.com/en/packages/learn-github-packages/configuring-a-packages-access-control-and-visibility#configuring-visibility-of-packages-for-your-personal-account)

Renovate maintains the stable version and corresponding peeled commit as a pair in `Dockerfile`. CI checks that the Git tag still points to that commit. A prerelease or a change to the commit behind an existing release tag requires review. Keep the pinned upstream `Cargo.lock` when building. Patch requests go to Chimera upstream, or to the Docker distribution for packaging issues.

## Tags and deployment

| Reference | Policy |
| --- | --- |
| `<version>-r<run-number>` | Immutable packaging revision for a specific CI run. The sequence is repository-wide and may have gaps. |
| `<version>` | Alias for the first published packaging revision of that upstream version. |
| `latest` | Newest validated stable publication. |
| `@sha256:<digest>` | Exact multi-platform OCI image index. Use this for production and rollback. |

A main-branch build passes the quality and security gate before the stable image is published. CI checks the stable release and its Git commit, validates both Compose configurations, runs the upstream Rust tests and offline container smoke checks on both architectures, and scans the lockfile, image, and repository for vulnerabilities or secrets. Container vulnerabilities rated high or critical block promotion. The RustSec gate blocks on any locked vulnerability, including those outside the runtime dependency graph, with no exceptions for the initial pin. See [security](security.md#initial-dependency-findings).

CI also checks the age of Chimera's advertised runner version against a 63-day window after newer stable official runner releases. It uses public GitHub release dates as a conservative proxy for actual rollout. GitHub's repository or organization runner-version API and the [live test](installation.md#run-a-github-workflow) determine eligibility for a particular registration.

CI attaches signed provenance and includes an SBOM and BuildKit provenance for each platform. After publication and attestation succeed, the workflow writes the digest into `compose.yml` on `deploy`. Portainer can poll that branch to replace the service. Any candidate that fails a required check leaves the current deployment manifest in place.

For manual Docker Compose upgrades, work from the repository root. Set the target image digest in `.env`, pull, and replace the service during a maintenance window. Use the same Compose files and project name as the installation. To roll back, restore the prior digest to `.env`, pull, and recreate. Keep the state volume throughout. Assess persistent state compatibility between versions and make a protected stopped-state backup before upgrading.

```bash
docker compose pull
docker compose up -d
docker compose exec chimera chimera status --root /var/lib/chimera
```

For Portainer, follow the [GitOps rollback procedure](portainer.md#upgrade-and-roll-back). Retain image digests you use for rollback in GHCR.

## Verify a published image

Use the exact manifest digest recorded in the `deploy` branch. From a host with Docker Buildx and an authenticated GitHub CLI, inspect the platform manifests and verify provenance against the packaging repository. Replace `sha256:IMAGE_INDEX_DIGEST` before running the commands.

```bash
image='ghcr.io/gglinnk/chimera-docker@sha256:IMAGE_INDEX_DIGEST'
docker buildx imagetools inspect "$image"
gh attestation verify "oci://$image" --repo GGLinnk/chimera-dockerized \
  --signer-workflow GGLinnk/chimera-dockerized/.github/workflows/ci.yml
```

The hosted build and offline runner smoke checks can validate image behavior without registration credentials. Their results do not demonstrate live GitHub job dispatch. Use the [isolated live smoke test](installation.md#run-a-github-workflow) to validate that separately.

## Build locally for development

From the repository root on a Linux Docker host, use Docker Buildx to run the upstream and launcher tests and build a local test image for the host architecture. Review the [CI run history](https://github.com/GGLinnk/chimera-dockerized/actions/workflows/ci.yml) for the full policy and multi-architecture checks.

```bash
docker buildx build --target upstream-test --output type=cacheonly .
docker buildx build --load --tag chimera-docker:local .
docker run --rm chimera-docker:local --version
```
