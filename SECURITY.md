# Security policy

## Reporting

Report vulnerabilities privately through GitHub Security Advisories for this repository. Do not include a user token, Node credential, private Manager address, workload data, or production log in an issue or test fixture.

## Scope and trust boundary

BGFM Desktop is a client for a trusted private cluster, not a sandbox for hostile workloads or an authentication service. The Manager remains responsible for user authentication, authorization, scheduling, idempotency, and artifact records. A Node Agent remains isolated from the desktop: this application never needs a Node enrollment credential.

The desktop accepts only HTTP(S) Manager origins and rejects URL-embedded credentials. HTTPS is recommended. Plain HTTP is intended only for an explicitly trusted or protected private transport. Network peers, proxies, and the OS filesystem are outside the GUI's control.

## Local secret handling

The CLI-compatible configuration is stored at `${XDG_CONFIG_HOME:-$HOME/.config}/bgfm/config.json`. It contains the user token as ordinary JSON, with `0700` directory and `0600` file permissions on Unix. It is not encryption or a replacement for an OS keychain.

Tokens must not be added to diagnostics, screenshots, committed configuration, submitted scripts, or CI logs. Do not run the live acceptance test with a production identity whose privileges exceed the required read-only job and artifact access.

## Mutating requests and downloads

A submit action sends one POST with an idempotency key. Network uncertainty never triggers automatic resubmission. Cancellation requires confirmation. Read-only polling cannot intentionally mutate a job.

Artifact contents are untrusted until their recorded size and SHA-256 match. Downloads stream to a private temporary file, reject unsafe names, and replace the requested destination only after successful verification. Verified artifacts can still contain malicious data: verification establishes integrity against Manager metadata, not that the workload or output is safe to execute.
