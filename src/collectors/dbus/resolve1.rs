// Copyright 2027 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! org.freedesktop.resolve1 D-Bus collector.

use super::blocking::{Connection, Proxy};
use anyhow::{Context, Result};
use guestkit_agent_protocol::DnsHealth;
use std::net::IpAddr;

/// `DNS` is `a(iiay)`: interface index, address family, address bytes.
type ResolvedServer = (i32, i32, Vec<u8>);
/// `Domains` is `a(isb)`: interface index, domain, routing-only.
type ResolvedDomain = (i32, String, bool);

/// Fails when systemd-resolved cannot be asked, which is not the same as it
/// having no servers.
pub fn collect_dns_health() -> Result<DnsHealth> {
    let conn = Connection::system().context("connect to system dbus")?;
    let proxy = Proxy::new(
        &conn,
        "org.freedesktop.resolve1",
        "/org/freedesktop/resolve1",
        "org.freedesktop.resolve1.Manager",
    )?;

    let servers: Vec<ResolvedServer> = proxy.get_property("DNS").context("read DNS")?;
    let domains: Vec<ResolvedDomain> = proxy.get_property("Domains").unwrap_or_default();
    let dnssec: String = proxy.get_property("DNSSEC").unwrap_or_default();
    let llmnr: String = proxy.get_property("LLMNR").unwrap_or_default();
    let mdns: String = proxy.get_property("MulticastDNS").unwrap_or_default();

    let dns_servers = server_addresses(&servers);
    let mut errors = Vec::new();
    if dns_servers.is_empty() {
        errors.push("no DNS servers configured in systemd-resolved".into());
    }

    Ok(DnsHealth {
        dns_servers,
        search_domains: domain_names(domains),
        dnssec,
        llmnr,
        mdns,
        errors,
    })
}

/// Each address once: the same server can be listed for several links.
fn server_addresses(servers: &[ResolvedServer]) -> Vec<String> {
    let mut out = Vec::new();
    for (_, _, bytes) in servers {
        let address = if let Ok(v4) = <[u8; 4]>::try_from(bytes.as_slice()) {
            IpAddr::from(v4)
        } else if let Ok(v6) = <[u8; 16]>::try_from(bytes.as_slice()) {
            IpAddr::from(v6)
        } else {
            continue;
        };
        let address = address.to_string();
        if !out.contains(&address) {
            out.push(address);
        }
    }
    out
}

fn domain_names(domains: Vec<ResolvedDomain>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, name, _) in domains {
        // "." only routes lookups; it is not a search domain.
        if name != "." && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_domains_from_resolved() {
        let v6 = vec![0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        let servers = [
            (2, 2, vec![10, 43, 0, 10]),
            (0, 2, vec![10, 43, 0, 10]),
            (2, 10, v6),
            (2, 2, vec![1]),
        ];
        assert_eq!(server_addresses(&servers), ["10.43.0.10", "fd00::1"]);
        let domains = vec![(2, "lan".to_string(), false), (2, ".".to_string(), true)];
        assert_eq!(domain_names(domains), ["lan"]);
    }
}
