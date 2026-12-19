//! Per-device Nostr keys.
//!
//! Nostr uses secp256k1 (BIP-340 Schnorr); iroh uses ed25519. The two key
//! spaces are disjoint, so the device's Nostr key is *derived* from the iroh
//! secret rather than reused. Derivation is deterministic (the same device
//! always has the same npub), domain-separated from the record signature, and
//! one-way, so a Nostr key never reveals the iroh secret.
//!
//! A separate key is derived per purpose. Discovery and messaging use different
//! domain strings so a relay cannot link a device's discovery record to its DM
//! inbox.

use anyhow::{anyhow, bail};
use k256::schnorr::{signature::hazmat::PrehashSigner, SigningKey};
use sha2::{Digest, Sha256};

/// Domain for the discovery-record Nostr identity.
pub const DISCOVERY_KEY_DOMAIN: &[u8] = b"dashbeam/nostr-key/v1";

/// Domain for the (future) private messaging identity. Never publish a record
/// under this key: the whole point is that it is not linkable to discovery.
pub const MESSAGING_KEY_DOMAIN: &[u8] = b"dashbeam/nostr-msg-key/v1";

/// A secp256k1 keypair for Nostr, derived from a device secret.
#[derive(Clone)]
pub struct NostrKey {
    signing: SigningKey,
}

impl std::fmt::Debug for NostrKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print secret material.
        f.debug_struct("NostrKey")
            .field("pubkey", &self.pubkey_hex())
            .finish()
    }
}

impl NostrKey {
    /// Derives the discovery identity from a device secret (32 bytes).
    ///
    /// `device_secret` is the raw iroh secret key; callers pass
    /// `secret_key.to_bytes()`.
    pub fn derive_discovery(device_secret: &[u8; 32]) -> anyhow::Result<Self> {
        Self::derive(DISCOVERY_KEY_DOMAIN, device_secret)
    }

    /// Derives the messaging identity. Kept apart from [`Self::derive_discovery`]
    /// so the two npubs are unlinkable.
    pub fn derive_messaging(device_secret: &[u8; 32]) -> anyhow::Result<Self> {
        Self::derive(MESSAGING_KEY_DOMAIN, device_secret)
    }

    fn derive(domain: &[u8], device_secret: &[u8; 32]) -> anyhow::Result<Self> {
        // The counter only advances if the hash lands on an invalid scalar,
        // which is a ~2^-128 event; the loop exists so it cannot fail in theory.
        for counter in 0u8..=u8::MAX {
            let mut hasher = Sha256::new();
            hasher.update(domain);
            hasher.update(device_secret);
            hasher.update([counter]);
            let candidate = hasher.finalize();
            if let Ok(signing) = SigningKey::from_bytes(&candidate) {
                return Ok(Self { signing });
            }
        }
        bail!("could not derive a valid nostr key")
    }

    /// The 32-byte x-only public key (the Nostr `pubkey`, a.k.a. npub).
    pub fn public_key(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes().into()
    }

    /// Hex-encoded x-only public key.
    pub fn pubkey_hex(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.public_key())
    }

    /// BIP-340 sign of a 32-byte digest.
    ///
    /// Uses `PrehashSigner`, not `Signer`: the latter hashes its input with
    /// SHA-256 first, so a 32-byte event id would be signed as `SHA-256(id)`.
    /// libsecp256k1 — and therefore every relay — rejects that signature even
    /// though a same-mistake verifier accepts it.
    pub fn sign_digest(&self, digest: &[u8; 32]) -> anyhow::Result<[u8; 64]> {
        let signature: k256::schnorr::Signature = self
            .signing
            .sign_prehash(digest)
            .map_err(|e| anyhow!("nostr signing failed: {e}"))?;
        Ok(signature.to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::schnorr::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};

    #[test]
    fn derivation_is_deterministic() {
        let secret = [42u8; 32];
        let a = NostrKey::derive_discovery(&secret).unwrap();
        let b = NostrKey::derive_discovery(&secret).unwrap();
        assert_eq!(a.public_key(), b.public_key());
        assert_eq!(a.pubkey_hex().len(), 64);
    }

    #[test]
    fn different_devices_get_different_keys() {
        let a = NostrKey::derive_discovery(&[1u8; 32]).unwrap();
        let b = NostrKey::derive_discovery(&[2u8; 32]).unwrap();
        assert_ne!(a.public_key(), b.public_key());
    }

    #[test]
    fn discovery_and_messaging_are_unlinkable() {
        let secret = [7u8; 32];
        let discovery = NostrKey::derive_discovery(&secret).unwrap();
        let messaging = NostrKey::derive_messaging(&secret).unwrap();
        assert_ne!(
            discovery.public_key(),
            messaging.public_key(),
            "messaging must not reuse the discovery identity"
        );
    }

    #[test]
    fn signing_produces_a_verifiable_signature() {
        let key = NostrKey::derive_discovery(&[3u8; 32]).unwrap();
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&Sha256::digest(b"hello nostr"));
        let sig_bytes = key.sign_digest(&digest).unwrap();
        let sig = Signature::try_from(sig_bytes.as_slice()).unwrap();
        let verifying = VerifyingKey::from_bytes(&key.public_key().into()).unwrap();
        verifying
            .verify_prehash(&digest, &sig)
            .expect("signature must verify under our own public key");
    }

    #[test]
    fn debug_does_not_leak_the_secret() {
        let key = NostrKey::derive_discovery(&[9u8; 32]).unwrap();
        let rendered = format!("{key:?}");
        assert!(rendered.contains("NostrKey"));
        assert!(!rendered.contains("signing"));
    }
}
