//! Bluetooth protocol, version 2 (spec section 4): frames, codes, key exchange,
//! signed status and QR code. No I/O and no UI code.
//!
//! The phone's half of each step is here too, for the tests and the simulator.
//! No type shows a secret when printed, so none reaches a log.

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey, ecdh::diffie_hellman};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::{Uuid, uuid};

use super::{FRAME_PREFIX, parse_device_id, to_hex};

pub const PAIR_CHARACTERISTIC_UUID: Uuid = uuid!("5a0c4c1e-7d0b-4c55-9d0e-3f1b6a2f8e47");
/// Seconds in which an identity frame keeps the same code.
pub const SLOT_SECONDS: i64 = 900;
/// `MasterPub | tag`, written to the pairing characteristic.
pub const MASTER_MESSAGE_LEN: usize = 80;
/// `PhonePub | r | tag`, read back from it.
pub const PHONE_MESSAGE_LEN: usize = 96;
pub const STATUS_LEN: usize = 14;

const TYPE_IDENTITY: u8 = 0x21;
const TYPE_PAIRING: u8 = 0x22;
const STATUS_VERSION: u8 = 0x02;

pub type DeviceId = [u8; 6];
/// A P-256 point as X then Y, without the `04` prefix.
pub type PublicKeyBytes = [u8; 64];

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC accepts any key length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

fn first<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&bytes[..N]);
    out
}

/// Compares tags and codes in constant time.
pub fn matches(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameKind {
    Identity,
    Pairing,
}

/// What a phone broadcasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Frame {
    pub kind: FrameKind,
    pub device_id: DeviceId,
    pub code: [u8; 5],
}

impl Frame {
    pub fn to_uuid(self) -> Uuid {
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&FRAME_PREFIX);
        bytes[4] = match self.kind {
            FrameKind::Identity => TYPE_IDENTITY,
            FrameKind::Pairing => TYPE_PAIRING,
        };
        bytes[5..11].copy_from_slice(&self.device_id);
        bytes[11..16].copy_from_slice(&self.code);
        Uuid::from_bytes(bytes)
    }

    /// `None` for any UUID without the right prefix, version and type. It does
    /// not check the code.
    pub fn from_uuid(uuid: Uuid) -> Option<Self> {
        let bytes = uuid.as_bytes();
        if bytes[0..4] != FRAME_PREFIX {
            return None;
        }
        let kind = match bytes[4] {
            TYPE_IDENTITY => FrameKind::Identity,
            TYPE_PAIRING => FrameKind::Pairing,
            _ => return None,
        };
        Some(Self {
            kind,
            device_id: first(&bytes[5..11]),
            code: first(&bytes[11..16]),
        })
    }
}

/// The 15-minute slot holding a UTC Unix time.
pub fn slot(unix_seconds: i64) -> u32 {
    u32::try_from(unix_seconds.div_euclid(SLOT_SECONDS).max(0)).unwrap_or(u32::MAX)
}

/// The code of an identity frame.
pub fn identity_code(k_adv: &[u8; 32], id: DeviceId, slot: u32) -> [u8; 5] {
    first(&hmac(
        k_adv,
        &[b"proximity/2 adv", &id, &slot.to_be_bytes()],
    ))
}

/// The secret `S` in a QR code.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Secret(pub [u8; 16]);

impl Secret {
    pub fn generate() -> Result<Self, getrandom::Error> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)?;
        Ok(Self(bytes))
    }
}

/// The text of the registration QR code.
pub fn qr_payload(id: DeviceId, secret: &Secret) -> String {
    format!(
        r#"{{"v":2,"id":"{}","s":"{}"}}"#,
        to_hex(&id),
        to_hex(&secret.0)
    )
}

/// Reads a QR payload. Unknown fields are ignored; any `v` other than the
/// number 2, or a malformed `id` or `s`, is rejected.
pub fn parse_qr_payload(text: &str) -> Option<(DeviceId, Secret)> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    if value.get("v")?.as_u64() != Some(2) {
        return None;
    }
    let id = parse_device_id(value.get("id")?.as_str()?)?;
    let s = value.get("s")?.as_str()?;
    let is_lower_hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    if s.len() != 32 || !s.bytes().all(is_lower_hex) {
        return None;
    }
    let mut secret = [0; 16];
    for (i, byte) in secret.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some((id, Secret(secret)))
}

