//! The Nostr envelope a discovery record travels in.
//!
//! A parameterized replaceable ("addressable") NIP-78 event of kind
//! [`KIND_ENDPOINT_RECORD`], addressed by the `d` tag from
//! [`crate::nostr::discovery_tag`]. Tags carried:
//!
//! - `d` — the discovery tag (namespaced hash of the endpoint id)
//! - `sig` — hex ed25519 signature over the record's signed message
//! - `expiration` — NIP-40 expiry, mirroring the record's `exp`
//!
//! There is deliberately no `t` tag: a searchable tag would turn one query into
//! a census of every device using this format.
//!
//! [`NostrEvent::id`] is the NIP-01 event id (SHA-256 over a JSON array) and
//! `sig` is a BIP-340 Schnorr signature over that digest. Neither is the trust
//! anchor for the record: the event proves *who published*, the record's own
//! ed25519 signature proves *which endpoint* the addresses belong to.

use anyhow::{anyhow, bail};
use data_encoding::HEXLOWER;
use k256::schnorr::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::keys::NostrKey;
use super::{KIND_ENDPOINT_RECORD, TAG_D, TAG_EXPIRATION, TAG_SIGNATURE};

/// A parsed Nostr event. Field names and order match the NIP-01 JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NostrEvent {
    pub id: String,
    pub pubkey: String,
    pub created_at: u64,
    pub kind: u64,
    pub tags: Vec<Vec<String>>,
    pub content: String,
    pub sig: String,
}

impl NostrEvent {
    /// Builds and signs a record event.
    ///
    /// `created_at` is clamped to `min(ts, now)`: relays with a
    /// `created_at_upper_limit` reject events dated ahead of the server clock,
    /// and "when we first said this" is the honest value.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        key: &NostrKey,
        discovery_tag: &str,
        record_signature: &str,
        content: &str,
        ts: u64,
        exp: u64,
        now: u64,
    ) -> anyhow::Result<Self> {
        if content.is_empty() || content.len() > super::record::MAX_CONTENT_BYTES {
            bail!(
                "event content is {} bytes (max {})",
                content.len(),
                super::record::MAX_CONTENT_BYTES
            );
        }
        if discovery_tag.is_empty() {
            bail!("invalid discovery tag");
        }
        let tags = vec![
            vec![TAG_D.to_string(), discovery_tag.to_string()],
            vec![TAG_SIGNATURE.to_string(), record_signature.to_string()],
            vec![TAG_EXPIRATION.to_string(), exp.to_string()],
        ];
        let unsigned = UnsignedEvent {
            pubkey: key.pubkey_hex(),
            created_at: ts.min(now),
            kind: KIND_ENDPOINT_RECORD,
            tags,
            content: content.to_string(),
        };
        let id = unsigned.compute_id();
        let digest = hex_to_digest(&id)?;
        let sig = HEXLOWER.encode(&key.sign_digest(&digest)?);
        Ok(Self {
            id,
            pubkey: unsigned.pubkey,
            created_at: unsigned.created_at,
            kind: unsigned.kind,
            tags: unsigned.tags,
            content: unsigned.content,
            sig,
        })
    }

    /// The `d` tag value, if present.
    pub fn d_tag(&self) -> Option<&str> {
        self.tag_value(TAG_D)
    }

    /// The record signature tag, if present.
    pub fn record_signature(&self) -> Option<&str> {
        self.tag_value(TAG_SIGNATURE)
    }

    /// The NIP-40 expiration tag, if present and parseable.
    pub fn expiration(&self) -> Option<u64> {
        self.tag_value(TAG_EXPIRATION).and_then(|v| v.parse().ok())
    }

    fn tag_value(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|tag| tag.first().map(String::as_str) == Some(name))
            .and_then(|tag| tag.get(1))
            .map(String::as_str)
    }

    /// Recomputes the NIP-01 event id. Must equal [`Self::id`].
    pub fn compute_id(&self) -> String {
        UnsignedEvent {
            pubkey: self.pubkey.clone(),
            created_at: self.created_at,
            kind: self.kind,
            tags: self.tags.clone(),
            content: self.content.clone(),
        }
        .compute_id()
    }

    /// Full self-consistency check: kind, id, and BIP-340 signature.
    ///
    /// This proves the event was written by `pubkey` and not altered in transit.
    /// It does **not** establish that the addresses belong to any endpoint —
    /// that is [`crate::nostr::accept_record`]'s job.
    pub fn verify(&self) -> anyhow::Result<()> {
        if self.kind != KIND_ENDPOINT_RECORD {
            bail!("unexpected event kind {}", self.kind);
        }
        if self.compute_id() != self.id {
            bail!("event id does not match its contents");
        }
        let pubkey = hex_to_digest(&self.pubkey)
            .map_err(|_| anyhow!("event pubkey is not a 32-byte hex key"))?;
        let verifying = VerifyingKey::from_bytes(&pubkey.into())
            .map_err(|_| anyhow!("event pubkey is not a valid secp256k1 point"))?;
        let sig_bytes = HEXLOWER
            .decode(self.sig.as_bytes())
            .map_err(|_| anyhow!("event signature is not hex"))?;
        let sig = Signature::try_from(sig_bytes.as_slice())
            .map_err(|_| anyhow!("event signature has the wrong length"))?;
        let digest = hex_to_digest(&self.id)?;
        verifying
            .verify_prehash(&digest, &sig)
            .map_err(|_| anyhow!("event signature does not verify"))?;
        Ok(())
    }
}

