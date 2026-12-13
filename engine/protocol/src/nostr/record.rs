//! The signed payload of a discovery record.
//!
//! Wire shape: a small JSON body, plus an ed25519 signature by the iroh
//! endpoint key over a domain-separated message. The message binds the body to
//! the endpoint id, so a record cannot be lifted from one device to another and
//! the id never has to appear in the published body.
//!
//! Verification always runs over the *received* body bytes: re-serializing
//! would make the signature depend on field ordering and number formatting.

use anyhow::{anyhow, bail};
use data_encoding::HEXLOWER;
use iroh::{EndpointId, SecretKey, Signature};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

/// Domain separation for the record signature. Never reuse this string for
/// anything else that is signed with the device key.
pub const RECORD_SIGNATURE_DOMAIN: &[u8] = b"dashbeam/nostr-endpoint-record/v1";

/// Namespace prefix of the `d` tag. Names the stack, not the app: a bulk
/// subscription to the tag reveals "an iroh endpoint record", nothing more.
pub const TAG_NAMESPACE: &str = "iroh:ep:";

/// Only version 1 exists; anything else is rejected rather than guessed at.
pub const RECORD_VERSION: u8 = 1;

/// A record is a few hundred bytes. The cap is for hostile input, not users.
pub const MAX_CONTENT_BYTES: usize = 4096;

/// Direct addresses are a handful at most; more than this is a mistake or an attack.
pub const MAX_ADDRS: usize = 8;

/// Upper bound on a record's lifetime, so nothing lingers in a relay index.
pub const MAX_TTL_SECS: u64 = 86_400;

/// How far in the future a `ts` may be before it is treated as a lie. Kept
/// below the tightest `created_at_upper_limit` among the default relays.
pub const MAX_CLOCK_SKEW_SECS: u64 = 300;

/// The addressing information a device publishes about itself.
///
/// Deliberately excludes the endpoint id: it is bound to the record by the
/// signature instead, so a relay index cannot enumerate endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointRecord {
    /// Record format version, always [`RECORD_VERSION`] today.
    pub v: u8,
    /// The device's home iroh relay, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_url: Option<String>,
    /// Direct `ip:port` addresses. Opt-in: publishing these leaks location.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addrs: Vec<String>,
    /// When the record was produced, unix seconds.
    pub ts: u64,
    /// When it stops being valid, unix seconds.
    pub exp: u64,
}

impl EndpointRecord {
    /// A record valid for `ttl_secs` from `now`.
    pub fn new(relay_url: Option<String>, addrs: Vec<String>, now: u64, ttl_secs: u64) -> Self {
        Self {
            v: RECORD_VERSION,
            relay_url,
            addrs,
            ts: now,
            exp: now.saturating_add(ttl_secs),
        }
    }

    /// The message the endpoint key signs: domain ‖ endpoint id ‖ body.
    ///
    /// `body` must be the exact bytes that travel in the event, not a
    /// re-serialization of `self`.
    pub fn signed_message(endpoint_id: &EndpointId, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(RECORD_SIGNATURE_DOMAIN.len() + 32 + body.len());
        out.extend_from_slice(RECORD_SIGNATURE_DOMAIN);
        out.extend_from_slice(endpoint_id.as_bytes());
        out.extend_from_slice(body);
        out
    }

    /// Serializes the record. Callers sign the bytes this returns and publish
    /// them verbatim.
    pub fn to_body_bytes(&self) -> anyhow::Result<Vec<u8>> {
        let body = serde_json::to_vec(self)?;
        if body.len() > MAX_CONTENT_BYTES {
            bail!(
                "record body is {} bytes (max {MAX_CONTENT_BYTES})",
                body.len()
            );
        }
        Ok(body)
    }

