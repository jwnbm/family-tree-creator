# Windows candidate dependency-notice inventory

Historical package checkpoint date: **2026-10-04**, source **66e9e90** and pre-cutover release `slint_app.exe`. Counts/hashes/assets below describe the preserved old local candidate, **not the post-cutover executable or graph**. Current packaging expects `target/release/family-tree-creator.exe` and copies it as `family-tree-creator.exe`; build with `cargo build --locked --release -j 1` first. No fresh production notice/package wave is part of this code cutover. All manual checks and agreed-machine acceptance remain pending; no distribution is approved.

## Reproduce and inspect

From the redesign worktree, with its existing cached locked dependencies and release candidate:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-notice-tools.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/prepare-slint-acceptance-package.ps1 -FetchMissing
```

The first command tests actual collection/copy/link/path behavior against small supplied/missing fixtures. The second first runs `cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc`, copies cached notice texts, then retrieves only omitted texts from official GitHub repositories at each crate's `.cargo_vcs_info.json` publish SHA, never floating `main`/tags. Network reads need execution approval in Codex; no tool installation, package updates, crates, binaries, or source archives are downloaded. Timeout is 30 seconds per request; shared repository/commit lookups and identical files are reused. Two old zune packages have no repository field; their exact publish SHAs are resolved against the official `etemesi254/zune-image` repository already identified by the cached sibling crates. Any failed/missing lookup remains a named gap.

Each invocation creates a new `workspace/acceptance-package/slint-<timestamp>-<unique suffix>` directory; it rejects existing targets and traversal/absolute package names, and checks existing ancestors top-down for reparse points before creating output. Junctions at `workspace` or `acceptance-package` are rejected without touching their destinations. Bulk assets remain ignored. It copies the executable, application LICENSE, THIRD_PARTY_NOTICES, selected Slint/artwork license texts and acceptance/operator documents, preserving package-relative links. It never deletes, launches, publishes, signs, uploads, merges or pushes. To regenerate without repeated network reads from a previously generated, unchanged bundle:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/prepare-slint-acceptance-package.ps1 -NoticeCachePackage workspace/acceptance-package/win-notices-probe-20261004
```

The cache command above is a historical pre-cutover example, not a valid new-lock regeneration command. Reuse requires the same Cargo.lock hash, matching crate manifest/license metadata and every copied notice's SHA256; old caches are correctly rejected after lock pruning. Use the fresh collection command above for the new graph, or a cache generated with the same new lock. Keep cache and generated candidate paths distinct. `-MetadataPath` is available for exported metadata/fixture checks, but its manifest explicitly says this is **not a fresh locked Cargo verification**; actual candidate evidence uses the default locked command. `-CandidateExe` can select a separately built candidate; the collector does not assert the executable's source linkage or rebuild it.

The package contains `MANIFEST.json` (UTC/source commit/target/profile/tool hashes/lock and executable hashes/counts/unresolved crates/status), `SHA256SUMS.txt` (every file except itself), and `docs/dependency-notices/inventory.json` plus `INDEX.md` and Cargo.lock. Every inventory row records name/version/registry lock checksum/original and normalized license/manifest hash/resolved features/publish SHA/repository/crate-relative or upstream-relative notice path/source URL/content SHA256. No Cargo cache usernames or absolute machine paths are needed. An index/link pass proves reachable copied files, **not legal completeness**; `texts-collected-not-legal-signoff` is deliberate.

`AUTHORS`, `REUSE.toml` and `dep5` remain provenance/attribution evidence, but cannot alone clear a missing-text gap, whether supplied, fetched or reused from a pinned cache. Recognized LICENSE/COPYING/COPYRIGHT/NOTICE, declared `license_file`, native and font notice candidates still require inspection of their actual applicability and contents. The shared filename classification is not a legal-text parser or approval. Review-fix regression command above passed **18/18 tests (exit 0, 2026-10-04)**, including both real NTFS junction placements with untouched destinations, metadata-only pinned fallback, and supplied `LICENSES/AUTHORS` remaining unresolved.

## Historical pre-cutover inventory scope and hashes

The preserved conservative Windows pre-cutover superset contains **460 packages** (application plus runtime/build/dev/optional/legacy manifests), with **859 byte-preserved notice files**, **456 packages with collected text**, and **4 unresolved packages**. This is not the current graph or a claim that all 460 are linked into the candidate. Legacy deletion and lock pruning now require regeneration; the final distributable inventory must be reviewed separately.

