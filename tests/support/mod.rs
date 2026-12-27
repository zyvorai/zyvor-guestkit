// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Shared by the disk-image tests.

/// Whether this process may attach disk images. The tests that create, mount or
/// write to one need the loop and NBD devices: root, or what CI's test step sets up.
///
/// Without it they return early and say so. `GUESTKIT_REQUIRE_DISK_ACCESS=1`
/// makes them run and fail instead, so a CI job cannot skip them unnoticed.
pub fn disk_access() -> bool {
    let available = std::env::var_os("GUESTKIT_REQUIRE_DISK_ACCESS").is_some()
        || std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/loop-control")
            .is_ok();
    if !available {
        eprintln!("SKIPPED: no access to /dev/loop-control (needs root)");
    }
    available
}
