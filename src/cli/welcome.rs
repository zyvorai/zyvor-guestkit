// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! No-subcommand welcome banner.

use crate::cli::invocation;
use colored::Colorize;

const ORANGE: u8 = 222;
const ORANGE_G: u8 = 115;
const ORANGE_B: u8 = 86;

/// Print quick-start help when invoked with no subcommand.
pub fn print_welcome() {
    let bin = invocation::name();
    let orange = |s: &str| s.truecolor(ORANGE, ORANGE_G, ORANGE_B);

    // The box is sized from its text, so it stays square for guestkit, guestctl or any other name.
    let title = format!("{bin} — Guest VM disk inspection & manipulation");
    let inner = title.chars().count() + 4;
    let bar = "─".repeat(inner);

    println!();
    println!(
        "{}",
        format!("╭{bar}╮").truecolor(ORANGE, ORANGE_G, ORANGE_B)
    );
    println!(
        "{}  {}  {}",
        orange("│"),
        title.replacen(bin, &orange(bin).bold().to_string(), 1),
        orange("│")
    );
    println!(
        "{}",
        format!("╰{bar}╯").truecolor(ORANGE, ORANGE_G, ORANGE_B)
    );
    println!();
    println!("{}", "Common workflows:".bold());

    let rows: [(&str, &str); 7] = [
        (
            "doctor disk.qcow2 --target kvm",
            "Boot assurance score before migration",
        ),
        (
            "migrate-plan disk.vmdk --target proxmox",
            "Hypervisor-aware migration plan",
        ),
        ("inspect disk.qcow2", "Inspect a disk image"),
        ("tui disk.qcow2", "Interactive dashboard"),
        ("shell disk.qcow2", "REPL shell"),
        ("diff before.qcow2 after.qcow2", "Compare two images"),
        ("plan preview plan.json", "Remediation plans"),
    ];
    let width = rows
        .iter()
        .map(|(c, _)| invocation::example(c).chars().count())
        .max()
        .unwrap_or(0);
    for (cmd, what) in rows {
        let line = invocation::example(cmd);
        let pad = " ".repeat(width - line.chars().count());
        println!("  {}{pad}  {what}", orange(&line).dimmed());
    }
    println!();
    println!(
        "  {}  Shorthand: pass a disk image path to run inspect",
        "Tip:".yellow()
    );
    println!("  {}", orange(&invocation::example("disk.qcow2")).dimmed());
    println!();
    println!(
        "  {}  Full command list",
        orange(&invocation::example("commands")).dimmed()
    );
    println!(
        "  {}  All flags and subcommands",
        orange(&format!("{bin} --help")).dimmed()
    );
    println!();
}