/// A key pair for one registration attempt.
pub struct KeyPair(SecretKey);

impl KeyPair {
    pub fn generate() -> Result<Self, getrandom::Error> {
        loop {
            let mut bytes = [0; 32];
            getrandom::fill(&mut bytes)?;
            // Almost every value is a valid key; draw again if not.
            if let Some(pair) = Self::from_private(&bytes) {
                return Ok(pair);
            }
        }
    }

    pub fn from_private(bytes: &[u8; 32]) -> Option<Self> {
        SecretKey::from_slice(bytes).ok().map(Self)
    }

    pub fn public(&self) -> PublicKeyBytes {
        // SEC1 uncompressed form: `04`, then X and Y.
        first(&self.0.public_key().to_sec1_point(false).as_bytes()[1..])
    }

    /// The X coordinate of the ECDH result. `None` if the other key is not a
    /// point on the curve.
    fn shared(&self, other: &PublicKeyBytes) -> Option<[u8; 32]> {
        let mut sec1 = [0x04; 65];
        sec1[1..].copy_from_slice(other);
        let other = PublicKey::from_sec1_bytes(&sec1).ok()?;
        let z = diffie_hellman(self.0.to_nonzero_scalar(), other.as_affine());
        Some(first(z.raw_secret_bytes()))
    }
}

/// `C`, which binds a phone to its key before it sees the desktop's.
pub fn commitment(phone_pub: &PublicKeyBytes, r: &[u8; 16]) -> [u8; 32] {
    Sha256::new()
        .chain_update(phone_pub)
        .chain_update(r)
        .finalize()
        .into()
}

/// The code of a pairing frame.
pub fn pairing_code(commitment: &[u8; 32]) -> [u8; 5] {
    first(commitment)
}

fn master_tag(
    secret: &Secret,
    id: DeviceId,
    commitment: &[u8; 32],
    master_pub: &PublicKeyBytes,
) -> [u8; 16] {
    first(&hmac(
        &secret.0,
        &[b"proximity/2 master", &id, commitment, master_pub],
    ))
}

/// Step 3: what the desktop writes.
pub fn master_message(
    secret: &Secret,
    id: DeviceId,
    commitment: &[u8; 32],
    master_pub: &PublicKeyBytes,
) -> [u8; MASTER_MESSAGE_LEN] {
    let mut out = [0; MASTER_MESSAGE_LEN];
    out[..64].copy_from_slice(master_pub);
    out[64..].copy_from_slice(&master_tag(secret, id, commitment, master_pub));
    out
}

/// Step 4, on the phone: the desktop's public key, if the tag is right.
pub fn read_master_message(
    secret: &Secret,
    id: DeviceId,
    commitment: &[u8; 32],
    message: &[u8],
) -> Option<PublicKeyBytes> {
    if message.len() != MASTER_MESSAGE_LEN {
        return None;
    }
    let master_pub = first(message);
    let expected = master_tag(secret, id, commitment, &master_pub);
    matches(&expected, &message[64..]).then_some(master_pub)
}

/// The keys a registration ends with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub adv: [u8; 32],
    pub status: [u8; 32],
}

/// Never shows the keys, so that no log or error message can.
impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys(hidden)")
    }
}

/// What both sides hold after the key exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub keys: Keys,
    /// Six digits for the operator to compare.
    pub check_number: String,
}

/// `T`, everything both sides have seen.
fn transcript(
    id: DeviceId,
    commitment: &[u8; 32],
    master_pub: &PublicKeyBytes,
    phone_pub: &PublicKeyBytes,
    r: &[u8; 16],
) -> Vec<u8> {
    [&id[..], commitment, master_pub, phone_pub, r].concat()
}