    /// Structural checks that do not depend on the clock or the signer.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.v != RECORD_VERSION {
            bail!("unsupported record version {}", self.v);
        }
        if let Some(relay_url) = &self.relay_url {
            validate_relay_url(relay_url)?;
        }
        if self.addrs.len() > MAX_ADDRS {
            bail!(
                "record carries {} addresses (max {MAX_ADDRS})",
                self.addrs.len()
            );
        }
        for addr in &self.addrs {
            addr.parse::<SocketAddr>()
                .map_err(|_| anyhow!("record address {addr:?} is not an ip:port"))?;
        }
        if self.exp <= self.ts {
            bail!(
                "record expires ({}) before it was made ({})",
                self.exp,
                self.ts
            );
        }
        let ttl = self.exp - self.ts;
        if ttl > MAX_TTL_SECS {
            bail!("record ttl {ttl}s exceeds {MAX_TTL_SECS}s");
        }
        Ok(())
    }

    /// [`Self::validate`] plus the time window checks against `now`.
    pub fn validate_at(&self, now: u64) -> anyhow::Result<()> {
        self.validate()?;
        if self.ts > now.saturating_add(MAX_CLOCK_SKEW_SECS) {
            bail!(
                "record timestamp {} is too far ahead of now ({now})",
                self.ts
            );
        }
        if self.exp <= now {
            bail!("record expired at {} (now {now})", self.exp);
        }
        Ok(())
    }
}

fn validate_relay_url(url_str: &str) -> anyhow::Result<()> {
    if url_str.is_empty() {
        bail!("relay url must not be empty");
    }
    if url_str.len() > 2048 {
        bail!("relay url is too long");
    }
    if url_str.chars().any(|c| c.is_control() || c.is_whitespace()) {
        bail!("relay url must not contain whitespace or control characters");
    }
    let parsed = url::Url::parse(url_str).map_err(|_| anyhow!("invalid relay url"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("relay url must not embed credentials");
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("relay url has no host"))?;
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if host.eq_ignore_ascii_case("localhost") || is_loopback(host) => Ok(()),
        "http" => bail!("relay url must be https (plain http only for loopback)"),
        other => bail!("relay url scheme {other:?} is not allowed"),
    }
}

fn is_loopback(host: &str) -> bool {
    host.parse::<std::net::IpAddr>()
        .map(|addr| addr.is_loopback())
        .unwrap_or(false)
}

/// The `d` tag value for an endpoint: a namespaced hash of its id.
///
/// SHA-256 over the raw 32-byte public key, so the id cannot be recovered or
/// enumerated from a relay index, while a peer holding the id can still compute
/// the tag locally. Deterministic, which is what makes the record replaceable.
pub fn discovery_tag(endpoint_id: &EndpointId) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(endpoint_id.as_bytes());
    let mut out = String::with_capacity(TAG_NAMESPACE.len() + digest.len() * 2);
    out.push_str(TAG_NAMESPACE);
    out.push_str(&HEXLOWER.encode(&digest));
    out
}

/// Signs `body`, returning the hex ed25519 signature.
pub fn sign_record(secret_key: &SecretKey, body: &[u8]) -> String {
    let endpoint_id = secret_key.public();
    let message = EndpointRecord::signed_message(&endpoint_id, body);
    HEXLOWER.encode(&secret_key.sign(&message).to_bytes())
}

/// Verifies `signature_hex` over `body` against `endpoint_id`.
///
/// Fails closed on anything unexpected: malformed hex, a wrong length, a
/// different key, or a body that was altered after signing.
pub fn verify_record(endpoint_id: &EndpointId, body: &[u8], signature_hex: &str) -> bool {
    let Ok(sig_bytes) = HEXLOWER.decode(signature_hex.as_bytes()) else {
        return false;
    };
    let Ok(sig_array) = <[u8; Signature::LENGTH]>::try_from(sig_bytes.as_slice()) else {
        return false;
    };
    let signature = Signature::from_bytes(&sig_array);
    let message = EndpointRecord::signed_message(endpoint_id, body);
    endpoint_id.verify(&message, &signature).is_ok()
}

