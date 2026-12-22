# Cobblemon SMP Modpack Distribution via GitHub Releases

The launcher checks the latest **published, non-prerelease** release in
`kingjar367/Cobblemon-SMP-Launcher-v2` and selects the first ZIP asset whose name
starts with `Cobblemon-SMP-` (legacy VinaMC-named assets remain accepted for upgrade compatibility).

## Release asset contract

- Use a stable tag such as `v7.0.0`.
- Attach exactly one client modpack ZIP named, for example,
  `Cobblemon-SMP-7.0.0.zip`.
- Publish the release (do not leave it as a draft or prerelease).
- GitHub's Releases API must expose a `sha256:<64 hex characters>` digest for
  the ZIP asset. The launcher refuses to install an asset without this digest
  or when the downloaded ZIP does not match it.
- The ZIP must contain a valid CurseForge `manifest.json` for Minecraft 1.21.1
  and Fabric Loader 0.20.1. CurseForge dependencies in the manifest are still
  resolved from CurseForge; GitHub hosts the pack ZIP and its overrides.

## Publishing checklist

1. Audit every bundled JAR and asset for redistribution permission. Do not
   publish third-party files merely because they were present in a working
   client instance or an exported archive.
2. Export the approved client pack from CurseForge App.
3. Verify the manifest, overrides, and client launch before publishing.
4. Create a GitHub Release with a `vX.Y.Z` tag and attach the ZIP using the
   required filename pattern.
5. Publish the release, then test the launcher against that release before
   announcing the update to players.

## Notes

- CurseForge is retained as the dependency source for manifest entries; it is
  no longer the source of the pack's latest-version metadata or ZIP download.
- A repository without a published GitHub Release cannot provide an update.
- Do not put GitHub tokens in the shipped launcher. Public releases do not
  require authentication; a token is only useful for development/testing.
- Keep player data and user-modified files outside the managed pack payload.
