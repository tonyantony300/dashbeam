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