- Cargo.lock SHA256: `924EF658876B0BD3B43EE3076C9D16EB6691CF861CA2EF6489C493E0A641A00D`.
- Existing release executable: **25,438,208 bytes**, SHA256 `C79922AF594CC3E0E6D09D9F5E60A64F2AEF8DF6B6315C04AB3676F5AFA72E02`.
- Generated inventory SHA256: `35E98E6E9CC6625E4891FAE96CA85D2317B7C509E984E921B6BF14E9073A3DB5`; local candidate verification checked **872 file checksums / 873 total files** (checksum list excludes itself), zero missing local Markdown targets and no absolute cache/machine paths in inventory/manifest.
- Source hash/provenance for each exact notice is in the reproducible inventory, not a handwritten generic-license substitution. Actual file checksums, tool hashes and generated inventory hash should be recorded during inspection of the newly generated package, since timestamps/documentation can change between packages.

SPDX alternatives are preserved, not silently collapsed to GPL: historical Cargo `MIT/Apache-2.0` slash spelling is displayed as `MIT OR Apache-2.0`; parentheses and `AND` requirements remain intact. This normalization is not an SPDX validator or legal decision. MIT/Apache alternatives' supplied texts are both retained; publishing requires a deliberate permissible choice and retained copyrights/NOTICE obligations. Slint alone has the documented selected **Royalty-free 2.0 desktop** route. GPL/other Slint texts in upstream LICENSES are retained evidence, not the application's selected license. Expressions including Unicode/font conjunctions require their additional notices too.

## Concrete unresolved texts — distribution blocked

The following cached crates supply license identifiers but no full crate copyright/permission/NOTICE text. One bounded exact-commit Git-tree inspection found no license/COPYING/NOTICE/copyright/CC0 files anywhere in the three untruncated trees (23/15/7 entries respectively); no floating-version or guessed generic license was substituted.

| Exact crate | Declared license | Official publish-commit provenance | Text still needed |
| --- | --- | --- | --- |
| fax 0.2.6 | MIT | [pdf-rs/fax](https://github.com/pdf-rs/fax/tree/40b226eb97b391355e971fd95a8dd532a4c127a0), crate at repository root | Exact-version MIT copyright and permission/disclaimer text |
| fax_derive 0.2.0 | MIT | Same publish SHA, crate at `derive` | Corresponding MIT copyright and permission/disclaimer text |
| hexf-parse 0.2.1 | CC0-1.0 | [lifthrasiir/hexf](https://github.com/lifthrasiir/hexf/tree/4225763d744183d720f575ae96d04161b4d08ea0) | Exact component's CC0 dedication/license evidence and full applicable text |
| simd_helpers 0.1.0 | MIT | [lu-zero/simd_helpers](https://github.com/lu-zero/simd_helpers/tree/ca1a2f84aa386d758e98f8a609d990263932fb85) | Exact-version MIT copyright and permission/disclaimer text |

Obtain approved exact-version texts/clarification before distributing these components, or prove their exclusion from the final post-cutover shipping graph and regenerate notices. No upstream contact has been made. These are concrete unresolved notices, not an assertion that their declared licenses are incompatible with MIT.

## Native components and assets

The historical bundle includes supplied nested notices as well as wrapper licenses: libsqlite3-sys 0.37.0's `sqlite3/sqlite3.h` preserves the native SQLite copyright-disclaimer/blessing header verbatim; SQLCipher's separate supplied LICENSE is retained conservatively without asserting that optional implementation is used. Image codec/graphics/native crates' LICENSE/COPYING/NOTICE files remain separate. Slint 1.18.0 selected license and official About artwork CC-BY-ND-4.0 texts/SixtyFPS credit are preserved. The old bundle's epaint_default_fonts 0.33.3 emoji MIT, Hack/Bitstream, SIL OFL/UFL and crate MIT/Apache notices are historical only; egui/epaint and the legacy Noto include_bytes entry point have now been removed. No `.ttf`/`.otf` font file or original NotoSansJP font is separately copied into the candidate.

`cargo tree --locked --offline --target x86_64-pc-windows-msvc --edges normal,build` does not contain skia-bindings/skia-safe/i-slint-renderer-skia; these appear in the conservative manifest superset only. Their Rust wrapper MIT text is collected, not a claim of complete native Skia third-party notices. Enabling/distributing that renderer would require its exact native source/third-party-license inventory before shipment. System-installed fonts/Windows libraries are not copied, and the inventory does not grant rights to redistribute them.

MSVC `dumpbin /DEPENDENTS target/release/slint_app.exe` reports Windows system APIs/OpenGL/DirectWrite and **VCRUNTIME140.dll/UCRT** imports. These DLLs are not packaged: the supported Windows acceptance environment must have the x64 Microsoft VC runtime installed. Do not add runtime/OS DLLs later without separately checking Microsoft's applicable redistribution terms/notices. Actual manual launch on a clean supported machine, native/font/asset matching, Help/About artwork inspection, the four notice gaps and final package sign-off remain pending. Checksums are integrity records, not a signature or legal guarantee.