/// The serialized form NIP-01 hashes: `[0,pubkey,created_at,kind,tags,content]`.
#[derive(Debug, Clone)]
struct UnsignedEvent {
    pubkey: String,
    created_at: u64,
    kind: u64,
    tags: Vec<Vec<String>>,
    content: String,
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("serializing a &str to JSON cannot fail")
}

impl UnsignedEvent {
    fn compute_id(&self) -> String {
        let tags = self
            .tags
            .iter()
            .map(|tag| {
                let parts = tag.iter().map(|p| json_string(p)).collect::<Vec<_>>();
                format!("[{}]", parts.join(","))
            })
            .collect::<Vec<_>>()
            .join(",");
        // No whitespace, and `/` is not escaped — both are part of the id.
        let serialized = format!(
            "[0,{},{},{},[{}],{}]",
            json_string(&self.pubkey),
            self.created_at,
            self.kind,
            tags,
            json_string(&self.content),
        );
        HEXLOWER.encode(&Sha256::digest(serialized.as_bytes()))
    }
}

fn hex_to_digest(hex: &str) -> anyhow::Result<[u8; 32]> {
    let bytes = HEXLOWER
        .decode(hex.as_bytes())
        .map_err(|_| anyhow!("value is not hex"))?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("value is not 32 bytes"))
}

