use crate::types::{Code, Friendly, Result};
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::http::Request;
use ureq::tls::{RootCerts, TlsConfig};

pub const UNREACHABLE: &str = "Can’t reach Jellyfin. Check the address and that the server is running.";

/// One set of connections, shared by everything.
#[derive(Clone)]
pub struct Http {
    agent: Agent,
    /// Only for public files, which nothing private is sent along with.
    public: Agent,
}

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

impl Default for Http {
    fn default() -> Self {
        // The certificates the system trusts, so a home server's own one works.
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        let public = Agent::config_builder().max_redirects(5).tls_config(tls.clone()).build();
        let config = Agent::config_builder()
            .http_status_as_error(false)
            // A redirect could carry the password or token somewhere else, so none are followed.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .tls_config(tls)
            .build();
        Self { agent: config.into(), public: public.into() }
    }
}

impl Http {
    /// A file anyone can get. GitHub keeps downloads at another address, so this one follows along.
    pub fn public(&self, url: &str, timeout: Duration) -> Result<Vec<u8>> {
        let unreachable = |_| Friendly::coded("Can’t reach GitHub.", Code::Unreachable);
        // Once it started encrypted, it stays that way.
        let mut response = self.public.get(url).config().https_only(url.starts_with("https:")).timeout_global(Some(timeout)).build().call().map_err(unreachable)?;
        response.body_mut().with_config().limit(256 * 1024 * 1024).read_to_vec().map_err(unreachable)
    }

    /// The original error can hold the address and headers, so it is never passed on.
    pub fn send(&self, method: &str, url: &str, headers: &[(&str, &str)], body: Option<Vec<u8>>, timeout: Duration) -> Result<Reply> {
        let unreachable = || Friendly::coded(UNREACHABLE, Code::Unreachable);
        let builder = || headers.iter().fold(Request::builder().method(method).uri(url), |request, (name, value)| request.header(*name, *value));
        let body = body.or_else(|| (method == "POST").then(Vec::new));
        let attempt = || match &body {
            Some(body) => {
                let request = builder().header("Content-Type", "application/json").body(body.clone())?;
                self.agent.run(self.agent.configure_request(request).timeout_global(Some(timeout)).build())
            }
            None => {
                let request = builder().body(())?;
                self.agent.run(self.agent.configure_request(request).timeout_global(Some(timeout)).build())
            }
        };
        let started = Instant::now();
        let mut response = attempt()
            // A server that was just restarted leaves a dead connection behind, which fails right away. Everything sent here is safe to send twice.
            .or_else(|error| if started.elapsed() < Duration::from_secs(1) { attempt() } else { Err(error) })
            .map_err(|_| unreachable())?;
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(256 * 1024 * 1024).read_to_vec().map_err(|_| unreachable())?;
        if (300..400).contains(&status) {
            return Err(unreachable());
        }
        Ok(Reply { status, body })
    }
}
