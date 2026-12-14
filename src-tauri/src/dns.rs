//! DNS fallback for downloads. Some Windows resolvers fail on CDN hosts that browsers reach
//! through their own secure DNS; when the system lookup fails, the name is resolved with
//! DNS-over-HTTPS (Cloudflare, then Google), contacted by IP so no lookup is needed for them.

use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

pub struct FallbackResolver;

type BoxErr = Box<dyn std::error::Error + Send + Sync>;

fn doh(host: &str) -> Result<Vec<IpAddr>, BoxErr> {
    let c = reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build()?;
    let mut last: BoxErr = "no DNS answer".into();
    for base in ["https://1.1.1.1/dns-query", "https://8.8.8.8/resolve"] {
        for ty in ["A", "AAAA"] {
            let r = c.get(base).query(&[("name", host), ("type", ty)]).header("accept", "application/dns-json").send();
            match r.and_then(|r| r.json::<serde_json::Value>()) {
                Ok(v) => {
                    let ips: Vec<IpAddr> = v["Answer"].as_array().into_iter().flatten().filter_map(|a| a["data"].as_str()?.parse().ok()).collect();
                    if !ips.is_empty() {
                        return Ok(ips);
                    }
                }
                Err(e) => last = Box::new(e),
            }
        }
    }
    Err(last)
}

fn lookup(host: &str) -> Result<Vec<SocketAddr>, BoxErr> {
    if let Ok(v) = (host, 0).to_socket_addrs().map(|i| i.collect::<Vec<_>>()) {
        if !v.is_empty() {
            return Ok(v);
        }
    }
    tracing::warn!(host, "system DNS failed; using DNS-over-HTTPS");
    Ok(doh(host)?.into_iter().map(|ip| SocketAddr::new(ip, 0)).collect())
}

impl reqwest::dns::Resolve for FallbackResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        let (tx, rx) = tokio::sync::oneshot::channel();
        // A plain thread: the blocking DoH client must not run inside reqwest's runtime.
        std::thread::spawn(move || {
            let _ = tx.send(lookup(&host));
        });
        Box::pin(async move {
            let addrs = rx.await.map_err(|e| Box::new(e) as BoxErr)??;
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn resolves_faceit_cdn() {
        let ips = super::lookup("demos-europe-central.backblaze.faceit-cdn.net").map_err(|e| format!("{e:?}")).unwrap();
        println!("{ips:?}");
        assert!(!ips.is_empty());
    }
}