/// Parses, verifies, and time-checks a record received from a relay.
///
/// This is the only entry point a resolver should use: it enforces the byte cap
/// before parsing, verifies the signature over the received bytes, and applies
/// the validity window. On success the caller may trust the addresses.
pub fn accept_record(
    endpoint_id: &EndpointId,
    body: &[u8],
    signature_hex: &str,
    now: u64,
) -> anyhow::Result<EndpointRecord> {
    if body.len() > MAX_CONTENT_BYTES {
        bail!(
            "record body is {} bytes (max {MAX_CONTENT_BYTES})",
            body.len()
        );
    }
    if !verify_record(endpoint_id, body, signature_hex) {
        bail!("record signature does not verify for this endpoint");
    }
    let record: EndpointRecord = serde_json::from_slice(body)
        .map_err(|_| anyhow!("record body is not a valid endpoint record"))?;
    record.validate_at(now)?;
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> SecretKey {
        SecretKey::from([byte; 32])
    }

    fn sample(now: u64) -> EndpointRecord {
        EndpointRecord::new(
            Some("https://relay.example.com".to_string()),
            vec!["192.0.2.10:4433".to_string()],
            now,
            3_600,
        )
    }

    fn signed(secret: &SecretKey, record: &EndpointRecord) -> (Vec<u8>, String) {
        let body = record.to_body_bytes().unwrap();
        let sig = sign_record(secret, &body);
        (body, sig)
    }

    #[test]
    fn sign_and_verify_roundtrip() {
        let secret = key(7);
        let (body, sig) = signed(&secret, &sample(1_000_000));
        assert!(verify_record(&secret.public(), &body, &sig));
        let accepted = accept_record(&secret.public(), &body, &sig, 1_000_100).unwrap();
        assert_eq!(accepted, sample(1_000_000));
    }

    #[test]
    fn tampered_body_is_rejected() {
        let secret = key(7);
        let (body, sig) = signed(&secret, &sample(1_000_000));
        let mut tampered = body.clone();
        let pos = tampered
            .windows(4)
            .position(|w| w == b"4433")
            .expect("sample contains the port");
        tampered[pos] = b'5';
        assert!(!verify_record(&secret.public(), &tampered, &sig));
        assert!(accept_record(&secret.public(), &tampered, &sig, 1_000_100).is_err());
    }

    #[test]
    fn wrong_endpoint_id_is_rejected() {
        let secret = key(7);
        let (body, sig) = signed(&secret, &sample(1_000_000));
        assert!(!verify_record(&key(8).public(), &body, &sig));
    }

    #[test]
    fn other_signature_domain_is_rejected() {
        let secret = key(7);
        let body = sample(1_000_000).to_body_bytes().unwrap();
        // Same body, but signed without the domain binding.
        let sig = HEXLOWER.encode(&secret.sign(&body).to_bytes());
        assert!(!verify_record(&secret.public(), &body, &sig));
    }

    #[test]
    fn body_replayed_for_another_endpoint_is_rejected() {
        // Alice signs under her id; Bob republishes her body under his.
        let alice = key(9);
        let (body, _) = signed(&alice, &sample(1_000_000));
        let bob = key(10);
        let bob_sig = sign_record(&bob, &body);
        // Bob's own signature is valid for Bob...
        assert!(verify_record(&bob.public(), &body, &bob_sig));
        // ...but Alice's is not, so the record cannot be attributed to her.
        let alice_sig = sign_record(&alice, &body);
        assert!(!verify_record(&bob.public(), &body, &alice_sig));
    }

    #[test]
    fn malformed_signatures_fail_closed() {
        let secret = key(7);
        let (body, sig) = signed(&secret, &sample(1_000_000));
        assert!(!verify_record(&secret.public(), &body, ""));
        assert!(!verify_record(&secret.public(), &body, "zz"));
        assert!(!verify_record(
            &secret.public(),
            &body,
            &sig[..sig.len() - 2]
        ));
        assert!(!verify_record(&secret.public(), &body, &format!("{sig}00")));
    }

    #[test]
    fn expired_record_is_rejected() {
        let secret = key(7);
        let record = EndpointRecord::new(None, vec![], 1_000_000, 60);
        let (body, sig) = signed(&secret, &record);
        assert!(accept_record(&secret.public(), &body, &sig, 1_000_030).is_ok());
        assert!(accept_record(&secret.public(), &body, &sig, 1_000_061).is_err());
    }

    #[test]
    fn future_timestamp_is_rejected() {
        let secret = key(7);
        let (body, sig) = signed(&secret, &sample(1_000_000));
        let ok = 1_000_000 - MAX_CLOCK_SKEW_SECS;
        assert!(accept_record(&secret.public(), &body, &sig, ok).is_ok());
        assert!(accept_record(&secret.public(), &body, &sig, ok - 1).is_err());
    }

    #[test]
    fn oversized_body_is_rejected_before_parsing() {
        let secret = key(7);
        let huge = vec![b'x'; MAX_CONTENT_BYTES + 1];
        let sig = sign_record(&secret, &huge);
        // A valid signature over an oversized body is still refused.
        assert!(accept_record(&secret.public(), &huge, &sig, 1_000_000).is_err());
    }

    #[test]
    fn serializing_oversized_record_fails() {
        let record = EndpointRecord::new(
            Some("https://relay.example.com".to_string()),
            vec!["192.0.2.10:4433".to_string()],
            0,
            MAX_TTL_SECS,
        );
        assert!(record.to_body_bytes().is_ok());

        let mut big = record.clone();
        big.addrs = (0..300).map(|i| format!("192.0.2.{i}:4433")).collect();
        assert!(big.to_body_bytes().is_err());
    }

    #[test]
    fn ttl_and_order_are_validated() {
        let mut record = sample(1_000_000);
        assert!(record.validate().is_ok());

        record.exp = record.ts - 1;
        assert!(record.validate().is_err());

        let mut record = sample(1_000_000);
        record.exp = record.ts + MAX_TTL_SECS;
        assert!(record.validate().is_ok());
        record.exp = record.ts + MAX_TTL_SECS + 1;
        assert!(record.validate().is_err());
    }

    #[test]
    fn version_is_validated() {
        let mut record = sample(1_000_000);
        record.v = 2;
        assert!(record.validate().is_err());
    }

    #[test]
    fn too_many_addresses_are_rejected() {
        let mut record = sample(1_000_000);
        record.addrs = (0..=MAX_ADDRS)
            .map(|i| format!("192.0.2.{i}:4433"))
            .collect();
        assert!(record.validate().is_err());
    }

    #[test]
    fn addresses_must_be_ip_port() {
        for bad in ["relay.example.com:4433", "192.0.2.10", "not an address"] {
            let mut record = sample(1_000_000);
            record.addrs = vec![bad.to_string()];
            assert!(record.validate().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn relay_url_scheme_rules() {
        for good in [
            "https://relay.example.com",
            "https://relay.example.com:8443/path",
            "http://127.0.0.1:8080",
            "http://localhost:8080",
        ] {
            let mut record = sample(1_000_000);
            record.relay_url = Some(good.to_string());
            assert!(record.validate().is_ok(), "{good:?} should be accepted");
        }
        for bad in [
            "http://relay.example.com",
            "ws://relay.example.com",
            "https://user:pass@relay.example.com",
            "https://relay.example.com/a b",
            "not a url",
            "",
        ] {
            let mut record = sample(1_000_000);
            record.relay_url = Some(bad.to_string());
            assert!(record.validate().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn record_without_relay_or_addrs_is_valid() {
        let record = EndpointRecord::new(None, vec![], 1_000_000, 60);
        assert!(record.validate_at(1_000_001).is_ok());
        let body = record.to_body_bytes().unwrap();
        // Optional fields are omitted from the wire form.
        let text = String::from_utf8(body).unwrap();
        assert!(!text.contains("relay_url"), "{text}");
        assert!(!text.contains("addrs"), "{text}");
    }

    #[test]
    fn body_does_not_carry_the_endpoint_id() {
        let secret = key(7);
        let (body, _) = signed(&secret, &sample(1_000_000));
        let id_hex = HEXLOWER.encode(secret.public().as_bytes());
        let text = String::from_utf8(body).unwrap();
        assert!(!text.to_lowercase().contains(&id_hex), "{text}");
    }

    #[test]
    fn discovery_tag_is_stable_namespaced_and_hashed() {
        let id = key(7).public();
        let tag = discovery_tag(&id);
        assert_eq!(tag, discovery_tag(&id), "tag must be deterministic");
        assert_eq!(tag.len(), TAG_NAMESPACE.len() + 64);
        assert!(tag.starts_with(TAG_NAMESPACE));
        assert_ne!(tag, discovery_tag(&key(8).public()));

        // The raw id must not be recoverable from the tag.
        let id_hex = HEXLOWER.encode(id.as_bytes());
        assert!(!tag.contains(&id_hex));

        // Pinned so a silent change in the derivation breaks the test, not
        // discovery for everyone who already published under the old tag.
        let expected = {
            use sha2::{Digest, Sha256};
            format!(
                "iroh:ep:{}",
                HEXLOWER.encode(&Sha256::digest(id.as_bytes()))
            )
        };
        assert_eq!(tag, expected);
    }
}
