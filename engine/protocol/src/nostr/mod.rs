//! Nostr-backed endpoint discovery.
//!
//! Publishes and resolves an endpoint's addressing information (`EndpointData`)
//! as a signed, addressable Nostr event instead of a pkarr/DNS record. The relay
//! is only a noticeboard: it never carries transfer data, and it is trusted for
//! availability, not integrity — every record is verified against the published
//! endpoint key before it is used.
//!
//! Layers, bottom up:
//!
//! - [`record`]: the payload and its signature. The signature is what makes a
//!   record trustworthy; a valid Nostr event signature only proves *who wrote
//!   the event*, so anyone can mint a keypair and claim someone else's endpoint
//!   id. The payload is signed by the iroh endpoint key and verified against the
//!   id being resolved.
//! - [`event`] / [`keys`]: the Nostr envelope (kind 30078, NIP-01 id, BIP-340
//!   signature) and the derived per-device Nostr key.
//! - [`wire`]: a minimal relay client (one connection per operation).
//! - [`lookup`]: the iroh [`AddressLookup`](iroh::address_lookup::AddressLookup)
//!   that ties them together.
//!
//! [`relays`] is target-agnostic so the shared discovery config can validate a
//! Nostr relay list on every platform, including the web build.
//!
//! The relay never learns the endpoint id from the record: the `d` tag is
//! [`discovery_tag`], a namespaced hash, and the raw id is not repeated in the
//! body. It is only bound to the record inside the signed message, where it
//! cannot be dropped without invalidating the signature.
//!
//! # Feature gate
//!
//! Everything that touches secp256k1, SHA-256 or a websocket lives behind the
//! `nostr-discovery` cargo feature. [`relays`] and [`record`] are always
//! compiled: they are plain data and validation, and the shared discovery
//! config needs to recognise the mode either way.

pub mod record;
pub mod relays;

#[cfg(all(feature = "nostr-discovery", all(test, not(target_arch = "wasm32"))))]
mod bip340_tests;
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
mod event;
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub mod keys;
#[cfg(all(feature = "nostr-discovery", all(test, not(target_arch = "wasm32"))))]
mod live;
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub mod lookup;
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub mod probe;
#[cfg(all(feature = "nostr-discovery", all(test, not(target_arch = "wasm32"))))]
pub mod testing;
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub mod wire;

pub use record::{
    accept_record, discovery_tag, sign_record, verify_record, EndpointRecord, MAX_ADDRS,
    MAX_CLOCK_SKEW_SECS, MAX_CONTENT_BYTES, MAX_TTL_SECS, RECORD_SIGNATURE_DOMAIN, RECORD_VERSION,
    TAG_NAMESPACE,
};
pub use relays::{default_relays, parse_relays, DEFAULT_RELAYS, MAX_RELAYS};

#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub use event::{build_record_event, NostrEvent};
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub use keys::NostrKey;
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub use lookup::{NostrLookup, NostrLookupBuilder};
#[cfg(all(feature = "nostr-discovery", not(target_arch = "wasm32")))]
pub use probe::probe_relays;

/// Addressable (NIP-78) parameterized replaceable event kind.
pub const KIND_ENDPOINT_RECORD: u64 = 30078;

/// Tags carried by a published record event.
pub const TAG_D: &str = "d";
/// NIP-40 expiration tag.
pub const TAG_EXPIRATION: &str = "expiration";
/// Hex ed25519 signature over the record's signed message.
pub const TAG_SIGNATURE: &str = "sig";

/// How long a published record claims to be valid for.
pub const RECORD_TTL_SECS: u64 = 3_600;

/// Republish interval. Comfortably inside [`RECORD_TTL_SECS`] so a record never
/// lapses while the device is up.
pub const REPUBLISH_SECS: u64 = 1_800;

/// True when this build can actually talk to relays.
pub const ENABLED: bool = cfg!(all(
    feature = "nostr-discovery",
    not(target_arch = "wasm32")
));
