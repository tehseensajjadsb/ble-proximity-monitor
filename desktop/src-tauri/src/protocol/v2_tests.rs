//! Every value in spec section 4.8.

use super::*;

fn hex<const N: usize>(text: &str) -> [u8; N] {
    assert_eq!(text.len(), N * 2, "{text}");
    std::array::from_fn(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap())
}

/// Every copy of `bytes` with exactly one bit changed.
fn one_bit_changed(bytes: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    (0..bytes.len() * 8).map(|bit| {
        let mut changed = bytes.to_vec();
        changed[bit / 8] ^= 1 << (bit % 8);
        changed
    })
}

const ID: &str = "7f3c9a524b1e";
const S: &str = "000102030405060708090a0b0c0d0e0f";
const R: &str = "101112131415161718191a1b1c1d1e1f";
const PHONE_PRIV: &str = "06c805fb5175e8f9625a037b6667056f01713403c17c4a48147ab6d0bb3d52a8";
const PHONE_PUB: &str = "9685ee9bc7268d0bac1ce3551bbaf1bdac035cb1539a4add368051fec595d5040bd67bd1085b843ab42289515cdd43b60104b0b9785e8f169881064f7e443a1e";
const MASTER_PRIV: &str = "9c2dfb8198496c7ef16e55ef6ec7926ae23563d94303f38da4df261b15b5b24c";
const MASTER_PUB: &str = "564c1894909735f6fe4972b99e484706fb9500b71d87aa4578221c62d1583cbc7939ff64719add8c534a30758e4ce80d6a15843e3509f1585dfd9d276ec28053";
const COMMIT: &str = "6feb1121079d701596b8afb618948a1b8407ad4afddc6fb8720d9f78908abdb7";
const MASTER_TAG: &str = "b708a58bd18f2af25df2c7937633dd05";
const Z: &str = "b3c7edcafc740a8dd3dc95a57123da54488c71e72a078956d6af17fecd567df3";
const K_ADV: &str = "65815eb48a2ac98edd76d662c0e600deb17580f957de878f069c83253f2e53a3";
const K_STATUS: &str = "d5a9b0cf2975addbb8d3b2454a552c29d249ded3c068cdf8a8c9212347aa5019";
const PHONE_TAG: &str = "c83acd3b997145372b6932e16bf7e38c";
const CHECK: &str = "687052";

fn id() -> DeviceId {
    hex(ID)
}
fn secret() -> Secret {
    Secret(hex(S))
}
fn phone() -> KeyPair {
    KeyPair::from_private(&hex(PHONE_PRIV)).unwrap()
}
fn master() -> KeyPair {
    KeyPair::from_private(&hex(MASTER_PRIV)).unwrap()
}

#[test]
fn public_keys_commitment_and_shared_secret() {
    assert_eq!(phone().public(), hex(PHONE_PUB));
    assert_eq!(master().public(), hex(MASTER_PUB));
    assert_eq!(commitment(&hex(PHONE_PUB), &hex(R)), hex(COMMIT));
    assert_eq!(phone().shared(&hex(MASTER_PUB)), Some(hex(Z)));
    assert_eq!(master().shared(&hex(PHONE_PUB)), Some(hex(Z)));
}

#[test]
fn master_message_is_accepted_only_unchanged() {
    let c = hex(COMMIT);
    let message = master_message(&secret(), id(), &c, &hex(MASTER_PUB));
    assert_eq!(message[..64], hex::<64>(MASTER_PUB));
    assert_eq!(message[64..], hex::<16>(MASTER_TAG));
    assert_eq!(
        read_master_message(&secret(), id(), &c, &message),
        Some(hex(MASTER_PUB))
    );
    for changed in one_bit_changed(&message) {
        assert_eq!(read_master_message(&secret(), id(), &c, &changed), None);
    }
    let wrong = Secret([0; 16]);
    assert_eq!(read_master_message(&wrong, id(), &c, &message), None);
    assert_eq!(
        read_master_message(&secret(), id(), &c, &message[1..]),
        None
    );
}

#[test]
fn both_sides_derive_the_same_keys_and_check_number() {
    let (message, on_phone) =
        phone_message(&phone(), &hex(R), &secret(), id(), &hex(MASTER_PUB)).unwrap();
    assert_eq!(message[..64], hex::<64>(PHONE_PUB));
    assert_eq!(message[64..80], hex::<16>(R));
    assert_eq!(message[80..], hex::<16>(PHONE_TAG));

    let on_desktop =
        read_phone_message(&master(), &secret(), id(), &hex(COMMIT), &message).unwrap();
    for pairing in [on_phone, on_desktop] {
        assert_eq!(pairing.keys.adv, hex(K_ADV));
        assert_eq!(pairing.keys.status, hex(K_STATUS));
        assert_eq!(pairing.check_number, CHECK);
    }
}

