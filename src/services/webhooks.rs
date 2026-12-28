use std::error::Error as StdError;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client::{self, reqwest};
use laravel::prelude::*;
use laravel::time::Span;
use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use sha2::Sha256;

/// Companies choose where webhooks go, so they must not reach anything inside our own network.
#[derive(Debug, thiserror::Error)]
#[error("The address is private or local, so it can't receive webhooks.")]
pub struct BlockedAddress;

/// What a webhook delivery sends besides its payload.
pub struct Delivery<'a> {
    pub url: &'a str,
    pub id: &'a str,
    pub event: &'a str,
    pub payload: &'a str,
    pub secret: Option<&'a str>,
}

/// Why a webhook URL can't be used, as far as the URL alone tells. Names are checked again when they are looked up.
pub fn url_error(url: &str) -> Option<&'static str> {
    let Ok(url) = Url::parse(url) else {
        return Some("Enter a full address, such as https://example.com/webhooks.");
    };

    if url.scheme() != "https" {
        return Some("The address must start with https://.");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Some("The address can't contain a username or password. Use a secret instead.");
    }

    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .trim_end_matches('.');
    let is_local = match host.parse::<IpAddr>() {
        Ok(address) => !is_public(address),
        Err(_) => host == "localhost" || host.ends_with(".localhost") || !host.contains('.'),
    };

    is_local.then_some("The address must be reachable from the internet, not a private or local one.")
}

/// Posts the payload and returns the status of the answer. Redirects aren't followed, and connecting to a private
/// address fails with `BlockedAddress` in the error's sources.
pub async fn send(delivery: Delivery<'_>) -> laravel::Result<u16> {
    if url_error(delivery.url).is_some() {
        return Err(BlockedAddress.into());
    }

    let timestamp = laravel::now().timestamp().as_second().to_string();
    let mut request = post(delivery.url)
        .header("x-webhook-id", delivery.id)
        .header("x-webhook-event", delivery.event)
        .header("x-webhook-timestamp", &timestamp)
        .body(delivery.payload.to_owned(), "application/json");
    if let Some(secret) = delivery.secret {
        request = request.header(
            "x-webhook-signature",
            format!("sha256={}", signature(secret, &timestamp, delivery.payload)),
        );
    }

    // Streaming leaves the body of the answer unread, however large it is...
    Ok(request.stream().await?.status().as_u16())
}

/// Starts a request that only reaches public addresses, and gives up after ten seconds.
pub fn post(url: &str) -> client::PendingRequest {
    guarded(client::post(url), 10.seconds())
}

/// Lets a request reach only public addresses, and gives up after `limit`. Check the URL with `url_error` as well.
pub fn guarded(request: client::PendingRequest, limit: Span) -> client::PendingRequest {
    request
        .redact_url()
        .timeout(limit)
        .total_timeout(limit)
        .configure_transport(|transport| {
            transport
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .https_only(true)
                .dns_resolver(PublicAddresses)
        })
}

pub fn is_blocked(error: &laravel::Error) -> bool {
    if error.is::<BlockedAddress>() {
        return true;
    }

    let mut source = error.downcast_ref::<client::Error>().and_then(StdError::source);
    while let Some(error) = source {
        if error.is::<BlockedAddress>() {
            return true;
        }
        source = error.source();
    }

    false
}

/// Signs the time along with the payload, so that a receiver can refuse a delivery someone recorded and sent again.
pub fn signature(secret: &str, timestamp: &str, payload: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(payload.as_bytes());

    hex::encode(mac.finalize().into_bytes())
}

/// Looks up host names and refuses those that lead to a private address. The connection uses the addresses returned
/// here, so a name can't pass the check and then lead somewhere else.
struct PublicAddresses;

impl Resolve for PublicAddresses {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();

        Box::pin(async move {
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if !addresses.iter().all(|address| is_public(address.ip())) {
                return Err(BlockedAddress.into());
            }

            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(address) => is_public_v4(address),
            None => is_public_v6(address),
        },
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();

    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_documentation()
        || address.is_multicast()
        || a == 0
        || a >= 240
        // Shared by internet providers, and by some cloud metadata services...
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19)))
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let [a, b, ..] = address.segments();

    // Only 2000::/3 is routed on the internet, and parts of it carry IPv4 addresses or are reserved...
    (0x2000..0x4000).contains(&a)
        && a != 0x2002
        && !(a == 0x2001 && (b < 0x0200 || b == 0x0db8))
        && !(a == 0x3fff && b < 0x1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_addresses_on_the_internet_are_accepted() {
        for url in [
            "https://hooks.example.com/in?key=1",
            "https://8.8.8.8/in",
            "https://[2606:4700::1111]/in",
        ] {
            assert_eq!(url_error(url), None, "{url}");
        }

        for url in [
            "not a url",
            "http://hooks.example.com",
            "ftp://hooks.example.com",
            "https://user:secret@hooks.example.com",
            "https://localhost/in",
            "https://localhost./in",
            "https://app.localhost",
            "https://intranet/in",
            "https://127.0.0.1",
            "https://2130706433",
            "https://0x7f.1",
            "https://0.0.0.0",
            "https://10.0.0.8",
            "https://172.16.4.1",
            "https://192.168.1.1",
            "https://169.254.169.254/latest/meta-data",
            "https://100.100.100.200",
            "https://[::1]",
            "https://[::]",
            "https://[::ffff:10.0.0.8]",
            "https://[fd00::1]",
            "https://[fe80::1]",
            "https://[64:ff9b::a00:8]",
            "https://[2002:a00:8::1]",
        ] {
            assert!(url_error(url).is_some(), "{url}");
        }
    }

    #[tokio::test]
    async fn names_that_lead_to_a_private_address_are_refused() {
        let error = PublicAddresses
            .resolve("localhost".parse().unwrap())
            .await
            .err()
            .expect("localhost is refused");

        assert!(error.is::<BlockedAddress>());
    }
}
