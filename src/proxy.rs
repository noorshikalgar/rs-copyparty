//! Who is really asking when a reverse proxy sits in front.
//!
//! `[server] trusted_proxies = ["172.18.0.2", "10.0.0.0/8"]` names the proxies whose `X-Forwarded-For` we believe.
//! From anyone else the header is ignored: a visitor could write any address into it and dodge the lockout.

use std::{net::IpAddr, sync::Once};

use axum::http::HeaderMap;

/// An address or a range like `10.0.0.0/8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Net {
    addr: IpAddr,
    bits: u8,
}

fn prefix(a: IpAddr, bits: u8) -> (bool, u128) {
    let (v6, n, width) = match a {
        IpAddr::V4(x) => (false, u32::from(x) as u128, 32),
        IpAddr::V6(x) => (true, u128::from(x), 128),
    };
    (v6, n.checked_shr(width - bits as u32).unwrap_or(0))
}

impl Net {
    pub fn parse(s: &str) -> Option<Net> {
        let (a, bits) = match s.trim().split_once('/') {
            Some((a, b)) => (a, Some(b.parse::<u8>().ok()?)),
            None => (s.trim(), None),
        };
        let addr: IpAddr = a.parse().ok()?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let bits = bits.unwrap_or(max);
        (bits <= max).then_some(Net { addr, bits })
    }

    fn contains(&self, ip: IpAddr) -> bool {
        prefix(self.addr, self.bits)
            == prefix(ip, self.bits.min(if ip.is_ipv4() { 32 } else { 128 }))
    }
}

/// `1.2.3.4`, `1.2.3.4:5678`, `::1`, `[::1]:5678`
fn addr(s: &str) -> Option<IpAddr> {
    let s = s.trim();
    s.parse::<IpAddr>()
        .ok()
        .or_else(|| s.parse::<std::net::SocketAddr>().ok().map(|a| a.ip()))
        .map(|ip| ip.to_canonical())
}

/// The visitor's address. Proxies append to `X-Forwarded-For`, so it is read from the right:
/// the first address that isn't one of our proxies is the visitor. What stands left of it is hearsay.
pub fn client(peer: IpAddr, headers: &HeaderMap, trusted: &[Net]) -> IpAddr {
    let peer = peer.to_canonical();
    let ours = |ip: IpAddr| trusted.iter().any(|n| n.contains(ip));
    let mut hops = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .collect::<Vec<_>>();
    if !ours(peer) {
        if !hops.is_empty() {
            static HINT: Once = Once::new();
            HINT.call_once(|| {
                tracing::warn!(
                    "{peer} sends X-Forwarded-For but is not in trusted_proxies. If it is your reverse proxy, add \
                     trusted_proxies = [\"{peer}\"] under [server]; until then everyone behind it shares one sign-in lockout"
                )
            });
        }
        return peer;
    }
    let mut who = peer;
    while let Some(ip) = hops.pop().and_then(addr) {
        who = ip;
        if !ours(ip) {
            break;
        }
    }
    who
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(peer: &str, xff: &[&str], trusted: &[&str]) -> String {
        let mut h = HeaderMap::new();
        for x in xff {
            h.append("x-forwarded-for", x.parse().unwrap());
        }
        let t: Vec<Net> = trusted.iter().map(|t| Net::parse(t).unwrap()).collect();
        client(peer.parse().unwrap(), &h, &t).to_string()
    }

    #[test]
    fn only_trusted_proxies_are_believed() {
        assert_eq!(who("172.18.0.2", &["9.9.9.9"], &[]), "172.18.0.2");
        assert_eq!(who("8.8.8.8", &["9.9.9.9"], &["172.18.0.0/16"]), "8.8.8.8");
        assert_eq!(who("172.18.0.2", &["9.9.9.9"], &["172.18.0.2"]), "9.9.9.9");
        assert_eq!(who("172.18.0.2", &[], &["172.18.0.2"]), "172.18.0.2");
        // A forged entry stands left of the one our proxy added.
        assert_eq!(
            who("172.18.0.2", &["1.1.1.1, 9.9.9.9"], &["172.18.0.2"]),
            "9.9.9.9"
        );
        assert_eq!(
            who("172.18.0.2", &["1.1.1.1", "9.9.9.9"], &["172.18.0.2"]),
            "9.9.9.9"
        );
        // Two proxies in a row.
        assert_eq!(
            who("10.0.0.1", &["9.9.9.9, 10.0.0.2"], &["10.0.0.0/8"]),
            "9.9.9.9"
        );
        // Rubbish next to the proxy: fall back to the proxy.
        assert_eq!(
            who("10.0.0.1", &["9.9.9.9, unknown"], &["10.0.0.0/8"]),
            "10.0.0.1"
        );
        // IPv4 inside IPv6, ports, IPv6.
        assert_eq!(
            who("::ffff:10.0.0.1", &["9.9.9.9:4711"], &["10.0.0.1"]),
            "9.9.9.9"
        );
        assert_eq!(
            who("fd00::1", &["[2001:db8::7]:99"], &["fd00::/8"]),
            "2001:db8::7"
        );
        assert_eq!(who("0.0.0.1", &["9.9.9.9"], &["::/0"]), "0.0.0.1");
    }

    #[test]
    fn nets_parse() {
        for bad in [
            "",
            "10.0.0.0/33",
            "::/129",
            "proxy",
            "10.0.0.0/x",
            "10.0.0/8",
        ] {
            assert!(Net::parse(bad).is_none(), "{bad}");
        }
        assert!(
            Net::parse("0.0.0.0/0")
                .unwrap()
                .contains("8.8.8.8".parse().unwrap())
        );
        assert!(Net::parse("::1").is_some());
    }
}