#[test]
fn changed_phone_message_or_commitment_is_refused() {
    let (message, _) = phone_message(&phone(), &hex(R), &secret(), id(), &hex(MASTER_PUB)).unwrap();
    let read =
        |c: &[u8; 32], m: &[u8]| read_phone_message(&master(), &secret(), id(), c, m).is_some();
    for changed in one_bit_changed(&message) {
        assert!(!read(&hex(COMMIT), &changed));
    }
    for changed in one_bit_changed(&hex::<32>(COMMIT)) {
        assert!(!read(&first(&changed), &message));
    }
    assert!(!read(&hex(COMMIT), &message[..95]));
}

#[test]
fn a_point_off_the_curve_is_refused() {
    let mut off = hex::<64>(PHONE_PUB);
    off[63] ^= 1;
    assert_eq!(master().shared(&off), None);
    assert_eq!(master().shared(&[0; 64]), None);
    assert!(phone_message(&phone(), &hex(R), &secret(), id(), &off).is_none());
}

#[test]
fn frame_vectors_in_both_directions() {
    let k_adv = hex(K_ADV);
    let cases = [
        (
            FrameKind::Pairing,
            pairing_code(&hex(COMMIT)),
            uuid!("e707f56e-227f-3c9a-524b-1e6feb112107"),
        ),
        (
            FrameKind::Identity,
            identity_code(&k_adv, id(), 2_000_000),
            uuid!("e707f56e-217f-3c9a-524b-1e182003feb6"),
        ),
        (
            FrameKind::Identity,
            identity_code(&k_adv, id(), 2_000_001),
            uuid!("e707f56e-217f-3c9a-524b-1ea1f5e113a9"),
        ),
    ];
    for (kind, code, uuid) in cases {
        let frame = Frame {
            kind,
            device_id: id(),
            code,
        };
        assert_eq!(frame.to_uuid(), uuid);
        assert_eq!(Frame::from_uuid(uuid), Some(frame));
    }
}

#[test]
fn a_code_with_one_bit_changed_does_not_match() {
    let k_adv = hex(K_ADV);
    for code in [
        identity_code(&k_adv, id(), 2_000_000),
        pairing_code(&hex(COMMIT)),
    ] {
        assert!(matches(&code, &code));
        for changed in one_bit_changed(&code) {
            assert!(!matches(&code, &changed));
        }
    }
}

#[test]
fn other_prefixes_versions_and_types_are_ignored() {
    for uuid in [
        uuid!("e707f56f-217f-3c9a-524b-1e182003feb6"), // prefix
        uuid!("e707f56e-117f-3c9a-524b-1ea1b2c3d400"), // version 1
        uuid!("e707f56e-317f-3c9a-524b-1e182003feb6"), // version 3
        uuid!("e707f56e-237f-3c9a-524b-1e182003feb6"), // type 3
        super::super::STATUS_SERVICE_UUID,
    ] {
        assert_eq!(Frame::from_uuid(uuid), None, "{uuid}");
    }
}

#[test]
fn slots_are_fifteen_minutes() {
    assert_eq!(slot(1_800_000_000), 2_000_000);
    assert_eq!(slot(1_800_000_899), 2_000_000);
    assert_eq!(slot(1_800_000_900), 2_000_001);
}

#[test]
fn signed_status_vectors_and_refusals() {
    let key = hex(K_STATUS);
    for (status, counter, text) in [
        (Status::Active, 1, "0201000000010874c2d83a204309"),
        (Status::Replaced, 2, "0203000000022692e21d53dde01a"),
    ] {
        let bytes = signed_status(&key, id(), status, counter);
        assert_eq!(bytes, hex(text));
        assert_eq!(
            read_status(&key, id(), counter - 1, &bytes),
            Some((status, counter))
        );
        // The same or an older counter.
        assert_eq!(read_status(&key, id(), counter, &bytes), None);
        assert_eq!(read_status(&key, id(), counter + 1, &bytes), None);
        for changed in one_bit_changed(&bytes) {
            assert_eq!(read_status(&key, id(), 0, &changed), None);
        }
        assert_eq!(read_status(&key, id(), 0, &bytes[..13]), None);
        assert_eq!(read_status(&key, [0; 6], 0, &bytes), None);
    }
}

#[test]
fn qr_payload_round_trip_and_rejections() {
    let text = qr_payload(id(), &secret());
    assert_eq!(
        text,
        r#"{"v":2,"id":"7f3c9a524b1e","s":"000102030405060708090a0b0c0d0e0f"}"#
    );
    assert!(parse_qr_payload(&text) == Some((id(), secret())));
    assert!(parse_qr_payload(&text.replace('}', r#","x":true}"#)).is_some());
    for bad in [
        text.replace(r#""v":2"#, r#""v":1"#),
        text.replace(r#""v":2"#, r#""v":"2""#),
        text.replace("7f3c", "7F3C"),
        text.replace("0e0f", "0E0F"),
        text.replace("0e0f", "0e"),
        r#"{"v":2,"id":"7f3c9a524b1e"}"#.to_string(),
    ] {
        assert!(parse_qr_payload(&bad).is_none(), "{bad}");
    }
}

#[test]
fn generated_keys_and_secrets_differ() {
    let (a, b) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    assert_ne!(a.public(), b.public());
    assert!(Secret::generate().unwrap() != Secret::generate().unwrap());
}
