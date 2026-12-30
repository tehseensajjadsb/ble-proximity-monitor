//! Bluetooth protocol (spec section 4). No I/O and no UI code.
//!
//! The app runs version 2, in [`v2`]. The rest of this file is version 1, now
//! used only by the milestone 0 scanner, apart from the constants and ID helpers.

use uuid::{Uuid, uuid};

pub mod v2;

pub const FRAME_PREFIX: [u8; 4] = [0xe7, 0x07, 0xf5, 0x6e];
/// High four bits: version 1. Low four bits: type 1, phone identity.
pub const FRAME_VERSION_TYPE: u8 = 0x11;
pub const STATUS_SERVICE_UUID: Uuid = uuid!("bd849a75-c99f-4a29-93ce-c2c4a7da3490");
pub const STATUS_CHARACTERISTIC_UUID: Uuid = uuid!("08c26f35-1c06-446c-b461-0c3fe8ad2e3c");
const STATUS_VERSION: u8 = 0x01;

/// The identity a phone broadcasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Frame {
    pub device_id: [u8; 6],
    pub instance_id: [u8; 4],
}

impl Frame {
    pub fn to_uuid(self) -> Uuid {
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&FRAME_PREFIX);
        bytes[4] = FRAME_VERSION_TYPE;
        bytes[5..11].copy_from_slice(&self.device_id);
        bytes[11..15].copy_from_slice(&self.instance_id);
        // Byte 15 is the flags byte, sent as zero.
        Uuid::from_bytes(bytes)
    }

    /// Returns `None` for any UUID without the right prefix, version and type.
    /// The flags byte is ignored.
    pub fn from_uuid(uuid: Uuid) -> Option<Self> {
        let bytes = uuid.as_bytes();
        if bytes[0..4] != FRAME_PREFIX || bytes[4] != FRAME_VERSION_TYPE {
            return None;
        }
        Some(Self {
            device_id: bytes[5..11].try_into().ok()?,
            instance_id: bytes[11..15].try_into().ok()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Active,
    Conflict,
    Replaced,
}

impl Status {
    /// The exact two bytes written to the status characteristic.
    pub fn to_bytes(self) -> [u8; 2] {
        let code = match self {
            Status::Active => 0x01,
            Status::Conflict => 0x02,
            Status::Replaced => 0x03,
        };
        [STATUS_VERSION, code]
    }

    /// `None` for a wrong length, version or status.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [STATUS_VERSION, 0x01] => Some(Status::Active),
            [STATUS_VERSION, 0x02] => Some(Status::Conflict),
            [STATUS_VERSION, 0x03] => Some(Status::Replaced),
            _ => None,
        }
    }
}

/// The text of the registration QR code.
pub fn qr_payload(device_id: [u8; 6]) -> String {
    format!(r#"{{"v":1,"id":"{}"}}"#, to_hex(&device_id))
}

/// Reads a QR payload. Unknown fields are ignored; any `v` other than the
/// number 1, or a malformed `id`, is rejected.
pub fn parse_qr_payload(text: &str) -> Option<[u8; 6]> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    if value.get("v")?.as_u64() != Some(1) {
        return None;
    }
    parse_device_id(value.get("id")?.as_str()?)
}

