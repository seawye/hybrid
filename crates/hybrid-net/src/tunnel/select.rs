//! Choosing a relay (#679): the relay host's DNS name may stand for several relays (one address
//! each). Every address is probed (the time to the answer, and the load and room the relay
//! reports); the server connects to the best relay that takes new tunnels and fails over to the
//! next. `tunnel.relay-pin` keeps it on one relay. One address is used as it is, without a probe.

use hybrid_platform::time::Duration;
use std::net::SocketAddr;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// First bytes of a probe.
const PROBE_MAGIC: &[u8; 8] = b"SSRPROB1";
/// A probe that takes longer counts as failed.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// Addresses probed at most.
const MAX_ADDRESSES: usize = 16;

/// A relay to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Candidate {
    /// Its tunnel port.
    pub addr: SocketAddr,
    /// Its id (empty when unknown).
    pub id: String,
    /// The host name its certificate is checked against.
    pub tls_name: String,
    /// Time to the probe's answer.
    pub rtt: Option<Duration>,
    /// Load in per mille.
    pub load: u16,
    /// It takes new tunnels.
    pub accepting: bool,
    /// The other relays of its cluster that take new tunnels (certificate name, tunnel port).
    pub others: Vec<(String, u16)>,
}

impl Candidate {
    /// How it is shown: the id (or address) and the time to it.
    pub fn label(&self) -> String {
        let name = if self.id.is_empty() {
            self.addr.to_string()
        } else {
            self.id.clone()
        };
        match self.rtt {
            Some(rtt) => format!("{name}, {} ms", rtt.as_millis()),
            None => name,
        }
    }

    /// Lower is better: the time to it, raised by its load; the relay used last gets a bonus
    /// so a server does not hop between equal relays.
    fn score(&self, previous: &str) -> u128 {
        let rtt = self
            .rtt
            .map_or(u128::from(u32::MAX), |r| r.as_micros().max(1));
        let mut score = rtt.saturating_mul(1000 + u128::from(self.load)) / 1000;
        if !previous.is_empty() && self.id == previous {
            score = score.saturating_mul(4) / 5;
        }
        score
    }
}

/// The host part of `host:port` (brackets of an IPv6 address removed).
pub(super) fn host_of(relay: &str) -> &str {
    let host = relay.rsplit_once(':').map_or(relay, |(h, _)| h);
    host.trim_start_matches('[').trim_end_matches(']')
}

/// The host of the project's public relay (`tunnel.relay` by default).
const PUBLIC_RELAY: &str = "tunnel.hybrid.local";

/// The certificate name a relay reports, if it may be used for `host`: the host itself, a name
/// under it (`eu1.relays.tunnel.example.org` for `tunnel.example.org`, as a relay cluster names
/// its relays) or, for one of a cluster's relays, another one of them. The probe's answer is
/// not authenticated, and who owns the domain above the host is unknown (it may be shared by
/// many, like the one of a dynamic DNS provider), so a name beside the host counts only for the
/// public relay. Anything else (also a name that is no valid host name) is ignored:
/// the host's own name is checked then.
pub(super) fn tls_name(host: &str, reported: &str) -> String {
    let reported = reported.trim().trim_end_matches('.').to_ascii_lowercase();
    if !is_host_name(&reported) {
        return host.to_owned();
    }
    let own = host.trim_end_matches('.').to_ascii_lowercase();
    let siblings = own
        .split_once('.')
        .map(|(_, parent)| parent)
        .filter(|parent| own == PUBLIC_RELAY || parent.starts_with("relays."));
    let under = |domain: &str| {
        reported
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
    };
    if reported == own || under(&own) || siblings.is_some_and(under) {
        reported
    } else {
        host.to_owned()
    }
}

