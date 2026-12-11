//! Parsing the IP range to scan and auto-detecting the local network of the running machine.

use std::net::{IpAddr, Ipv4Addr};

use crate::error::{CoreError, Result};

/// Default port of the ZKTeco protocol.
pub const DEFAULT_PORT: u16 = 4370;
/// Limit on the number of addresses in a single scan.
pub const MAX_HOSTS: usize = 65_536;

/// Parse the string entered by the user into a list of `(ip, port)`.
///
/// Supports (separated by commas, semicolons or whitespace):
/// - CIDR: `192.168.1.0/24`
/// - Full range: `192.168.1.10-192.168.1.60`
/// - Shorthand range: `192.168.1.10-60`
/// - A single address: `192.168.1.201` or `192.168.1.201:4370`
pub fn parse_targets(input: &str, default_port: u16) -> Result<Vec<(String, u16)>> {
    let mut out: Vec<(String, u16)> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for raw in input.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let (body, port) = split_port(token, default_port)?;
        for ip in expand(body)? {
            if out.len() >= MAX_HOSTS {
                return Err(CoreError::InvalidInput(format!(
                    "too many addresses (limit {MAX_HOSTS})"
                )));
            }
            if seen.insert((u32::from(ip), port)) {
                out.push((ip.to_string(), port));
            }
        }
    }

    if out.is_empty() {
        return Err(CoreError::InvalidInput("empty address range".to_string()));
    }
    Ok(out)
}

/// Split off the trailing `:port` part of the token.
fn split_port(token: &str, default_port: u16) -> Result<(&str, u16)> {
    match token.rsplit_once(':') {
        Some((body, p)) if !body.is_empty() => {
            let port: u16 = p
                .parse()
                .map_err(|_| CoreError::InvalidInput(format!("bad port: {token}")))?;
            if port == 0 {
                return Err(CoreError::InvalidInput(format!("bad port: {token}")));
            }
            Ok((body, port))
        }
        _ => Ok((token, default_port)),
    }
}

/// Expand one token (CIDR / range / single IP) into a list of IPv4 addresses.
fn expand(body: &str) -> Result<Vec<Ipv4Addr>> {
    if let Some((base, prefix)) = body.split_once('/') {
        let base: Ipv4Addr = base
            .parse()
            .map_err(|_| CoreError::InvalidInput(format!("bad IP: {base}")))?;
        let prefix: u32 = prefix
            .parse()
            .map_err(|_| CoreError::InvalidInput(format!("bad prefix: {prefix}")))?;
        if prefix > 32 {
            return Err(CoreError::InvalidInput(format!("prefix > 32: /{prefix}")));
        }
        let mask: u32 = if prefix == 0 {
            0
        } else {
            u32::MAX << (32 - prefix)
        };
        let network = u32::from(base) & mask;
        let broadcast = network | !mask;
        let (start, end) = if prefix <= 30 {
            (network + 1, broadcast - 1)
        } else {
            (network, broadcast)
        };
        let mut out = Vec::new();
        for value in start..=end {
            out.push(Ipv4Addr::from(value));
            if out.len() > MAX_HOSTS {
                return Err(CoreError::InvalidInput(format!(
                    "range too large (limit {MAX_HOSTS})"
                )));
            }
        }
        return Ok(out);
    }

    if let Some((a, b)) = body.split_once('-') {
        let start: Ipv4Addr = a
            .parse()
            .map_err(|_| CoreError::InvalidInput(format!("bad start IP: {a}")))?;
        let b = b.trim();
        let end: Ipv4Addr = if b.contains('.') {
            b.parse()
                .map_err(|_| CoreError::InvalidInput(format!("bad end IP: {b}")))?
        } else {
            let last: u8 = b
                .parse()
                .map_err(|_| CoreError::InvalidInput(format!("bad last octet: {b}")))?;
            let mut octets = start.octets();
            octets[3] = last;
            Ipv4Addr::from(octets)
        };
        if u32::from(end) < u32::from(start) {
            return Err(CoreError::InvalidInput(format!("reversed range: {body}")));
        }
        let mut out = Vec::new();
        for value in u32::from(start)..=u32::from(end) {
            out.push(Ipv4Addr::from(value));
            if out.len() > MAX_HOSTS {
                return Err(CoreError::InvalidInput(format!(
                    "range too large (limit {MAX_HOSTS})"
                )));
            }
        }
        return Ok(out);
    }

    let ip: Ipv4Addr = body
        .parse()
        .map_err(|_| CoreError::InvalidInput(format!("bad IP: {body}")))?;
    Ok(vec![ip])
}

/// Local IP of the running machine (IPv4).
pub fn local_ipv4() -> Option<Ipv4Addr> {
    match local_ip_address::local_ip().ok()? {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(_) => None,
    }
}

/// Guess the local network range as `/24` from the machine IP, e.g. `192.168.1.0/24`.
pub fn local_network_cidr() -> Option<String> {
    let ip = local_ipv4()?;
    let o = ip.octets();
    Some(format!("{}.{}.{}.0/24", o[0], o[1], o[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_ip() {
        let targets = parse_targets("192.168.1.5", DEFAULT_PORT).unwrap();
        assert_eq!(targets, vec![("192.168.1.5".to_string(), DEFAULT_PORT)]);
    }

    #[test]
    fn parses_cidr_and_skips_network_broadcast() {
        let targets = parse_targets("192.168.1.0/30", DEFAULT_PORT).unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].0, "192.168.1.1");
        assert_eq!(targets[1].0, "192.168.1.2");
    }

    #[test]
    fn parses_range_with_short_form() {
        let targets = parse_targets("10.0.0.10-12", DEFAULT_PORT).unwrap();
        assert_eq!(targets.len(), 3);
        assert_eq!(targets[2].0, "10.0.0.12");
    }

    #[test]
    fn parses_port_override_and_dedupes() {
        let targets =
            parse_targets("10.0.0.1:4371, 10.0.0.1:4371, 10.0.0.1", DEFAULT_PORT).unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].1, 4371);
        assert_eq!(targets[1].1, DEFAULT_PORT);
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(parse_targets("", DEFAULT_PORT).is_err());
        assert!(parse_targets("300.1.1.1", DEFAULT_PORT).is_err());
        assert!(parse_targets("10.0.0.9-10.0.0.1", DEFAULT_PORT).is_err());
        assert!(parse_targets("10.0.0.0/33", DEFAULT_PORT).is_err());
    }
}
