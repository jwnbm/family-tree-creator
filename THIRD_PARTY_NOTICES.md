# Third-party notices — Slint acceptance preparation

Family Tree Creator application sources are MIT licensed, Copyright (c) 2026 Jin Watanabe. Distribute the complete [LICENSE](LICENSE) with binary and source packages. Dependency licenses remain separate from the application MIT license.

## Slint 1.18.0

Copyright © SixtyFPS GmbH <info@slint.dev>.

Selected desktop distribution license: **LicenseRef-Slint-Royalty-free-2.0**, Slint Royalty-free Desktop, Mobile, and Web Applications License, Version 2.0. The complete unmodified text is packaged in [docs/licenses/LicenseRef-Slint-Royalty-free-2.0.md](docs/licenses/LicenseRef-Slint-Royalty-free-2.0.md), copied from the locked Slint 1.18.0 crate. Official versioned source: [Slint v1.18.0 license](https://raw.githubusercontent.com/slint-ui/slint/v1.18.0/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).

The selected attribution route is license section 2(a): the official `AboutSlint` widget is available from top-level Help > About. It displays Slint's badge, version, and website. Keep the widget and upstream source copyright/license notices intact. The public download-badge alternative in section 2(b) is not the selected route. The license excludes standalone Slint redistribution, embedded-system use, and applications exposing Slint APIs; this application is a local desktop program.

The unmodified Made with Slint artwork included by the official widget is credited to SixtyFPS GmbH and Slint. Its Creative Commons Attribution-NoDerivatives 4.0 text is included at [docs/licenses/CC-BY-ND-4.0.txt](docs/licenses/CC-BY-ND-4.0.txt). The tagged [Slint v1.18.0 REUSE metadata](https://raw.githubusercontent.com/slint-ui/slint/v1.18.0/REUSE.toml) identifies `**/MadeWithSlint-**.svg` as CC-BY-ND-4.0, Copyright © SixtyFPS GmbH <info@slint.dev>. Artwork source: [Slint v1.18.0 common widgets](https://github.com/slint-ui/slint/tree/v1.18.0/internal/compiler/widgets/common). Do not replace or edit the official attribution artwork.

## Package verification still required

This preparation notice covers the application and selected Slint attribution; it is **not a complete transitive dependency license bundle**. Before any release, generate an inventory from the final locked Cargo dependency graph for each distributed platform/profile and include required copyright, permission, warranty and NOTICE files for every shipped component (including native libraries and any font assets). Do not ship the legacy Noto Sans JP font with the Slint-only package unless the corresponding SIL OFL and attribution are included. Follow [distribution preparation](docs/slint-distribution.md), and record package inspection in the acceptance checklist. No package has been distributed or approved by this checkpoint.
