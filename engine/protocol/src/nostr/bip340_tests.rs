//! BIP-340 known-answer tests.
//!
//! The relay tests caught a signing bug that every self-consistency test had
//! happily passed: `k256`'s `Signer`/`Verifier` impls hash their input first, so
//! signing a 32-byte event id produced a signature over `SHA-256(id)`. Our own
//! verifier made the same mistake, so both ends agreed and nobody noticed until
//! a real relay checked it with libsecp256k1.
//!
//! These vectors come from the BIP-340 reference and are deliberately external:
//! any future refactor that re-hashes the input fails here immediately instead
//! of in production.
//!
//! References: <https://github.com/bitcoin/bips/blob/master/bip-0340/test-vectors.csv>

use data_encoding::HEXLOWER;
use k256::schnorr::{
    signature::hazmat::{PrehashSigner, PrehashVerifier},
    Signature, SigningKey, VerifyingKey,
};

fn bytes32(hex: &str) -> [u8; 32] {
    let decoded = HEXLOWER.decode(hex.as_bytes()).expect("hex");
    decoded.as_slice().try_into().expect("32 bytes")
}

fn sig64(hex: &str) -> Signature {
    let decoded = HEXLOWER.decode(hex.as_bytes()).expect("hex");
    Signature::try_from(decoded.as_slice()).expect("64-byte signature")
}

/// BIP-340 test vector index 0: the canonical "sign this exact 32-byte message"
/// case. If this passes, `sign_prehash` really signs the digest as given.
#[test]
fn vector_0_signs_the_message_verbatim() {
    let secret = bytes32("0000000000000000000000000000000000000000000000000000000000000003");
    let message = bytes32("0000000000000000000000000000000000000000000000000000000000000000");
    let expected_pubkey = "f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9";
    let expected_sig = "e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca8215\
                        25f66a4a85ea8b71e482a74f382d2ce5ebeee8fdb2172f477df4900d310536c0";

    let signing = SigningKey::from_bytes((&secret).into()).expect("key");
    assert_eq!(
        HEXLOWER.encode(&signing.verifying_key().to_bytes()),
        expected_pubkey,
        "derived public key must match the vector"
    );

    let signature: Signature = signing.sign_prehash(&message).expect("sign");
    assert_eq!(
        HEXLOWER.encode(&signature.to_bytes()),
        expected_sig.replace(char::is_whitespace, ""),
        "BIP-340 signature must match the reference vector"
    );
}

/// The same vector through the verifier: a correct implementation accepts the
/// reference signature, and rejects it once the message is altered.
#[test]
fn reference_signature_verifies_and_tampering_fails() {
    let pubkey = bytes32("f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9");
    let message = bytes32("0000000000000000000000000000000000000000000000000000000000000000");
    let signature = sig64(
        "e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca8215\
         25f66a4a85ea8b71e482a74f382d2ce5ebeee8fdb2172f477df4900d310536c0",
    );

    let verifying = VerifyingKey::from_bytes(&pubkey.into()).expect("pubkey");
    verifying
        .verify_prehash(&message, &signature)
        .expect("reference signature must verify");

    let mut tampered = message;
    tampered[0] ^= 1;
    assert!(
        verifying.verify_prehash(&tampered, &signature).is_err(),
        "a changed message must not verify"
    );
}

