// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later
use ferrum_core::rsx;
fn main() {
    let _x = rsx! { Portal { href: "x" } { div {} } };
}
