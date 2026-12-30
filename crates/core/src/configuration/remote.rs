//! The service address and the key belong together. A partial PATCH can
//! change either one. Clearing a value puts the environment back in effect.

use std::net::IpAddr;
use std::time::Duration;

use depaper_config::RemoteOcr;
use depaper_texts::Text;
use url::{Host, Url};

use super::{Form, Rows, Saved};
use crate::{Error, Problems};

const KEY: &str = "remote_ocr_api_key";
const ENDPOINT: &str = "remote_ocr_endpoint";
/// A saved key can refer to an address inherited from the environment.
/// Remember its origin across restarts without making that address public.
pub(super) const ORIGIN: &str = "depaper_remote_ocr_origin";

/// Compare all affected rows under the same media lock as a reset or logo
/// change. This also covers a missing row, which a SELECT cannot lock.
#[derive(PartialEq, Eq)]
pub(super) struct Pair {
    address: Option<String>,
    key: Option<String>,
    origin: Option<String>,
}

impl Pair {
    fn read(saved: &Saved) -> Self {
        Self {
            address: saved.0.get(ENDPOINT).cloned(),
            key: saved.0.get(KEY).cloned(),
            origin: saved.0.get(ORIGIN).cloned(),
        }
    }

    pub(super) fn check(&self, saved: &Saved) -> Result<(), Error> {
        if *self != Self::read(saved) {
            return Err(Problems::one(KEY, Text::OcrServiceChanged).into());
        }
        Ok(())
    }
}

pub(super) async fn validate(
    saved: &Saved,
    changes: &mut Rows,
    base: &RemoteOcr,
    problems: &mut Problems,
) -> Option<Pair> {
    if !changes.contains_key(ENDPOINT) && !changes.contains_key(KEY) {
        return None;
    }
    let before = Pair::read(saved);
    let known = saved.text(ENDPOINT);
    // A takeover can leave an empty string in the endpoint row.
    let inherited = match changes.get(ENDPOINT) {
        Some(entry) => entry.is_none(),
        None => known.is_none(),
    };
    let previous = match known.as_deref() {
        Some(text) => Url::parse(text).ok(),
        None => base.endpoint.clone(),
    };
    let next = match changes.get(ENDPOINT) {
        Some(Some(data)) => serde_json::from_str::<String>(data)
            .ok()
            .and_then(|text| Url::parse(&text).ok()),
        Some(None) => base.endpoint.clone(),
        None => previous.clone(),
    };

    // Only a new, unmasked key authorizes a different service. The key in
    // the environment belongs to the endpoint in that same environment.
    let saved_key = before
        .key
        .as_deref()
        .is_some_and(|s| !Form::Secret.shown(s).is_null());
    let replaced = matches!(changes.get(KEY), Some(Some(_)));
    let retained = saved_key && !changes.contains_key(KEY);
    // Let an administrator remove the last key even if the old service
    // no longer resolves. Always check a newly supplied address.
    let entered = matches!(changes.get(ENDPOINT), Some(Some(_)));
    if (entered || replaced || retained || base.api_key.is_some())
        && let Some(address) = next.as_ref()
    {
        if !RemoteOcr::accepts(address) {
            problems.add(ENDPOINT, Text::OcrBaseAddress);
        } else if !base.allow_internal && !public(address, depaper_mail::is_public).await {
            problems.add(ENDPOINT, Text::OcrPublicAddress);
        }
    }

    let destination = next.as_ref().map(Url::origin);
    let authorized = if replaced {
        true
    } else if retained {
        // A key without an address after a takeover or a restore has no
        // verified destination. Enter the key again to select a service.
        let bound = known.or_else(|| saved.text(ORIGIN));
        let origin = bound
            .and_then(|text| Url::parse(&text).ok())
            .map(|url| url.origin());
        origin == destination
    } else if base.api_key.is_some() {
        base.endpoint.as_ref().map(Url::origin) == destination
    } else {
        // The first address can be entered separately. A different host
        // needs a key even if setup was incomplete. A reset is always safe.
        !entered || previous.is_none() || previous.as_ref().map(Url::origin) == destination
    };
    if !authorized {
        problems.add(KEY, Text::OcrKeyForService);
    }
    let binding = if inherited && (retained || replaced) {
        destination.map(|origin| serde_json::Value::from(origin.ascii_serialization()).to_string())
    } else {
        None
    };
    if before.origin != binding {
        changes.insert(ORIGIN, binding);
    }
    Some(before)
}

pub(super) async fn check_model_addresses(changes: &Rows, problems: &mut Problems) {
    for field in ["llm_embedding_endpoint", "llm_endpoint"] {
        let Some(Some(data)) = changes.get(field) else {
            continue;
        };
        // The form already checked the scheme and host. No lookup is
        // needed for a reset or an unchanged address from a takeover.
        let address = serde_json::from_str::<String>(data)
            .ok()
            .and_then(|text| Url::parse(&text).ok());
        if let Some(address) = address
            && public(&address, model_address).await
        {
            continue;
        }
        problems.add(field, Text::ModelPublicAddress);
    }
}

pub(super) fn model_address(ip: IpAddr) -> bool {
    // The model setting excludes this whole NAT64 prefix, even when
    // the embedded IPv4 address is public.
    if let IpAddr::V6(v6) = ip
        && v6.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
    {
        return false;
    }
    depaper_mail::is_public(ip)
}

async fn public(address: &Url, allowed: fn(IpAddr) -> bool) -> bool {
    match address.host() {
        Some(Host::Ipv4(ip)) => allowed(ip.into()),
        Some(Host::Ipv6(ip)) => allowed(ip.into()),
        Some(Host::Domain(name)) => {
            let Some(port) = address.port_or_known_default() else {
                return false;
            };
            let lookup = tokio::net::lookup_host((name, port));
            let Ok(Ok(addresses)) = tokio::time::timeout(Duration::from_secs(5), lookup).await
            else {
                return false;
            };
            let mut addresses = addresses.peekable();
            addresses.peek().is_some() && addresses.all(|a| allowed(a.ip()))
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applying_a_partial_form_needs_the_same_service_rows() {
        let mut saved = Saved::default();
        let empty = Pair::read(&saved);
        saved
            .0
            .insert(ENDPOINT.into(), r#""https://one.example""#.into());
        assert!(empty.check(&saved).is_err());
        let first = Pair::read(&saved);
        saved.0.insert("app_title".into(), r#""Archive""#.into());
        first.check(&saved).unwrap();
        saved.0.insert(KEY.into(), "new".into());
        assert!(first.check(&saved).is_err());
        let entered = Pair::read(&saved);
        saved
            .0
            .insert(ORIGIN.into(), r#""https://one.example""#.into());
        assert!(entered.check(&saved).is_err());
        saved.0.remove(ORIGIN);
        saved.0.remove(ENDPOINT);
        assert!(entered.check(&saved).is_err());
    }
}
