# CurseForge pre-submission audit — 2026-12-20

## Source archive inspected

- `C:\Users\admin\Downloads\modpack\Cobblemon SMP VinaMC (IMPORT).zip`
- Archive size: 266,129,317 bytes.
- Root contains `manifest.json` and `modlist.html`.
- Pack metadata: `Cobblemon SMP VinaMC`, version `7.0.0`, author `KingJar`.
- Minecraft `1.21.1`, Fabric loader declared as `0.20.1`.
- Manifest declares 193 required CurseForge file dependencies.
- `overrides/mods/` contains 32 JARs; there are also 9 JARs outside that folder, including an old Fabric Loader `0.19.5` and ASM/Fabric libraries.

## Blocking policy checks

CurseForge's current Minecraft moderation policy requires packs to be exported by the CurseForge App, prohibits manually modifying the generated manifest, requires CurseForge-hosted mods to be referenced through the manifest, and allows non-CurseForge override mods only when they are on the approved list. Its third-party guidance additionally requires open-use licensing equivalent to MIT/GPL (or the specific approved author permission) and rejects personal permissions as a substitute for list approval.

Therefore, this IMPORT archive is **not ready for upload**. Do not upload it as-is and do not hand-edit its manifest to try to pass moderation.

## JAR metadata extracted from the archive

The license values below come from each JAR's `fabric.mod.json`; they are not proof that the mod is approved for CurseForge distribution. Approval-list membership has not yet been verified.

| JAR | Mod ID | Declared license | Initial handling |
|---|---|---|---|
| `BiomesOPlenty-fabric-1.21.1-21.1.0.14.jar` | `biomesoplenty` | All Rights Reserved | CurseForge-hosted; add through CurseForge App, not overrides |
| `cobbleauction-1.0.0.jar` | `cobbleauction` | All rights reserved | Custom VinaMC mod; no public distribution license found in metadata; hold |
| `cobblebuilds-leaders-0.1.2-hf.2.jar` | `mr_cobblebuilds_leaders` | GPL-3.0-or-later | Modrinth-origin; approved-list status unverified |
| `cobbledollars_notes-1.5.1.jar` | `cobbledollars_ticket` | MIT | Approved-list status unverified |
| `CobbleLibs-1.7.3-1.21.1-fabric-1.0.7.jar` | `cobblelibs` | MIT | Approved-list status unverified |
| `cobblemon-additions-4.3.0.jar` | `cobblemon-additions` | ARR | Hold; do not redistribute without an accepted public license/approval |
| `cobblemon-battle-positions-1.1.3.jar` | `cobblemonbattlepositions` | MIT | Approved-list status unverified |
| `cobblemonextendedbattleui-0.10.0.jar` | `cobblemonextendedbattleui` | MIT | Approved-list status unverified |
| `cobblemon-horizon-mons-1.1.1.jar` | `mr_cobblemon_horizonmons` | ARR | Hold; do not redistribute without accepted public license/approval |
| `cobblemonpokemonbadges-fabric-0.1.1.jar` | `cobblemonpokemonbadges` | ARR | Hold; do not redistribute without accepted public license/approval |
| `cobblemon-trainer-battle-1.11.13+1.8.4.jar` | `cobblemontrainerbattle` | GPL-3.0 | Approved-list status unverified |
| `CobblemonWildLoot-fabric-1.0.5.jar` | `cobblemonwildloot` | MIT | Approved-list status unverified |
| `Cobbreeding-fabric-2.4.1.jar` | `cobbreeding` | MIT | Approved-list status unverified |
| `craftemon-1.9.1.jar` | `mr_craftemon` | ARR | Hold; do not redistribute without an accepted public license/approval |
| `fabric-permissions-api-0.3.1.jar` | `fabric-permissions-api-v0` | MIT | Approved-list status unverified |
| `fakemon-iron-and-gold-2.2.jar` | `mr_fakemon_ironandgold` | ARR | Hold; do not redistribute without an accepted public license/approval |
| `GlitchCore-fabric-1.21.1-2.1.0.2.jar` | `glitchcore` | All Rights Reserved | CurseForge-hosted; add through CurseForge App, not overrides |
| `Impactor-Fabric-5.3.5+1.21.1.jar` | `impactor` | MIT | Approved-list status unverified |
| `infinite-music-0.4.6.jar` | `infinite-music` | MIT | Approved-list status unverified; verify music redistribution rights too |
| `interactic-renewed-0.2.5+1.21.1.jar` | `interactic` | MIT | Approved-list status unverified |
| `lasers-fakemon-pack-1.6.jar` | `mr_lasers_fakemonpack` | ARR | Hold; do not redistribute without an accepted public license/approval |
| `missingmons-cobblemon-3.6.1.jar` | `mr_missingmons_cobblemon` | LicenseRef-Missingmon-Asset-Use-License | Hold; inspect the referenced license and approved-list status |
| `moar-concrete-1.3.1.jar` | `moarconcrete` | MIT | Approved-list status unverified |
| `nethermap-4.0.0-1.21.1.jar` | `nethermap` | MIT | Approved-list status unverified |
| `neuromon-fabric-1.0.0.jar` | `neuromon` | MPL-2.0 | Approved-list status unverified |
| `pokedexrewards-1.1.1.jar` | `pokedexrewards` | All-Rights-Reserved | Hold; do not redistribute without an accepted public license/approval |
| `TerraBlender-fabric-1.21.1-4.1.0.8.jar` | `terrablender` | LGPLv3 | CurseForge-hosted; add through CurseForge App, not overrides |
| `tmcraft-1.4.19+1.8.4.jar` | `tmcraft` | GPL-3.0 | Approved-list status unverified |
| `toons-mons-1.7.1.jar` | `mr_toons_mons` | ARR | Hold; do not redistribute without an accepted public license/approval |
| `vinamc-coin-gui-1.0.0.jar` | `vinamc_coin_gui` | Not declared | Custom VinaMC mod; obtain and document a distribution license before public upload |
| `vinamc-coin-ui-1.0.0.jar` | `vinamc_coin_ui` | Not declared | Custom VinaMC mod; obtain and document a distribution license before public upload |
| `vinamc-premium-keys-client-0.1.0.jar` | `vinamc_premium_keys_client` | Not declared | Custom VinaMC mod; obtain and document a distribution license before public upload |

