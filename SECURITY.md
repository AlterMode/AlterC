# Security policy

AlterC is a local-first macOS app. API keys live in the macOS Keychain, optional
cloud providers are only called when you configure them, and the app has no
telemetry or updater endpoint.

## Reporting a vulnerability

Report security issues privately through GitHub's Security tab ("Report a
vulnerability") on `AlterMode/alterc`, or email the maintainer listed in
`NOTICE`. Do not open a public issue for an exploitable bug. Include the
version, macOS version, reproduction steps, and whether the issue involves
TCC permissions, Keychain access, the MCP server, model downloads, or network
requests.

## Scope

- The desktop app, sidecars, MCP server, worker code, and release scripts in
  this repository.
- Downloaded models are verified against pinned SHA-256 digests and fixed
  Hugging Face revisions before installation. A checksum mismatch is treated as
  a failure and the staging directory is removed.
- The MCP server listens on stdio only and stays disabled until enabled in
  Settings → Agents & MCP.

## Supported versions

Security fixes land on the current release line (1.x).