/// An event signed by an independent implementation (nostr-tools 2.26, over
/// its own NIP-01 id derivation) must verify through [`NostrEvent::verify`].
///
/// The trait vectors above cannot catch the shipped bug class: they exercise
/// `k256` directly, so event construction and `verify` could both switch to
/// hashing the id again and every test would still pass. This one fails the
/// moment the production path stops signing and verifying the raw digest.
#[test]
fn event_signed_by_an_independent_implementation_verifies() {
    use crate::nostr::{NostrEvent, KIND_ENDPOINT_RECORD};

    let event: NostrEvent = serde_json::from_value(serde_json::json!({
        "id": "408fc2f6e6369dbcbe12fdcb259982d31cae6a8cf48136b648da9df54c9a0d12",
        "pubkey": "99c2aa85d2b21a62f396907a802a58e521dafd5bddaccbd72786eea189bc4dc9",
        "created_at": 1700000000u64,
        "kind": 30078u64,
        "tags": [
            ["d", "iroh:ep:52168a9c192c6d153a2f0b1ce4f4144cd40ef9d86ad3fefc7f4caa1adb5ae969"],
            ["sig", "c31c4408a19a3a7abb70ff19eb5efaf3a89d798d8a41e95e1c9d509213ce6c5d73c5be416943e7afe51a51adbeb97c4c173b33c566ec674683556d87e8210b100"],
            ["expiration", "1700003600"],
        ],
        "content": "{\"v\":1,\"relay_url\":\"https://relay.example.com\",\"addrs\":[\"192.0.2.10:4433\"],\"ts\":1700000000,\"exp\":1700003600}",
        "sig": "b998197b2c0de7eb6529e6bc66753dacd5f04701e3500f044f1476b64b0f6b42e726c8f354c36819bf57f239731c802dd130eea301c956dadaaf359a9d5f821d"
    }))
    .expect("pinned event parses");

    assert_eq!(event.kind, KIND_ENDPOINT_RECORD);
    assert_eq!(
        event.compute_id(),
        event.id,
        "our NIP-01 serialization must agree with the independent one"
    );
    event
        .verify()
        .expect("an externally signed event must verify");

    // And the same check the production verifier makes, spelled out, so a
    // regression points at the digest rather than "something in verify".
    let digest: [u8; 32] = HEXLOWER
        .decode(event.id.as_bytes())
        .expect("hex id")
        .as_slice()
        .try_into()
        .expect("32 bytes");
    let pubkey: [u8; 32] = HEXLOWER
        .decode(event.pubkey.as_bytes())
        .expect("hex pubkey")
        .as_slice()
        .try_into()
        .expect("32 bytes");
    let sig = sig64(&event.sig);
    VerifyingKey::from_bytes(&pubkey.into())
        .expect("pubkey")
        .verify_prehash(&digest, &sig)
        .expect("the signature must cover the event id, not a hash of it");
}

/// A production-built event must verify under an independent prehash check:
/// the same `verify_prehash` a relay or another client would use.
#[test]
fn production_event_verifies_under_a_prehash_check() {
    use crate::nostr::event::build_record_event;
    use crate::nostr::record::EndpointRecord;

    let secret = iroh::SecretKey::from([17u8; 32]);
    let record = EndpointRecord::new(
        Some("https://relay.example.com".to_string()),
        vec![],
        1_700_000_000,
        3_600,
    );
    let (event, _body) = build_record_event(&secret, &record, 1_700_000_000).unwrap();
    let digest: [u8; 32] = HEXLOWER
        .decode(event.id.as_bytes())
        .unwrap()
        .as_slice()
        .try_into()
        .unwrap();
    let pubkey: [u8; 32] = HEXLOWER
        .decode(event.pubkey.as_bytes())
        .unwrap()
        .as_slice()
        .try_into()
        .unwrap();
    VerifyingKey::from_bytes(&pubkey.into())
        .unwrap()
        .verify_prehash(&digest, &sig64(&event.sig))
        .expect("a production event must verify as BIP-340 prehash input");
}

/// Guards against the exact regression that shipped: the hashing `Verifier`
/// impl must NOT accept a signature made over the raw digest, because it hashes
/// the input first. If this ever starts passing, someone has changed which
/// trait the code uses.
#[test]
fn hashing_verifier_does_not_accept_a_prehashed_signature() {
    let pubkey = bytes32("f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9");
    let message = bytes32("0000000000000000000000000000000000000000000000000000000000000000");
    let signature = sig64(
        "e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca8215\
         25f66a4a85ea8b71e482a74f382d2ce5ebeee8fdb2172f477df4900d310536c0",
    );
    let verifying = VerifyingKey::from_bytes(&pubkey.into()).expect("pubkey");

    // `Verifier::verify` hashes its input, so it must disagree with the vector.
    use k256::schnorr::signature::Verifier;
    assert!(
        verifying.verify(&message, &signature).is_err(),
        "the hashing verifier must not accept a prehashed signature"
    );
}
