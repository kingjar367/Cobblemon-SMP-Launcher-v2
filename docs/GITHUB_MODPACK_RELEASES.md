# Cobblemon SMP Full Instance Distribution

The launcher checks the latest **published, non-prerelease** release in
`kingjar367/Cobblemon-SMP-Launcher-v2` and selects the full-instance ZIP asset
whose name starts with `CobblemonSMP-Full-`. The distinct asset prefix prevents
older launcher builds from mistaking the new archive format for a legacy
CurseForge export.

## Release asset contract

- Attach one ZIP named `CobblemonSMP-Full-X.Y.Z.zip`, for example
  `CobblemonSMP-Full-7.0.6.zip`.
- Publish the release; drafts and prereleases are ignored.
- GitHub's Releases API must expose a `sha256:<64 hex characters>` digest and
  a non-zero asset size no larger than 2 GiB.
- ZIP entries must represent the contents of one Minecraft instance directory.
  The archive may contain the files at its root or under one wrapper directory.
- Include the complete `mods`, `config`, `resourcepacks`, `shaderpacks`,
  `options.txt`, `servers.dat`, and any other instance files that should be
  deployed. The launcher extracts all regular files; it does not require
  `manifest.json` or an `overrides/` folder.

## Build and publish

1. Finish configuring the instance at
   `%APPDATA%\.CobblemonSMPLauncher\instances\cobblemon-smp`.
2. Run `scripts/package-full-instance.ps1`. It excludes only launcher cache and
   internal version/managed-file markers, checks for mods, `options.txt` and
   `servers.dat`, rejects known account-secret filenames, and reads every ZIP
   entry to verify CRC before reporting the SHA-256.
3. Audit third-party mod/resource-pack redistribution rights before publishing.
4. Run `scripts/publish-modpack-release.ps1` to upload the ZIP, compare GitHub's
   asset size and SHA-256 with the local file, and publish the release.
5. Test the released archive through the launcher before announcing it.

## Installation behavior

- The launcher compares only the installed release tag marker with the newest
  eligible GitHub release. If the tag is unchanged, it does not scan or sync
  individual files.
- On a new tag, it deletes the complete `instances/cobblemon-smp` directory
  first, then downloads and verifies the entire ZIP and extracts all files
  through a staging directory. If download or extraction fails, the old
  instance is not restored; the missing version marker makes the launcher
  retry on the next startup.
- Existing `options.txt`, `servers.dat`, mods, configs and user-added files are
  not merged or preserved across an update; the published ZIP is authoritative.
- ZIP paths are checked against traversal, Windows-invalid names and symlinks.
  Duplicate case-insensitive paths and archives with no `mods/*.jar` are
  rejected rather than silently skipping entries.
- No CurseForge API, manifest dependency resolution, overrides allowlist or
  delta-import logic is used.
- Never publish account tokens, credentials, API keys or
  `_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE`. Public releases do not need a GitHub
  token in the launcher.
