# Slint desktop distribution preparation

The application stays MIT. The selected Slint 1.18.0 desktop license is LicenseRef-Slint-Royalty-free-2.0, section 2(a) attribution through the official AboutSlint widget in top-level Help > About. This decision does not require changing application source to GPL. [Exact tagged license](https://raw.githubusercontent.com/slint-ui/slint/v1.18.0/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md), [official widget documentation](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/misc/aboutslint/), and tagged [REUSE attribution metadata](https://raw.githubusercontent.com/slint-ui/slint/v1.18.0/REUSE.toml) were checked on 2026-10-04, together with the installed locked 1.18.0 crate/widget sources. REUSE assigns the unmodified MadeWithSlint SVGs CC-BY-ND-4.0 and SixtyFPS copyright.

Section 2(a) requires the widget's menu-accessible display; packaging a license file alone does not establish that attribution. Section 3 preserves Slint source notices and limits standalone toolkit/API and embedded uses. MIT requires the complete application copyright and permission notice in copies. Keep the application LICENSE and the selected Slint text separate, include official artwork attribution/license, and inspect all transitive licenses before shipping. [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) states the preparation's current coverage and its limits.

## Local package preparation (no publication)

The retained legacy binary is still the default entry point. Until accepted cutover, explicitly build the candidate:

```powershell
cargo build --locked --release -j 1 --bin slint_app
```

Use a new empty package folder under the acceptance workspace. Copy `target/release/slint_app.exe`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, and the entire `docs/licenses` directory while preserving the notice links' relative paths. Copy `docs/slint-distribution.md` as operator documentation. The `.slint` UI, translations and AboutSlint artwork are bundled by the Slint compiler; no Slint SDK/source distribution is needed by the end user. Do not copy personal SQLite files, settings, original photos, debug logs, or unneeded legacy resources. After the real entry-point cutover, rebuild the final supported executable and update package names/inventory accordingly.

Inspect `cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc` and `cargo tree --locked --target x86_64-pc-windows-msvc` for the release graph. The pre-cutover graph still includes egui/eframe/serde_json; do not treat it as the final post-cutover inventory. A license collector such as cargo-about can assist, but a Cargo SPDX field alone is not a substitute for copyright/permission/NOTICE texts. Collect notices from each exact resolved crate's `LICENSE*`, `COPYING*`, and `NOTICE*`, including bundled SQLite, image codecs, graphics/system libraries and any assets. Resolve alternative licenses deliberately and inspect packages with missing/custom license metadata. Record inventory commit/platform/profile/tool and license-source paths. Include the resulting complete third-party bundle in the package before confirming notices.

## Required inspection before distribution or deletion

1. In a clean acceptance folder, launch the candidate executable on a Windows interactive desktop. Open top-level Help > About and confirm the official Made with Slint badge, version/site, MIT notice and selected Slint license label are actually visible. Inspect Japanese/English and default/high contrast; Close must preserve the selected editor and edits.
2. Open packaged LICENSE, THIRD_PARTY_NOTICES.md, docs/licenses/LicenseRef-Slint-Royalty-free-2.0.md, docs/licenses/CC-BY-ND-4.0.txt, and the generated complete dependency bundle. Verify links/contents, exact versions and preserved copyright/disclaimers. Match any packaged fonts and native assets to their notices.
3. Run every manual parity row in [slint-parity-checklist.md](acceptance/slint-parity-checklist.md), record tester/date/commit/evidence, and qualify the user-agreed representative PC. Complete automated pre-deletion gates as well.
4. Only after all gates pass may the explicitly listed obsolete code/dependencies be removed and entry point renamed. Re-run post-deletion gates, inspect inverse dependencies, rebuild the final package and re-check its actual Help/About route/notices. Do not publish, upload, sign, merge or push as part of acceptance preparation.

Current status: application/Slint/license-artwork notice files are prepared. Actual menu rendering/manual parity, representative-PC agreement, complete transitive inventory and final package inspection remain **PENDING**. No claim of completed distribution compliance is made.