/// Builds a record event for `secret`, signed by its derived discovery key.
///
/// This is the single publish-side constructor, so the event tags and the
/// record signature can never drift apart.
pub fn build_record_event(
    secret: &iroh::SecretKey,
    record: &super::record::EndpointRecord,
    now: u64,
) -> anyhow::Result<(NostrEvent, Vec<u8>)> {
    let body = record.to_body_bytes()?;
    let record_signature = super::record::sign_record(secret, &body);
    let tag = super::record::discovery_tag(&secret.public());
    let key = NostrKey::derive_discovery(&secret.to_bytes())?;
    let content =
        String::from_utf8(body.clone()).map_err(|_| anyhow!("record body is not valid utf-8"))?;
    let event = NostrEvent::record(
        &key,
        &tag,
        &record_signature,
        &content,
        record.ts,
        record.exp,
        now,
    )?;
    Ok((event, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nostr::{record, TAG_NAMESPACE};
    use iroh::SecretKey;

    const NOW: u64 = 1_700_000_000;

    fn sample_record() -> record::EndpointRecord {
        record::EndpointRecord::new(
            Some("https://relay.example.com".to_string()),
            vec!["192.0.2.10:4433".to_string()],
            NOW,
            3_600,
        )
    }

    fn build() -> (NostrEvent, SecretKey) {
        let secret = SecretKey::from([11u8; 32]);
        let (event, _) = build_record_event(&secret, &sample_record(), NOW).unwrap();
        (event, secret)
    }

    #[test]
    fn built_event_verifies() {
        let (event, secret) = build();
        event.verify().expect("self-built event must verify");
        assert_eq!(event.kind, KIND_ENDPOINT_RECORD);
        assert_eq!(
            event.d_tag(),
            Some(record::discovery_tag(&secret.public()).as_str())
        );
        assert_eq!(event.expiration(), Some(NOW + 3_600));
        assert_eq!(event.created_at, NOW);
    }

    #[test]
    fn id_matches_an_independent_construction() {
        let (event, _) = build();
        let tags = event
            .tags
            .iter()
            .map(|t| {
                let parts = t
                    .iter()
                    .map(|p| serde_json::to_string(p).unwrap())
                    .collect::<Vec<_>>();
                format!("[{}]", parts.join(","))
            })
            .collect::<Vec<_>>()
            .join(",");
        let serialized = format!(
            "[0,{},{},{},[{}],{}]",
            serde_json::to_string(&event.pubkey).unwrap(),
            event.created_at,
            event.kind,
            tags,
            serde_json::to_string(&event.content).unwrap()
        );
        assert_eq!(
            event.id,
            HEXLOWER.encode(&Sha256::digest(serialized.as_bytes()))
        );
    }

    #[test]
    fn tampering_with_any_field_breaks_it() {
        let cases: [fn(&mut NostrEvent); 5] = [
            |e| e.content.push(' '),
            |e| e.created_at += 1,
            |e| e.kind = 1,
            |e| e.pubkey = "11".repeat(32),
            |e| e.tags[0][1] = "other".to_string(),
        ];
        for mutate in cases {
            let (mut event, _) = build();
            mutate(&mut event);
            assert!(event.verify().is_err(), "tampered event must not verify");
        }
    }

    #[test]
    fn wrong_event_signature_fails() {
        let (mut event, _) = build();
        let other = NostrKey::derive_discovery(&[99u8; 32]).unwrap();
        let digest = hex_to_digest(&event.id).unwrap();
        event.sig = HEXLOWER.encode(&other.sign_digest(&digest).unwrap());
        assert!(event.verify().is_err());
    }

    #[test]
    fn json_roundtrip_preserves_the_id() {
        let (event, _) = build();
        let json = serde_json::to_string(&event).unwrap();
        let parsed: NostrEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, event);
        assert_eq!(parsed.compute_id(), event.id);
        parsed.verify().expect("roundtripped event must verify");
    }

    #[test]
    fn created_at_is_never_after_now() {
        let secret = SecretKey::from([12u8; 32]);
        let key = NostrKey::derive_discovery(&secret.to_bytes()).unwrap();
        let tag = record::discovery_tag(&secret.public());
        let sig = record::sign_record(&secret, b"{}");
        let event = NostrEvent::record(&key, &tag, &sig, "{}", NOW + 30, NOW + 3_600, NOW).unwrap();
        assert_eq!(
            event.created_at, NOW,
            "clock skew must not date the event ahead"
        );
        assert_eq!(event.expiration(), Some(NOW + 3_600));
    }

    #[test]
    fn no_searchable_t_tag_is_emitted() {
        let (event, _) = build();
        assert!(
            event
                .tags
                .iter()
                .all(|t| t.first().map(String::as_str) != Some("t")),
            "a `t` tag would make the whole user base enumerable in one query"
        );
        assert_eq!(event.tags.len(), 3);
    }

    #[test]
    fn tag_namespace_is_present() {
        let (event, _) = build();
        assert!(event.d_tag().unwrap().starts_with(TAG_NAMESPACE));
    }

    #[test]
    fn oversized_or_empty_content_is_rejected() {
        let secret = SecretKey::from([13u8; 32]);
        let key = NostrKey::derive_discovery(&secret.to_bytes()).unwrap();
        let tag = record::discovery_tag(&secret.public());
        let big = "x".repeat(record::MAX_CONTENT_BYTES + 1);
        assert!(NostrEvent::record(&key, &tag, "00", &big, NOW, NOW + 60, NOW).is_err());
        assert!(NostrEvent::record(&key, &tag, "00", "", NOW, NOW + 60, NOW).is_err());
    }

    #[test]
    fn end_to_end_record_verifies_through_the_event() {
        // The full publish path: sign, wrap, verify the event, then accept the
        // record exactly as a resolver would.
        let secret = SecretKey::from([14u8; 32]);
        let (event, body) = build_record_event(&secret, &sample_record(), NOW).unwrap();
        event.verify().unwrap();
        let accepted = record::accept_record(
            &secret.public(),
            &body,
            event.record_signature().unwrap(),
            NOW + 10,
        )
        .expect("record inside a verified event must be accepted");
        assert_eq!(
            accepted.relay_url.as_deref(),
            Some("https://relay.example.com")
        );
    }

    #[test]
    fn record_for_one_endpoint_is_rejected_under_another() {
        let alice = SecretKey::from([21u8; 32]);
        let bob = SecretKey::from([22u8; 32]);
        let (event, body) = build_record_event(&alice, &sample_record(), NOW).unwrap();
        assert!(record::accept_record(
            &alice.public(),
            &body,
            event.record_signature().unwrap(),
            NOW + 10
        )
        .is_ok());
        assert!(record::accept_record(
            &bob.public(),
            &body,
            event.record_signature().unwrap(),
            NOW + 10
        )
        .is_err());
    }
}
