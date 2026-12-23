# Code signing policy

## Current status

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

Windows signing through SignPath Foundation has been requested and is not
active yet. Until it is, Windows installers are unsigned and Windows
SmartScreen may warn when installing. macOS installers are not signed with an
Apple Developer ID, so macOS Gatekeeper may also warn.

Only the Windows installers (`*-setup.exe` and `*.msi`) built from a public
`v*` tag by the repository's GitHub Actions workflow
([`.github/workflows/package.yml`](.github/workflows/package.yml)) on
GitHub-hosted runners are submitted for signing. Nothing built on a personal
machine is signed.

Tauri updater artifacts are independently signed with the updater key stored
in GitHub Secrets, and the launcher verifies that signature before installing
an update. Because Authenticode signing changes the installer bytes, the
workflow creates the updater signature again after SignPath signs the file.

## Roles

- Committer and reviewer: [jjfrancoms](https://github.com/jjfrancoms)
- Approver: [jjfrancoms](https://github.com/jjfrancoms)

All team members use multi-factor authentication for GitHub and SignPath.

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
