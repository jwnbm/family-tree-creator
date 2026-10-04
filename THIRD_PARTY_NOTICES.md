# Third-party notices — Slint acceptance preparation

Family Tree Creator application sources are MIT licensed, Copyright (c) 2026 Jin Watanabe. Distribute the complete [LICENSE](LICENSE) with binary and source packages. Dependency licenses remain separate from the application MIT license.

## Slint 1.18.0

Copyright © SixtyFPS GmbH <info@slint.dev>.

Selected desktop distribution license: **LicenseRef-Slint-Royalty-free-2.0**, Slint Royalty-free Desktop, Mobile, and Web Applications License, Version 2.0. The complete unmodified text is packaged in [docs/licenses/LicenseRef-Slint-Royalty-free-2.0.md](docs/licenses/LicenseRef-Slint-Royalty-free-2.0.md), copied from the locked Slint 1.18.0 crate. Official versioned source: [Slint v1.18.0 license](https://raw.githubusercontent.com/slint-ui/slint/v1.18.0/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).

The selected attribution route is license section 2(a): the official `AboutSlint` widget is available from top-level Help > About. It displays Slint's badge, version, and website. Keep the widget and upstream source copyright/license notices intact. The public download-badge alternative in section 2(b) is not the selected route. The license excludes standalone Slint redistribution, embedded-system use, and applications exposing Slint APIs; this application is a local desktop program.

The unmodified Made with Slint artwork included by the official widget is credited to SixtyFPS GmbH and Slint. Its Creative Commons Attribution-NoDerivatives 4.0 text is included at [docs/licenses/CC-BY-ND-4.0.txt](docs/licenses/CC-BY-ND-4.0.txt). The tagged [Slint v1.18.0 REUSE metadata](https://raw.githubusercontent.com/slint-ui/slint/v1.18.0/REUSE.toml) identifies `**/MadeWithSlint-**.svg` as CC-BY-ND-4.0, Copyright © SixtyFPS GmbH <info@slint.dev>. Artwork source: [Slint v1.18.0 common widgets](https://github.com/slint-ui/slint/tree/v1.18.0/internal/compiler/widgets/common). Do not replace or edit the official attribution artwork.

## Package verification still required

A historical pre-cutover locked Windows bundle was assembled locally: **460 package records / 859 byte-preserved notice files**, with **four named missing texts** (fax 0.2.6, fax_derive 0.2.0, hexf-parse 0.2.1, simd_helpers 0.1.0). It remains untouched, but does not describe the pruned lock graph or new `family-tree-creator.exe`. See the tracked [inventory/provenance and regeneration instructions](docs/dependency-notice-inventory.md); generated packages contain `docs/dependency-notices/INDEX.md` and `inventory.json`. This is **not a complete approved distribution license bundle**. Before any release, regenerate from the final locked Cargo dependency graph for each distributed platform/profile, resolve the four gaps or prove their final shipping exclusion, and verify required copyright, permission, warranty and NOTICE files for every shipped component (including native libraries and font assets). No standalone legacy Noto Sans JP font is copied; do not add it without the corresponding SIL OFL and attribution. Follow [distribution preparation](docs/slint-distribution.md), and record actual package inspection in the acceptance checklist. No package has been distributed or manually approved by this checkpoint.