## Structural concerns

- The manifest declares Fabric `0.20.1`, but `overrides/libraries/` contains Fabric Loader `0.19.5` and old loader/runtime libraries. These must not be copied as overrides; the CurseForge App must install the selected loader version.
- `CustomSkinLoader/Core/CustomSkinLoader-Common.jar` is outside the standard `mods/` location. Confirm its source, license and whether it is actually required before deciding how it should be delivered.
- The 3 VinaMC custom JARs have no license metadata. Being authored by the pack owner does not automatically make their public redistribution terms clear; add an explicit license/permission notice to each project before public distribution.
- The separate FULL FILE archive contains `ATM x MSD [v5.0].jar`, which is not present in this IMPORT manifest. Server-operation permission is not the same as permission to redistribute the JAR in a public client modpack. Keep it out unless the author's published terms explicitly permit this distribution channel or CurseForge accepts the required documentation.

## Recommended publication path

1. Install/sign in to the official CurseForge App and import the existing profile.
2. For every JAR hosted on CurseForge, install the matching project/version through **Add More Content** so the App generates the manifest entry.
3. Check each remaining non-CurseForge JAR against the official Approved Non-CurseForge Mods list. Do not assume MIT/GPL alone means it is already approved.
4. Remove or replace unapproved/ARR items, or have their authors submit them for approval. CurseForge says personal permissions are not accepted as a substitute for the approval list.
5. Export with **Share Profile → Export as .zip**. Do not edit the App-generated manifest.
6. Create the new Modpack project in the CurseForge Authors Dashboard, upload the exported ZIP, and wait for moderation. The project ID becomes available only after the project is created; the file still needs approval before it is publicly available.

## Prepared project metadata (draft)

- Proposed title: `VinaMC Cobblemon SMP`
- Summary: `A multiplayer-focused Cobblemon adventure built for the VinaMC community, with custom progression, quality-of-life features, and a curated Fabric experience.`
- Description must be in English first, describe the actual included features, credit non-CurseForge authors, and disclose the official server connection without implying affiliation with the Cobblemon authors.
- Required avatar: square image, at least 400×400 pixels, not a blank image, and must not contain copyrighted Pokémon artwork/logos unless the relevant rights allow it.

## Current status

- Workspace: `C:\Users\admin\Downloads\launcher`
- CurseForge App detected in common install locations: no.
- CurseForge author dashboard login/project creation: not performed.
- Project ID: not yet assigned.
- Upload status: blocked pending app export and third-party mod clearance.