fn derive(secret: &Secret, z: &[u8; 32], t: &[u8]) -> Pairing {
    let mut okm = [0; 64];
    let info = [&b"proximity/2 keys"[..], t].concat();
    Hkdf::<Sha256>::new(Some(&secret.0), z)
        .expand(&info, &mut okm)
        .expect("64 bytes is within what HKDF can give");
    let keys = Keys {
        adv: first(&okm),
        status: first(&okm[32..]),
    };
    let check = hmac(&keys.status, &[b"proximity/2 check", t]);
    Pairing {
        keys,
        check_number: format!("{:06}", u64::from_be_bytes(first(&check)) % 1_000_000),
    }
}

fn phone_tag(k_status: &[u8; 32], t: &[u8]) -> [u8; 16] {
    first(&hmac(k_status, &[b"proximity/2 phone", t]))
}

/// Step 5, on the phone: the value the desktop reads, and the phone's keys.
pub fn phone_message(
    phone: &KeyPair,
    r: &[u8; 16],
    secret: &Secret,
    id: DeviceId,
    master_pub: &PublicKeyBytes,
) -> Option<([u8; PHONE_MESSAGE_LEN], Pairing)> {
    let z = phone.shared(master_pub)?;
    let phone_pub = phone.public();
    let commitment = commitment(&phone_pub, r);
    let t = transcript(id, &commitment, master_pub, &phone_pub, r);
    let pairing = derive(secret, &z, &t);
    let mut out = [0; PHONE_MESSAGE_LEN];
    out[..64].copy_from_slice(&phone_pub);
    out[64..80].copy_from_slice(r);
    out[80..].copy_from_slice(&phone_tag(&pairing.keys.status, &t));
    Some((out, pairing))
}

/// Step 6: checks `C`, then the tag. `commitment_read` is the `C` read in step 2.
pub fn read_phone_message(
    master: &KeyPair,
    secret: &Secret,
    id: DeviceId,
    commitment_read: &[u8; 32],
    message: &[u8],
) -> Option<Pairing> {
    if message.len() != PHONE_MESSAGE_LEN {
        return None;
    }
    let phone_pub: PublicKeyBytes = first(message);
    let r: [u8; 16] = first(&message[64..]);
    if !matches(&commitment(&phone_pub, &r), commitment_read) {
        return None;
    }
    let z = master.shared(&phone_pub)?;
    let t = transcript(id, commitment_read, &master.public(), &phone_pub, &r);
    let pairing = derive(secret, &z, &t);
    matches(&phone_tag(&pairing.keys.status, &t), &message[80..]).then_some(pairing)
}

/// Version 2 has no conflict status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Active,
    Replaced,
}

fn status_tag(k_status: &[u8; 32], id: DeviceId, head: &[u8]) -> [u8; 8] {
    first(&hmac(k_status, &[b"proximity/2 status", &id, head]))
}

/// The bytes written to the status characteristic.
pub fn signed_status(
    k_status: &[u8; 32],
    id: DeviceId,
    status: Status,
    counter: u32,
) -> [u8; STATUS_LEN] {
    let mut out = [0; STATUS_LEN];
    out[0] = STATUS_VERSION;
    out[1] = match status {
        Status::Active => 0x01,
        Status::Replaced => 0x03,
    };
    out[2..6].copy_from_slice(&counter.to_be_bytes());
    let tag = status_tag(k_status, id, &out[..6]);
    out[6..].copy_from_slice(&tag);
    out
}

/// On the phone: the status and counter, if the tag is right and the counter is
/// higher than `last_counter`.
pub fn read_status(
    k_status: &[u8; 32],
    id: DeviceId,
    last_counter: u32,
    bytes: &[u8],
) -> Option<(Status, u32)> {
    if bytes.len() != STATUS_LEN
        || bytes[0] != STATUS_VERSION
        || !matches(&status_tag(k_status, id, &bytes[..6]), &bytes[6..])
    {
        return None;
    }
    let status = match bytes[1] {
        0x01 => Status::Active,
        0x03 => Status::Replaced,
        _ => return None,
    };
    let counter = u32::from_be_bytes(first(&bytes[2..]));
    (counter > last_counter).then_some((status, counter))
}

#[cfg(test)]
#[path = "v2_tests.rs"]
mod tests;
