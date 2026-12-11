# Code signing policy

## Current status

Aureus installers are not signed with an operating-system code signing
certificate (Windows Authenticode or Apple Developer ID). The application to
the SignPath Foundation program was not approved, so Windows SmartScreen and
macOS Gatekeeper may warn when installing. If a signing provider approves the
project in the future, only release artifacts built from a public `v*` tag by
the repository's GitHub Actions workflow will be eligible for signing.

Tauri updater artifacts are independently signed with the updater key stored
in GitHub Secrets, and the launcher verifies that signature before installing
an update.

## Roles

- Committer and reviewer: [jjfrancoms](https://github.com/jjfrancoms)
- Approver: [jjfrancoms](https://github.com/jjfrancoms)

Changes proposed by other contributors require review before merging. Every
code-signing request requires explicit approval by the approver.

## Build provenance

- Source repository: <https://github.com/jjfrancoms/aureus-client>
- Build workflow: [`.github/workflows/package.yml`](.github/workflows/package.yml)
- Official downloads: <https://github.com/jjfrancoms/aureus-client/releases>
- Privacy policy: [`PRIVACY.md`](PRIVACY.md)

The launcher verifies a published cryptographic hash for every file it
downloads (Minecraft, Java and managed mods) and refuses files whose source
publishes no hash. Build-time assets are pinned by SHA-256. The launcher keeps
a local manifest of Aureus-managed content and does not silently delete files
installed manually by the user.
