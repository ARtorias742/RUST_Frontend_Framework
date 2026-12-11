# Ferrum Licensing

Copyright (c) 2025-2026 Ferrum contributors. All rights reserved, except as
expressly licensed below.

Ferrum is **dual-licensed**:

1. **Open source — AGPL-3.0-or-later.** This repository (crates, examples,
   CLI, VS Code extension, tooling, and documentation sources; the
   `website-next/` marketing site and anything under `node_modules/` are
   excluded and covered separately) is free software licensed under the
   GNU Affero General Public License, version 3 or (at your option) any
   later version. The complete text is in [LICENSE](LICENSE). You may
   copy, modify, and distribute it, and run a modified version over a
   network, provided you comply with the AGPL — in particular: you must
   make the complete corresponding source code of the (modified) program
   available to its users under the AGPL, preserve copyright and license
   notices, and license derivative works under the AGPL. The AGPL is a
   full copyleft license: the software, and works based on it, must remain
   free. It comes with **no warranty** (see AGPL §§15–16).

2. **Commercial license — from the copyright holder.** The AGPL does not
   forbid earning money with Ferrum; it forbids keeping Ferrum (or a work
   based on it) closed while doing so. If you want to use Ferrum in a
   commercial product on terms the AGPL does not allow — for example
   embedding it in a proprietary/closed-source product you sell, offering
   a hosted/network service based on it without disclosing your source, or
   using it in any other way that is incompatible with AGPL obligations —
   you need a **separate written commercial license from the copyright
   holder** instead of (not in addition to complying with) the AGPL. Using
   Ferrum for commercial monetary gain on non-AGPL terms without such an
   agreement is not licensed. To request one, open an issue or discussion
   titled "Commercial license request" at
   https://github.com/ARtorias742/RUST_Frontend_Framework — the maintainer
   (the copyright holder) will respond with terms. No commercial rights are
   granted by the AGPL text itself, by this document, or by silence.

Because the copyright holder owns the Ferrum copyright, the holder may use
Ferrum in private and commercial projects under whatever terms the holder
chooses, including in a separate private repository built on this code.
AGPL obligations bind licensees; they do not restrict the licensor's own
use of their work. (Contributors grant the rights needed for this in
"Contributions", below.)

## Trademarks

The AGPL does not grant trademark rights. The name "Ferrum", the project
logo, and any branding in this repository remain the property of the
copyright holder. You may not use them to market a competing or derivative
product in a way that implies endorsement by, or affiliation with, the
Ferrum project, and you must remove branding when representing a modified
version as your own product (cf. AGPL §7).

## Contributions

Ferrum can only be offered under both licenses above if contributors do not
sign away that ability. By submitting a contribution (pull request, patch,
or other material) to this repository you agree that:

- your contribution is licensed under AGPL-3.0-or-later, and
- you grant the copyright holder the right to sublicense your contribution
  under the AGPL **and** under separate commercial terms (i.e., to include
  it in commercially licensed releases), and
- you have the right to grant the above (including, where applicable, your
  employer's permission; see the "How to Apply" appendix in LICENSE).

If you cannot agree to this, do not contribute, or state your terms before
contributing. See also [CONTRIBUTING.md](CONTRIBUTING.md).

## Earlier releases

Releases of Ferrum distributed before the license change recorded in
[CHANGELOG.md](CHANGELOG.md) were licensed under the Apache License, Version
2.0. A license change cannot retroactively relicense copies already
distributed: those earlier releases remain available under their original
Apache-2.0 terms for the code exactly as distributed. The AGPL terms above
apply to this repository from the license-change commit onward. New code in
old modules is under the new terms; when in doubt, the SPDX header on the
file governs that file.

## Third-party components

Ferrum depends on third-party crates/packages (e.g. wasm-bindgen, web-sys,
axum) under their own licenses — mostly permissive (MIT/Apache-2.0/BSD) —
which remain in force and are listed by the SBOM tooling and constrained by
[deny.toml](deny.toml). Benchmark harnesses under `benchmarks/compare/`
contain minimal sample glue written for this repository; the frameworks
they measure retain their own licenses and terms. Nothing in this document
grants rights in third-party code.

## No legal advice

This document is a plain-language summary of the project's licensing
model. The AGPL text in [LICENSE](LICENSE) controls for the open-source
license, and a signed commercial agreement controls for commercial use.
This summary is not legal advice; consult a lawyer about your situation.