/// A DNS host name: dot-separated labels of 1 to 63 letters, digits and hyphens (none at a
/// label's start or end), 253 characters at most.
fn is_host_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// Probes one relay: time to the answer and what it reports.
async fn probe(addr: SocketAddr, host: &str) -> Option<Candidate> {
    let started = hybrid_platform::time::now();
    let answer = tokio::time::timeout(PROBE_TIMEOUT, async {
        let mut s = hybrid_platform::net::connect(addr).await.ok()?;
        let _ = s.set_nodelay(true);
        s.write_all(PROBE_MAGIC).await.ok()?;
        let mut len = [0u8; 2];
        s.read_exact(&mut len).await.ok()?;
        let len = usize::from(u16::from_be_bytes(len));
        if !(5..=600).contains(&len) {
            return None;
        }
        let mut body = vec![0u8; len];
        s.read_exact(&mut body).await.ok()?;
        Some(body)
    })
    .await
    .ok()??;
    let rtt = started.elapsed();
    let mut r = super::Reader(&answer);
    if r.u8()? != 1 {
        return None;
    }
    let load = u16::from_be_bytes(r.bytes(2)?.try_into().ok()?);
    let accepting = r.u8()? & 1 == 1;
    let id = r.str()?;
    let reported = r.str()?;
    // Relays since 0.2.4 name the others of the cluster.
    let others = (0..r.u8().unwrap_or(0))
        .map_while(|_| Some((r.str()?, u16::from_be_bytes(r.bytes(2)?.try_into().ok()?))))
        .collect();
    Some(Candidate {
        addr,
        id,
        tls_name: tls_name(host, &reported),
        rtt: Some(rtt),
        load: load.min(1000),
        accepting,
        others,
    })
}

/// The relays to try, best first. `previous` is the id of the relay used last.
pub(super) async fn candidates(
    relay: &str,
    pin: &str,
    previous: &str,
) -> Result<Vec<Candidate>, String> {
    let found =
        tokio::time::timeout(super::STEP_TIMEOUT, hybrid_platform::net::lookup(relay)).await;
    let mut addrs: Vec<SocketAddr> = match found {
        Ok(Ok(a)) => a,
        Ok(Err(e)) => return Err(format!("cannot resolve {relay}: {e}")),
        Err(_) => return Err(format!("cannot resolve {relay}: timed out")),
    };
    let mut seen = std::collections::HashSet::new();
    addrs.retain(|a| seen.insert(*a));
    addrs.truncate(MAX_ADDRESSES);
    let host = host_of(relay);
    let plain = |addr| Candidate {
        addr,
        id: String::new(),
        tls_name: host.to_owned(),
        rtt: None,
        load: 0,
        accepting: true,
        others: Vec::new(),
    };
    if addrs.is_empty() {
        return Err(format!("{relay} has no address"));
    }
    if addrs.len() == 1 && pin.is_empty() {
        return Ok(addrs.into_iter().map(plain).collect());
    }
    let mut probes = tokio::task::JoinSet::new();
    for addr in &addrs {
        let (addr, host) = (*addr, host.to_owned());
        probes.spawn(async move { probe(addr, &host).await });
    }
    let mut answered = Vec::new();
    while let Some(done) = probes.join_next().await {
        if let Ok(Some(c)) = done {
            answered.push(c);
        }
    }
    if !pin.is_empty() {
        answered.retain(|c| c.id == pin);
        if answered.is_empty() {
            return Err(format!(
                "the relay {pin} (tunnel.relay-pin) does not answer at {relay}"
            ));
        }
    }
    if answered.is_empty() {
        // Relays that do not answer probes: try them in the order DNS gave.
        return Ok(addrs.into_iter().map(plain).collect());
    }
    answered.sort_by_key(|c| (!c.accepting, c.score(previous)));
    Ok(answered)
}