/// Lowercase hex, the storage and display form of IDs.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Parses a device ID: exactly 12 lowercase hex characters.
pub fn parse_device_id(text: &str) -> Option<[u8; 6]> {
    let is_lower_hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    if text.len() != 12 || !text.bytes().all(is_lower_hex) {
        return None;
    }
    let mut id = [0u8; 6];
    for (i, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: [(&str, [u8; 4], Uuid); 3] = [
        (
            "7f3c9a524b1e",
            [0xa1, 0xb2, 0xc3, 0xd4],
            uuid!("e707f56e-117f-3c9a-524b-1ea1b2c3d400"),
        ),
        (
            "7f3c9a524b1e",
            [0x0b, 0xad, 0xf0, 0x0d],
            uuid!("e707f56e-117f-3c9a-524b-1e0badf00d00"),
        ),
        (
            "000000000001",
            [0xff, 0xff, 0xff, 0xff],
            uuid!("e707f56e-1100-0000-0000-01ffffffff00"),
        ),
    ];

    fn frame(device: &str, instance_id: [u8; 4]) -> Frame {
        Frame {
            device_id: parse_device_id(device).unwrap(),
            instance_id,
        }
    }

    #[test]
    fn test_vectors_encode() {
        for (device, instance, expected) in VECTORS {
            assert_eq!(frame(device, instance).to_uuid(), expected);
        }
    }

    #[test]
    fn test_vectors_decode() {
        for (device, instance, uuid) in VECTORS {
            assert_eq!(Frame::from_uuid(uuid), Some(frame(device, instance)));
        }
    }

    #[test]
    fn wrong_prefix_version_or_type_is_ignored() {
        for uuid in [
            uuid!("e707f56f-117f-3c9a-524b-1ea1b2c3d400"), // prefix
            uuid!("e707f56e-217f-3c9a-524b-1ea1b2c3d400"), // version 2
            uuid!("e707f56e-127f-3c9a-524b-1ea1b2c3d400"), // type 2
            uuid!("6ef507e7-117f-3c9a-524b-1ea1b2c3d400"), // prefix reversed
            STATUS_SERVICE_UUID,
        ] {
            assert_eq!(Frame::from_uuid(uuid), None, "{uuid}");
        }
    }

    #[test]
    fn flags_byte_is_ignored() {
        let uuid = uuid!("e707f56e-117f-3c9a-524b-1ea1b2c3d4ff");
        assert_eq!(
            Frame::from_uuid(uuid),
            Some(frame("7f3c9a524b1e", [0xa1, 0xb2, 0xc3, 0xd4]))
        );
    }

    #[test]
    fn status_bytes() {
        assert_eq!(Status::Active.to_bytes(), [0x01, 0x01]);
        assert_eq!(Status::Conflict.to_bytes(), [0x01, 0x02]);
        assert_eq!(Status::Replaced.to_bytes(), [0x01, 0x03]);
    }

    #[test]
    fn device_id_must_be_twelve_lowercase_hex() {
        assert_eq!(
            parse_device_id("7f3c9a524b1e").map(|id| to_hex(&id)),
            Some("7f3c9a524b1e".into())
        );
        for bad in [
            "7F3C9A524B1E",
            "7f3c9a524b1",
            "7f3c9a524b1e0",
            "7f3c9a524b1g",
            "+f3c9a524b1e",
            "",
        ] {
            assert_eq!(parse_device_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn status_values_round_trip_and_reject_others() {
        for status in [Status::Active, Status::Conflict, Status::Replaced] {
            assert_eq!(Status::from_bytes(&status.to_bytes()), Some(status));
        }
        for bad in [&[][..], &[1], &[1, 1, 0], &[2, 1], &[1, 0], &[1, 4]] {
            assert_eq!(Status::from_bytes(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn qr_payload_round_trip_and_rejections() {
        let id = parse_device_id("7f3c9a524b1e").unwrap();
        assert_eq!(qr_payload(id), r#"{"v":1,"id":"7f3c9a524b1e"}"#);
        assert_eq!(parse_qr_payload(&qr_payload(id)), Some(id));
        let extra = r#"{"id":"7f3c9a524b1e","v":1,"x":true}"#;
        assert_eq!(parse_qr_payload(extra), Some(id));
        for bad in [
            r#"{"v":2,"id":"7f3c9a524b1e"}"#,
            r#"{"v":"1","id":"7f3c9a524b1e"}"#,
            r#"{"v":1.5,"id":"7f3c9a524b1e"}"#,
            r#"{"v":1,"id":"7F3C9A524B1E"}"#,
            r#"{"v":1}"#,
            "7f3c9a524b1e",
        ] {
            assert_eq!(parse_qr_payload(bad), None, "{bad}");
        }
    }
}
