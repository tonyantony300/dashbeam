//! Nostr-backed endpoint discovery.
//!
//! Publishes and resolves an endpoint's addressing information (`EndpointData`)
//! as a signed, addressable Nostr event instead of a pkarr/DNS record. The relay
//! is only a noticeboard: it never carries transfer data, and it is trusted for
//! availability, not integrity — every record is verified against the published
//! endpoint key before it is used.
//!
//! Split in two layers:
//!
//! - [`record`]: the payload and its signature. The signature is what makes a
//!   record trustworthy; a valid Nostr event signature only proves *who wrote
//!   the event*, so anyone can mint a keypair and claim someone else's endpoint
//!   id. The payload is signed by the iroh endpoint key and verified against the
//!   id being resolved.
//! - `event` / `keys` (later): the Nostr envelope (kind 30078, NIP-01 id,
//!   BIP-340 signature) and the derived per-device Nostr key.
//!
//! The relay never learns the endpoint id from the record: the `d` tag is
//! [`discovery_tag`], a namespaced hash, and the raw id is not repeated in the
//! body. It is only bound to the record inside the signed message, where it
//! cannot be dropped without invalidating the signature.

pub mod record;

#[cfg(not(target_arch = "wasm32"))]
mod event;
#[cfg(not(target_arch = "wasm32"))]
mod keys;

pub use record::{
    accept_record, discovery_tag, sign_record, verify_record, EndpointRecord, MAX_ADDRS,
    MAX_CLOCK_SKEW_SECS, MAX_CONTENT_BYTES, MAX_TTL_SECS, RECORD_SIGNATURE_DOMAIN, RECORD_VERSION,
    TAG_NAMESPACE,
};

#[cfg(not(target_arch = "wasm32"))]
pub use event::{build_record_event, NostrEvent};
#[cfg(not(target_arch = "wasm32"))]
pub use keys::NostrKey;

/// Addressable (NIP-78) parameterized replaceable event kind.
pub const KIND_ENDPOINT_RECORD: u64 = 30078;

/// Tags carried by a published record event.
pub const TAG_D: &str = "d";
/// NIP-40 expiration tag.
pub const TAG_EXPIRATION: &str = "expiration";
/// Hex ed25519 signature over the record's signed message.
pub const TAG_SIGNATURE: &str = "sig";