/// The relays a moving tunnel may go to, best first: those of [`candidates`] and the other
/// relays of the cluster they name (probed too, also when the relay host has one address, as
/// in a browser). `leave`: the id of a relay not to go back to (empty: any).
pub(super) async fn for_move(
    relay: &str,
    pin: &str,
    leave: &str,
) -> Result<Vec<Candidate>, String> {
    let mut list = candidates(relay, pin, "").await?;
    let host = host_of(relay);
    if pin.is_empty() {
        if let [only] = list.as_slice()
            && only.rtt.is_none()
            && let Some(c) = probe(only.addr, host).await
        {
            list = vec![c];
        }
        let mut named: Vec<String> = Vec::new();
        let mut probes = tokio::task::JoinSet::new();
        for (name, port) in list.iter().flat_map(|c| c.others.iter()) {
            let name = tls_name(host, name);
            // Only names under the relay host's domain, each once.
            if name == host || named.contains(&name) || list.iter().any(|c| c.tls_name == name) {
                continue;
            }
            if named.len() >= MAX_ADDRESSES {
                break;
            }
            named.push(name.clone());
            let (target, host) = (format!("{name}:{port}"), host.to_owned());
            probes.spawn(async move {
                let found =
                    tokio::time::timeout(PROBE_TIMEOUT, hybrid_platform::net::lookup(&target))
                        .await;
                let addr = found.ok()?.ok()?.into_iter().next()?;
                probe(addr, &host).await
            });
        }
        while let Some(done) = probes.join_next().await {
            if let Ok(Some(c)) = done
                && !list.iter().any(|k| k.addr == c.addr)
            {
                list.push(c);
            }
        }
    }
    if !leave.is_empty() {
        list.retain(|c| c.id != leave);
    }
    list.sort_by_key(|c| (!c.accepting, c.score("")));
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, rtt_ms: u64, load: u16, accepting: bool) -> Candidate {
        Candidate {
            addr: SocketAddr::from(([127, 0, 0, 1], 1)),
            id: id.into(),
            tls_name: String::new(),
            rtt: Some(Duration::from_millis(rtt_ms)),
            load,
            accepting,
            others: Vec::new(),
        }
    }

    #[test]
    fn the_best_relay_comes_first() {
        let mut list = [
            c("far", 120, 0, true),
            c("near-full", 10, 0, false),
            c("near-busy", 20, 900, true),
            c("near", 25, 100, true),
        ];
        list.sort_by_key(|c| (!c.accepting, c.score("")));
        let order: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, ["near", "near-busy", "far", "near-full"]);
        // The relay used last wins a close race.
        let mut close = [c("a", 20, 0, true), c("b", 22, 0, true)];
        close.sort_by_key(|c| c.score("b"));
        assert_eq!(close[0].id, "b");
    }

    #[test]
    fn certificate_names_stay_in_the_domain() {
        let host = "tunnel.example.org";
        assert_eq!(tls_name(host, ""), host);
        assert_eq!(
            tls_name(host, "eu1.relays.tunnel.example.org"),
            "eu1.relays.tunnel.example.org"
        );
        // Names beside the host may belong to anybody ...
        assert_eq!(tls_name(host, "other.example.org"), host);
        assert_eq!(
            tls_name("relay.co.example", "other.co.example"),
            "relay.co.example"
        );
        assert_eq!(tls_name(host, "eviltunnel.example.org"), host);
        // ... but not beside a cluster's relay or the public relay.
        assert_eq!(
            tls_name("eu1.relays.example.org", "us1.relays.example.org"),
            "us1.relays.example.org"
        );
        assert_eq!(
            tls_name(PUBLIC_RELAY, "eu1.hybrid.local"),
            "eu1.hybrid.local"
        );
        assert_eq!(tls_name(host, "evil.example.com"), host);
        assert_eq!(tls_name(host, "example.org.evil.net"), host);
        assert_eq!(tls_name("relay.org", "x.org"), "relay.org");
        // A forged probe answer with a name that is no host name falls back to the host.
        for bad in [
            "a b.tunnel.example.org",
            "-a.tunnel.example.org",
            "a..tunnel.example.org",
            "a_b.tunnel.example.org",
        ] {
            assert_eq!(tls_name(host, bad), host);
        }
        let long = format!("{}.tunnel.example.org", "a".repeat(64));
        assert_eq!(tls_name(host, &long), host);
        assert_eq!(host_of("[2001:db8::1]:25580"), "2001:db8::1");
    }
}
