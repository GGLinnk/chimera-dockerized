# Security

## Workflow trust and state

Run trusted workflows and reviewed actions. Keep each set of mutually trusted repositories in a separate stack with its own state volume. In GitHub organizations, restrict the runner group to the repositories intended to use it. A workflow running as the Chimera user can read that user's runner keys, access state for other registrations in the same volume, and modify shared action and tool caches. Use an isolated, disposable execution VM for workflows from untrusted sources, and keep it away from valuable credentials, internal services, and privileged infrastructure. Persistent registrations on a shared host are unsuitable for that workload. [GitHub Actions security reference](https://docs.github.com/en/actions/reference/security/secure-use)

Chimera places each runner's credentials in an owner-only directory and restricts the credential files to the owner. The RSA parameters allow impersonation of the runner, so protect the state volume and backups. The temporary registration token is passed as a process argument to Chimera. Local administrators and anyone with Docker access may see it while registration runs. Keep it out of the Compose environment, shell history, CI output, and issue reports. Leave `RUST_LOG` at `info` unless collecting a protected troubleshooting trace. Upstream debug output can include registration metadata and workflow or registry settings.

The embedded cache is HTTP and binds inside the runner container. Keep its port unpublished. Chimera scopes cache API requests to the repository and ref using per-job tokens, while a process with filesystem access to the state volume can read or modify the cache directly. Treat cache data as untrusted input during restore and avoid putting secrets into it.

## Docker execution

The default stack has no Docker socket, runs as an unprivileged user, and publishes no ports. The optional socket mount gives Chimera access to the Docker Engine API. Upstream Docker actions receive the socket, and job-container workflows can also receive it. Workflow Docker options can request privileged containers and host mounts. Workflows can also publish service ports on the Docker host. Treat Docker-enabled jobs as having administrative access to the Docker host and use a dedicated execution VM or host. Restrict workflow authors and pin third-party actions to reviewed commit hashes.

## Upstream source and dependency review

The source is built from the Git commit pinned in `Dockerfile`. The build checks that the upstream release tag resolves to it and uses the upstream lockfile. Chimera's v0.5.2 tag and commit were unsigned. Its precompiled Linux archives include SHA-256 digests, which verify their bytes against release metadata. Compiling the source makes the verified commit, Rust lockfile, and build provenance available for independent review. [Chimera releases](https://github.com/quinck-io/chimera/releases)

The runtime bundles maintained Node.js 24. The launcher installs it under both of Chimera's JavaScript action runtime paths, including the legacy `node20` path. Legacy actions therefore need to work on Node.js 24, which matches GitHub's current JavaScript action runner policy and avoids embedding end-of-life Node.js 20. [GitHub's Node.js 20 removal](https://github.blog/changelog/2026-09-23-node-20-is-no-longer-available-in-github-actions/)

### Initial dependency findings

An audit of the unmodified Chimera v0.5.2 `Cargo.lock` found 12 vulnerabilities and eight warnings. The production dependency graphs for Linux AMD64 and ARM64 exclude the nine `h2`, `quinn-proto`, and `quinn-udp` findings in that lockfile. Those lockfile advisories are `RUSTSEC-2026-0258`, `-0338`, `-0339`, `-0340`, `-0341`, `-0342`, `-0523`, `-0524`, and `-0538`. Three findings affect packages present in the production build.

| Finding | Impact on this distribution |
| --- | --- |
| [`RUSTSEC-2026-0381`](https://rustsec.org/advisories/RUSTSEC-2026-0381.html), `webpki-roots 1.0.6` | The compiled trust store still accepts paths through distrusted emSign intermediates. Updating Debian's system trust store alone leaves the embedded roots affected. The initial upstream release fails this security gate. |
| [`RUSTSEC-2023-0071`](https://rustsec.org/advisories/RUSTSEC-2023-0071.html), `rsa 0.9.10` | Non-constant-time private key operations can leak timing. Chimera uses the key to sign outbound OAuth assertions, with no network service that accepts requests to sign or decrypt with the runner key. The affected dependency remains present. |
| [`RUSTSEC-2026-0592`](https://rustsec.org/advisories/RUSTSEC-2026-0592.html), `url 2.5.8` | The issue requires calls to the affected origin calculation on nested `blob:` URLs. The upstream production paths reviewed had no such call on runner input. The affected dependency remains present. |

The lockfile audit also reports warnings for deprecated or unmaintained, yanked, and unsound dependencies. Review the CI audit and image scan for the exact revision before deployment. The known trust-store issue must be fixed upstream before the unmodified release can be promoted under the current security policy. This distribution does not replace the upstream lockfile or otherwise patch Chimera at build time.
