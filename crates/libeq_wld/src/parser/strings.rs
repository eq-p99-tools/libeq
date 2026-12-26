use std::collections::BTreeMap;

use super::{WResult, padded};
use encoding_rs::WINDOWS_1252;
use nom::number::complete::le_i32;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringReference(pub i32);

impl StringReference {
    pub fn new(idx: i32) -> Self {
        Self(idx)
    }
    pub fn parse(input: &[u8]) -> WResult<'_, Self> {
        let (remaining, idx) = le_i32(input)?;
        Ok((remaining, Self::new(idx)))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_le_bytes().to_vec()
    }
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, PartialEq)]
pub struct StringHash(BTreeMap<usize, String>);

const XOR_KEY: [u8; 8] = [0x95, 0x3a, 0xc5, 0x2a, 0x95, 0x7a, 0x95, 0x6a];

/// Applies the key to stored text, or takes it off again.
fn apply_key(data: &[u8]) -> Vec<u8> {
    data.iter()
        .zip(XOR_KEY.iter().cycle())
        .map(|(byte, key)| byte ^ key)
        .collect()
}

fn decode_text(data: &[u8]) -> String {
    let (text, _) = WINDOWS_1252.decode_without_bom_handling(data);
    text.into_owned()
}

pub fn decode_string(encoded_data: &[u8]) -> String {
    decode_text(&apply_key(encoded_data))
}

pub fn encode_string(decoded_data: &str) -> Vec<u8> {
    let (windows_string, _, _) = WINDOWS_1252.encode(decoded_data);
    apply_key(&windows_string)
}

/// The text of a field that has a size of its own, without the zeros after it.
pub fn decode_field(encoded_data: &[u8]) -> String {
    let mut text = decode_string(encoded_data);
    text.truncate(text.trim_end_matches('\0').len());
    text
}

/// Text for a field of `size` bytes. Zeros fill what it leaves free, and what
/// doesn't fit is cut off.
pub fn encode_field(text: &str, size: usize) -> Vec<u8> {
    let mut field = encode_string(&format!("{text:\0<size$}"));
    field.truncate(size);
    field
}

impl StringHash {
    /// Reads a file's string table. Each string is kept under the byte of the
    /// table it starts at, because that is what a [StringReference] counts.
    /// As decoded text it can be longer: one stored byte outside ASCII takes
    /// two or three in a [String].
    pub fn new(encoded_data: &[u8]) -> StringHash {
        Self::read(encoded_data).0
    }

    /// Return the table and the stored bytes after its last terminated name.
    pub(super) fn read(encoded_data: &[u8]) -> (Self, &[u8]) {
        let table = apply_key(encoded_data);
        let mut strings = BTreeMap::new();
        let mut offset = 0;
        for string in table.split_inclusive(|byte| *byte == 0) {
            // What no zero byte ends is padding.
            let Some((0, text)) = string.split_last() else {
                break;
            };
            strings.insert(offset, decode_text(text));
            offset += string.len();
        }
        (StringHash(strings), &encoded_data[offset..])
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        padded(self.encoded())
    }

    pub(super) fn encoded(&self) -> Vec<u8> {
        let decoded_string: String = self.0.values().cloned().map(|s| s + "\0").collect();
        encode_string(&decoded_string)
    }

    pub fn get(&self, string_reference: StringReference) -> Option<&str> {
        self.0
            .get(&(string_reference.0.unsigned_abs() as usize))
            .map(|s| s.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_data() -> Vec<u8> {
        // Build a small string table: "" at offset 0, "FOO" at offset 1, "BAR" at offset 5
        let decoded = "\0FOO\0BAR\0";
        let mut encoded = encode_string(decoded);
        // Pad to 4-byte alignment
        let size = encoded.len();
        if !size.is_multiple_of(4) {
            encoded.resize(size + (4 - size % 4), 0);
        }
        encoded
    }

    #[test]
    fn it_parses() {
        let data = fixture_data();
        let string_hash = StringHash::new(&data);
        assert_eq!(string_hash.get(StringReference::new(0)), Some(""));
        assert_eq!(string_hash.get(StringReference::new(1)), Some("FOO"));
        assert_eq!(string_hash.get(StringReference::new(5)), Some("BAR"));
        assert_eq!(string_hash.get(StringReference::new(99)), None);
    }

    #[test]
    fn it_serializes() {
        let data = fixture_data();
        let string_hash = StringHash::new(&data);
        let serialized = string_hash.to_bytes();
        assert_eq!(data, serialized);
    }

    #[test]
    fn it_finds_a_name_that_follows_one_outside_ascii() {
        // The accented letter is one byte of the file: the name after it
        // starts at byte 6.
        let data = encode_string("\0CAF\u{c9}\0BAR\0");
        let string_hash = StringHash::new(&data);

        assert_eq!(string_hash.get(StringReference::new(-1)), Some("CAF\u{c9}"));
        assert_eq!(string_hash.get(StringReference::new(-6)), Some("BAR"));
        assert_eq!(string_hash.to_bytes()[..data.len()], data);
    }

    #[test]
    fn it_keeps_every_byte_a_string_can_hold() {
        // A string of each byte but zero, so the string of `byte` starts at
        // 2 * byte - 1, then one of the bytes that mark UTF-16 text elsewhere.
        let mut table = vec![0];
        table.extend((1..=u8::MAX).flat_map(|byte| [byte, 0]));
        table.extend([0xff, 0xfe, b'A', 0]);
        let data = apply_key(&table);
        let string_hash = StringHash::new(&data);

        for byte in 1..=u8::MAX {
            let reference = StringReference::new(1 - 2 * i32::from(byte));
            let string = string_hash.get(reference).unwrap();
            assert_eq!(string.chars().count(), 1, "byte {byte:#x}");
        }
        assert_eq!(
            string_hash.get(StringReference::new(-511)),
            Some("\u{ff}\u{fe}A")
        );
        assert_eq!(string_hash.to_bytes()[..data.len()], data);
    }
}
