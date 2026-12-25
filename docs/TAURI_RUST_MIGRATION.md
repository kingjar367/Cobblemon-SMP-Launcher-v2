# Tauri + Rust migration

## Goal

Replace the Electron desktop runtime with Tauri 2 and a native Rust backend while keeping the existing React/Vite UI and all Cobblemon SMP launcher behaviour. Electron remains the current production runtime until the Tauri backend reaches feature parity and the replacement has passed install, upgrade, and Minecraft launch tests.

## Runtime identity and data compatibility

- Product: Cobblemon SMP Launcher
- App identifier: com.kingjar.cobblemonsmp.launcher
- Existing Windows user data: %APPDATA%\.CobblemonSMPLauncher
- Existing profile baseline: Minecraft 1.21.1, Fabric Loader 0.20.1, Java 21
- Server: play.mineclubvn.com (DNS SRV port 23043)
- Modpack release source: kingjar367/Cobblemon-SMP-Launcher-v2
- Preserve accounts.json, settings.json, profiles.json, instance folders, Java runtimes, modpack state, backups, logs, and user-managed files. Do not silently create a parallel Tauri data directory or reset a player's profile.
- Preserve the FoxStudio MIT license notice and copyright attribution in redistributed substantial portions.

## Current Tauri foundation

- Tauri 2 CLI and JavaScript API are dependencies.
- src-tauri/ contains the Tauri app config, capability, Cargo manifest, build script, Rust entry point, and initial native commands.
- Implemented native command groups: window minimize/maximize/close/quit, app version, account storage, settings storage, initial-setup flag, fixed Cobblemon SMP profile normalization/selection, profile RAM/settings updates, opening a profile folder, Mojang Minecraft version metadata resolution, verified Minecraft libraries/assets installation, Fabric loader profile/library installation, Java 21 runtime installation/validation, Minecraft JVM/game argument construction, native Java process start/stop/log events, GitHub Release modpack installation, and SHA-256 verification of managed modpack files.
- Added src/utils/desktopBridge.js and migrated the renderer's account provider, app settings, title-bar controls, close confirmation, profile loading, and general profile settings to Tauri commands while retaining Electron branches. Added `launchTauriMinecraft` and connected it to App's launch/stop flow. Tauri progress, game-log, and game-exited events now update the existing launch state UI.
- The Tauri profile normalizer intentionally mirrors Electron's normalizeSingleFabricProfile: the launcher is fixed to one Cobblemon SMP Fabric profile on Minecraft 1.21.1 / Fabric 0.20.1.
- Settings defaults and allowlist include starTrail; `dataSyncEnabled` defaults to false to match the legacy Electron defaults and avoid opting users into the deprecated ZIP sync path.
- A process-start smoke check succeeded using an isolated temporary APPDATA directory; it did not touch the user's live launcher data.
- Rust storage uses the existing %APPDATA%\.CobblemonSMPLauncher directory and the existing JSON file names.
- The Tauri Play flow now checks and installs/verifies the GitHub modpack, prepares Minecraft/Java/Fabric, builds JVM/game arguments, and starts the native process. It has not yet passed an end-to-end Minecraft runtime test.
- Profile file browser now has native Rust directory listing and delete commands. Paths are resolved against the selected profile's canonical root; absolute paths, parent traversal, symlink traversal, and deleting the profile root are rejected. Symlinks are omitted from listings. The React modal uses these commands under Tauri for browsing, presets, and deletion. Drag-and-drop upload is still Electron-only and is explicitly reported as unsupported in Tauri rather than silently failing.
- Modpack progress uses non-overlapping stage ranges and reports SHA-256 verification of an already-installed pack. A regression test asserts that progress does not move backwards across phase boundaries.
- Native Java stdout/stderr and launch arguments are persisted to `instances/cobblemon-smp/launcher-logs/latest-launch.log`; non-zero process exits return the log path and captured tail to the crash dialog.
- Fixed a confirmed Windows launch failure: `Path::canonicalize()` added the extended-length `\\?\` prefix to Fabric JAR classpath entries. Java 21 does not resolve Fabric's `KnotClient` from those entries (reproduced as `ClassNotFoundException`), while the same classpath with ordinary drive paths loads Fabric Loader 0.20.1 and begins loading Minecraft. Launch argument construction now strips the Windows extended prefix (including UNC handling) from Java-facing paths, with a Windows regression test.
- The About screen now identifies the active runtime as `Rust + Tauri 2 + React` (and keeps Electron labelled only for the legacy build). The Tauri About screen reads its version from the native app command.
- The verified modpack flow now discovers every `.zip` resource pack and valid pack folder in the instance `resourcepacks` directory, writes all of them plus `vanilla` into `options.txt` `resourcePacks`, and clears stale `incompatibleResourcePacks`. It preserves unrelated Minecraft options and reapplies the selection during every successful pre-launch modpack verification. Current local instance contains 34 ZIP resource packs.
- Modpack updates now use GitHub ZIP HTTP Range reads when an instance already has a managed version marker: compare the old and new CurseForge project/file IDs and ZIP override entry CRC/size metadata, copy verified unchanged local files into staging, range-download only changed override entries, download only changed/missing/corrupt CurseForge dependencies, and let the managed-file apply pass remove deleted files only when their current SHA-256 still matches the launcher-owned hash. The same path repairs corrupt files without downloading the full ZIP. Fresh installs still use the full ZIP bootstrap path.
- The GitHub Release ZIP was tested with an actual range request: GitHub returned HTTP 206, `Accept-Ranges: bytes`, and a matching `Content-Range` for the 192,108,813-byte v7.0.0 asset. A temporary Rust test also opened the public release ZIP through `HttpRangeReader` and parsed its CurseForge manifest successfully; the network test was removed from the normal unit-test suite.
- Added Tauri updater/process plugins, startup update-check/download/install/relaunch UI for Tauri builds, a static public updater endpoint at `updates/stable/latest.json`, and `scripts/publish-launcher-release.ps1`. Production uses signed NSIS setup executables directly as updater payloads; the Tauri Windows updater accepts both a raw signed `.exe` and a zipped installer. The same `.exe` is also the manual installer and the legacy Electron bridge target. Development builds skip the update check.
- Updated the legacy Electron updater to read the same static manifest and download its `installer_url` instead of interpreting the mixed modpack/launcher GitHub Releases feed. Its installer launch now passes `/D=<current Electron install directory>` as the final NSIS argument, preventing Tauri from installing beside Electron in a different default directory. A mocked argument test passes; the full Electron updater process has not yet been driven end-to-end from a running packaged Electron build.
- Tauri updater now sets `requireSignedVersion=true`, so the version announced by the public manifest must match the version embedded in the verified minisign trusted comment. The 0.2.1 artifact already carries `version:0.2.1` in that signed comment. The Tauri updater also respects the existing `autoCheckUpdate=false` setting rather than always checking at startup.

## Required migration before Electron can be removed

The existing renderer uses window.electronAPI. electron/preload.cjs exposes a large IPC surface, so a small window-controls port is not feature parity. Keep a documented command/event contract and migrate callers to a Tauri bridge in groups.

1. **Desktop shell and lifecycle**
   - Window controls, maximize-state events, close behaviour, tray, single-instance lock, app version, HWID, system information, external links, file/folder dialogs, background file read/copy, custom app protocol and safe origin handling.
   - Decide and implement tray semantics explicitly; do not label hide/close as tray support until a real tray icon/menu is available.
2. **Accounts, settings, and profiles**
   - Account CRUD and offline UUID compatibility.
   - Settings allowlist/defaults and close behaviour.
   - Fixed Fabric profile normalization, profile creation/deletion/selection, RAM, custom instance paths, folder selection/opening, profile size and metadata.
3. **Minecraft installation and launch**
   - Remaining: robust multi-instance process ownership, duplicate-launch prevention across launcher restarts, child-process cleanup, and real launch testing. Metadata, Mojang library/assets, Fabric libraries, Java 21 runtime, argument construction, Play integration, and basic process spawn/stop/log events are implemented but not yet end-to-end validated.
   - Keep the existing launcher data layout and ensure Java/game processes survive launcher UI navigation but are tracked and stopped safely.
4. **Cobblemon modpack distribution**
   - Native Rust installer now selects the latest stable GitHub Release, verifies asset SHA-256 and size, validates the CurseForge manifest for MC 1.21.1/Fabric 0.20.1, resolves dependencies through CurseForge's public proxy, extracts only approved override roots, and applies managed files with rollback and user-file protection.
   - Remaining: retries/resume, complete install/update testing against a published Release, and parity for pause/cancel controls. Keep CurseForge dependency resolution and credentials out of renderer/public config.
5. **Data sync and repair**
   - Port the manifest-based data sync, pre-download, repair, options backup/restore, and progress events. Preserve the safety rule that player-managed files are never overwritten without verified ownership.
6. **Profile content and Java management**
   - File browser directory listing and delete are now ported with canonical-root/path-traversal checks. Remaining: file read/write/upload, drag-and-drop upload, mods, shaders, resource packs, worlds, options read/write, Java distro list/install/select/delete.
7. **Server management and diagnostics**
   - Local server CRUD, JAR install/download, start/stop/restart, command console, logs/stats/properties, whitelist/banlist, file operations, network/tunnel functions, crash diagnostics, profile stats/analytics/logs.
8. **Integrations and updates**
   - Discord RPC, launcher release metadata, server ping/status, Spiget search and LAN discovery.
- Tauri updater check/download/install/relaunch is implemented and production configuration contains the public signing key, enables signed updater artifacts, and checks the public `updates/stable/latest.json` endpoint. Launcher release 0.2.1 is now published with the signed NSIS executable and public manifest. Existing Electron installations rely on the legacy Electron updater as a one-time migration bridge; this bridge still requires a real in-place upgrade test before it is considered verified.
9. **Discord news and PokĂ©dex**
   - Keep the current public public/discord-news.json feed and categorized Markdown rendering.
   - Keep the 15-second random PokĂ©dex rotation and PokĂ©API error handling.

## Release gate

Do not remove Electron dependencies, electron/, or the Electron build pipeline until all required renderer API calls and event subscriptions have Tauri implementations and the following pass:

- cargo fmt --check
- cargo clippy --all-targets --all-features -- -D warnings
- cargo test
- npm run lint (or documented pre-existing exceptions)
- npm run build
- npm run tauri:build
- Targeted ESLint passed for src/utils/desktopBridge.js, src/utils/appSettings.js, and src/components/CloseModal.jsx. A broader targeted lint over all changed renderer files still reports existing issues in App.jsx, HomePage.jsx, TitleBar.jsx, and useAccounts.jsx.
- Windows 10 and Windows 11 smoke tests: fresh install, upgrade over an existing Electron install without data loss, login/account selection, modpack sync, repair, Java install, launch Minecraft 1.21.1 Fabric, stop game, Discord news, PokĂ©dex, window controls, close/tray, and uninstall.

## Current verification and blocker

- `cargo fmt --check`, `cargo check`, and `cargo clippy --all-targets --all-features -- -D warnings` passed after the current native implementation.
- `cargo test` passed: 15 tests, 0 failures, including resource-pack selection/preservation, monotonic modpack progress, Windows extended-path normalization, and profile file path traversal/root containment checks, using `D:\CobblemonSMP-CargoTarget` to avoid the nearly full C: drive.
- `cargo check` and `cargo clippy --all-targets --all-features -- -D warnings` passed after the native modpack installer and Tauri launch/event integration.
- `npm run build` passed after wiring Tauri launch, modpack progress and crash log path into the React UI.
- `npm run tauri:build -- --debug` passed after the latest progress/crash diagnostics changes and regenerated both NSIS and MSI debug installers under `D:\CobblemonSMP-CargoTarget\debug\bundle\`.
- The latest Tauri executable started successfully in an isolated temporary `%APPDATA%` directory, created accounts/settings/profile storage there, remained alive during the smoke window, and was then stopped. The user's real launcher data was not touched.
- Verified the local CurseForge ZIP exists at `C:\Users\admin\Downloads\modpack\Cobblemon SMP VinaMC-7.0.0.zip` (192,108,813 bytes); its manifest declares MC 1.21.1, Fabric 0.20.1, 193 dependencies, and 32 JARs in overrides. The CurseForge public proxy returned a download URL for a real manifest dependency.
- Published and verified stable GitHub Release `modpack-v7.0.0` in `kingjar367/Cobblemon-SMP-Launcher-v2`. The asset `Cobblemon-SMP-VinaMC-7.0.0.zip` is 192,108,813 bytes and GitHub reports SHA-256 `352329de9efba603a940c31a458f0fe3e4020366262b21489d833236fd5cd00a`; verified against the public Releases API.
- Before the Release was published, the live `instances\cobblemon-smp` folder was inspected and found empty. The local ZIP was inspected without extracting or changing it; a post-release installer test is still pending.
- `git diff --check` passed. No migration changes have been committed or pushed.
- After adding the incremental ZIP reader and Tauri updater dependencies, `cargo fmt`, `cargo test` (13 passed), `cargo check`, `cargo clippy --all-targets --all-features -- -D warnings`, `npm run build`, `git diff --check`, and `npm run tauri:build -- --debug` passed. The latest debug NSIS installer is 4.70 MiB and MSI is 7.66 MiB under `D:\CobblemonSMP-CargoTarget\debug\bundle\`.
- Tauri updater production configuration is set to app identifier `com.kingjar.cobblemonsmp.launcher`, product name `Cobblemon SMP Launcher`, version `0.2.1`, the generated public key, and `createUpdaterArtifacts=true`. The signed NSIS setup executable is the updater payload and manual installer. Release `launcher-v0.2.1` is published; the public manifest reports version 0.2.1, points to the release executable, and contains the exact `.exe.sig` signature. Verified the signature key ID matches the configured public key, and the previous 0.2.0 signature uses the same key ID. Public manifest, release asset size, and HTTP availability checks passed. Actual in-place upgrade tests from 0.2.0 (Tauri) and the legacy Electron build are still pending.
- Independently downloaded the public 0.2.1 installer and verified it with the same `base64_to_string` + `minisign_verify` flow used by tauri-plugin-updater 2.14.1. Public key decode, signature decode, cryptographic signature verification, and signed-version binding all passed for the exact 4,157,548-byte release asset.
- Ran an isolated installer migration test: installed the packaged Electron 0.1.0 build into a temporary folder, installed the Tauri 0.2.1 NSIS installer over that same folder, and launched the resulting Tauri executable with an isolated `%APPDATA%`. Tauri remained alive; the legacy account, profile and settings fixtures were readable and preserved. The old Electron executable remains as an unreferenced file after in-place install, so cleanup/shortcut behavior still needs validation. The test used an explicit `/D` target path; it is not proof that the Electron updater's complete download-and-install path works in a real Electron process.
- The Electron preload exposes 122 APIs; the shared renderer references 54 API names. The Tauri command registry now also covers profile file directory listing and deletion. Missing/partial legacy surfaces include Java distribution management, profile file read/write/upload and content management, custom backgrounds, system/HWID/boost information, data sync/repair controls, profile analytics/history, Discord RPC, tray/single-instance lifecycle, Spiget search and the full local server manager. Keep Electron until these are either ported or deliberately removed from product scope with an approved UX change.
- Corrected Tauri's fresh-settings default `dataSyncEnabled` to `false`, matching Electron and avoiding accidental enablement of the deprecated ZIP sync path. Existing settings files are not rewritten by this default change.
- Incremental modpack update has not yet been tested end-to-end with a newer GitHub Release against an installed v7.0.0 instance. The HTTP Range mechanism itself was verified against the public v7.0.0 asset, but delta selection, file replacement/deletion, and rollback still require a real v7.0.1 test release.
- The debug bundle/installer and app-start smoke test are not evidence of a successful Minecraft launch. Keep Electron and its dependencies as the fallback until the release gate passes.
- C: had only about 0.14 GB free at the latest check. Rust tests/checks were moved to D: with debug info and incremental compilation disabled. Use the same `CARGO_TARGET_DIR=D:\CobblemonSMP-CargoTarget` approach for future builds; do not delete user data, modpack files, or existing installers to work around disk pressure.
# Current modpack distribution (0.2.16)

The CurseForge manifest/overrides importer and incremental managed-file updater
described in the historical migration notes below have been retired. The
current implementation selects a `CobblemonSMP-Full-X.Y.Z.zip` GitHub Release,
deletes the old `instances/cobblemon-smp` directory when a newer release is
detected, verifies the downloaded ZIP's published size and SHA-256, extracts
every regular instance file to staging, and installs the complete instance. It no
longer resolves CurseForge dependencies, filters override roots, merges
`servers.dat`, preserves an old `options.txt`, or checks per-file managed
hashes. See [GITHUB_MODPACK_RELEASES.md](GITHUB_MODPACK_RELEASES.md) for the
current archive contract.
