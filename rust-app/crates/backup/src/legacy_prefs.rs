//! Decoder for the legacy `settings.preferences_pb` backup entry
//! (format version 1 backups), ported from the original's hand-written
//! protobuf reader `LegacyPreferencesProto.kt` (DataStore Preferences
//! proto). All structural checks and error conditions of the original are
//! preserved, including exact-offset checks and the 10-byte varint limit.
//!
//! Wire format (as implemented by the original):
//! * Top level: repeated entries, each tag field 1 / wire type 2
//!   (length-delimited). Inside an entry: field 1 = key (string),
//!   field 2 = value (length-delimited message), other fields skipped.
//! * Value message fields: 1 = boolean (varint != 0), 2 = float (fixed32),
//!   3 = int (varint), 4 = long (varint), 5 = string, 6 = string set,
//!   7 = double (fixed64), 8 = bytes; unknown fields are skipped and the
//!   previously read value is kept.

use std::error::Error;
use std::fmt;

/// A decoded legacy preference value.
#[derive(Debug, Clone, PartialEq)]
pub enum LegacyValue {
    Boolean(bool),
    Float(f32),
    Int(i32),
    Long(i64),
    String(String),
    /// Insertion-ordered, deduplicated (Kotlin `linkedSetOf`).
    StringSet(Vec<String>),
    Double(f64),
    Bytes(Vec<u8>),
}

/// Decoding failure; messages mirror the original's check() texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyPrefsError(pub String);

impl fmt::Display for LegacyPrefsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Error for LegacyPrefsError {}

fn err(message: &str) -> LegacyPrefsError {
    LegacyPrefsError(message.to_string())
}

/// Decodes a `settings.preferences_pb` payload into key/value pairs in
/// file order (Kotlin `linkedMapOf`).
pub fn decode_legacy_preferences(
    bytes: &[u8],
) -> Result<Vec<(String, LegacyValue)>, LegacyPrefsError> {
    Decoder { bytes, offset: 0 }.read_entries()
}

struct Decoder<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Decoder<'a> {
    fn read_entries(&mut self) -> Result<Vec<(String, LegacyValue)>, LegacyPrefsError> {
        let mut result: Vec<(String, LegacyValue)> = Vec::new();
        while self.offset < self.bytes.len() {
            let tag = self.varint()?;
            // field number 1, wire type 2 (length-delimited)
            if (tag >> 3) != 1 || (tag & 7) != 2 {
                return Err(err("Invalid legacy preferences backup"));
            }
            let size = self.length()?;
            let end = self.offset + size;
            let mut key: Option<String> = None;
            let mut value: Option<LegacyValue> = None;
            while self.offset < end {
                let field = self.varint()?;
                match field >> 3 {
                    1 => key = Some(self.string()?),
                    2 => value = Some(self.read_value(end)?),
                    _ => self.skip((field & 7) as u8)?,
                }
            }
            if self.offset != end {
                return Err(err("Invalid legacy preferences backup"));
            }
            let (Some(key), Some(value)) = (key, value) else {
                return Err(err("Invalid legacy preferences entry"));
            };
            if result.iter().any(|(k, _)| k == &key) {
                return Err(err("Invalid legacy preferences entry"));
            }
            result.push((key, value));
        }
        Ok(result)
    }

    fn read_value(&mut self, end: usize) -> Result<LegacyValue, LegacyPrefsError> {
        let size = self.length()?;
        let value_end = self.offset + size;
        if value_end > end {
            return Err(err("Invalid legacy preferences value"));
        }
        let mut value: Option<LegacyValue> = None;
        while self.offset < value_end {
            let field = self.varint()?;
            value = match field >> 3 {
                1 => Some(LegacyValue::Boolean(self.varint()? != 0)),
                2 => Some(LegacyValue::Float(f32::from_bits(self.fixed32()?))),
                3 => Some(LegacyValue::Int(self.varint()? as i32)),
                4 => Some(LegacyValue::Long(self.varint()?)),
                5 => Some(LegacyValue::String(self.string()?)),
                6 => Some(LegacyValue::StringSet(self.read_string_set(value_end)?)),
                7 => Some(LegacyValue::Double(f64::from_bits(self.fixed64()?))),
                8 => Some(LegacyValue::Bytes(self.byte_array()?)),
                _ => {
                    self.skip((field & 7) as u8)?;
                    value
                }
            };
        }
        if self.offset != value_end || value_end > end {
            return Err(err("Invalid legacy preferences value"));
        }
        value.ok_or_else(|| err("Invalid legacy preferences entry"))
    }

    fn read_string_set(&mut self, end: usize) -> Result<Vec<String>, LegacyPrefsError> {
        let size = self.length()?;
        let set_end = self.offset + size;
        if set_end > end {
            return Err(err("Invalid legacy preferences set"));
        }
        let mut values: Vec<String> = Vec::new();
        while self.offset < set_end {
            let field = self.varint()?;
            if (field >> 3) == 1 {
                let s = self.string()?;
                if !values.contains(&s) {
                    values.push(s);
                }
            } else {
                self.skip((field & 7) as u8)?;
            }
        }
        if self.offset != set_end || set_end > end {
            return Err(err("Invalid legacy preferences set"));
        }
        Ok(values)
    }

    fn string(&mut self) -> Result<String, LegacyPrefsError> {
        let size = self.length()?;
        let end = self.offset + size;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| err("Truncated legacy preferences backup"))?;
        let s = String::from_utf8(slice.to_vec())
            .map_err(|_| err("Invalid legacy preferences string"))?;
        self.offset = end;
        Ok(s)
    }

    fn byte_array(&mut self) -> Result<Vec<u8>, LegacyPrefsError> {
        let size = self.length()?;
        let end = self.offset + size;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| err("Truncated legacy preferences backup"))?;
        self.offset = end;
        Ok(slice.to_vec())
    }

    fn length(&mut self) -> Result<usize, LegacyPrefsError> {
        let value = self.varint()?;
        if value < 0 || value as usize > self.bytes.len() - self.offset {
            return Err(err("Invalid legacy preferences length"));
        }
        Ok(value as usize)
    }

    fn varint(&mut self) -> Result<i64, LegacyPrefsError> {
        let mut result: u64 = 0;
        for index in 0..10 {
            if self.offset >= self.bytes.len() {
                return Err(err("Truncated legacy preferences backup"));
            }
            let byte = self.bytes[self.offset] as u64;
            self.offset += 1;
            if index == 9 && (byte & 0xfe) != 0 {
                return Err(err("Invalid legacy preferences varint"));
            }
            result |= (byte & 0x7f) << (index * 7);
            if (byte & 0x80) == 0 {
                return Ok(result as i64);
            }
        }
        Err(err("Invalid legacy preferences varint"))
    }

    fn fixed32(&mut self) -> Result<u32, LegacyPrefsError> {
        if self.offset + 4 > self.bytes.len() {
            return Err(err("Truncated legacy preferences backup"));
        }
        let mut value: u32 = 0;
        for shift in 0..4 {
            value |= (self.bytes[self.offset] as u32) << (shift * 8);
            self.offset += 1;
        }
        Ok(value)
    }

    fn fixed64(&mut self) -> Result<u64, LegacyPrefsError> {
        if self.offset + 8 > self.bytes.len() {
            return Err(err("Truncated legacy preferences backup"));
        }
        let mut value: u64 = 0;
        for shift in 0..8 {
            value |= (self.bytes[self.offset] as u64) << (shift * 8);
            self.offset += 1;
        }
        Ok(value)
    }

    fn skip(&mut self, wire: u8) -> Result<(), LegacyPrefsError> {
        match wire {
            0 => {
                self.varint()?;
            }
            1 => self.offset += 8,
            2 => {
                let size = self.length()?;
                self.offset += size;
            }
            5 => self.offset += 4,
            _ => return Err(err("Invalid legacy preferences field")),
        }
        if self.offset > self.bytes.len() {
            return Err(err("Truncated legacy preferences backup"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- protobuf encoding helpers for building fixtures ---

    fn varint_bytes(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
        out
    }

    fn tag(field: u64, wire: u64) -> Vec<u8> {
        varint_bytes((field << 3) | wire)
    }

    fn len_delimited(field: u64, payload: &[u8]) -> Vec<u8> {
        let mut out = tag(field, 2);
        out.extend(varint_bytes(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    fn string_field(field: u64, value: &str) -> Vec<u8> {
        len_delimited(field, value.as_bytes())
    }

    fn varint_field(field: u64, value: u64) -> Vec<u8> {
        let mut out = tag(field, 0);
        out.extend(varint_bytes(value));
        out
    }

    fn fixed32_field(field: u64, bits: u32) -> Vec<u8> {
        let mut out = tag(field, 5);
        out.extend_from_slice(&bits.to_le_bytes());
        out
    }

    fn fixed64_field(field: u64, bits: u64) -> Vec<u8> {
        let mut out = tag(field, 1);
        out.extend_from_slice(&bits.to_le_bytes());
        out
    }

    fn entry(key: &str, value_payload: &[u8]) -> Vec<u8> {
        let mut inner = string_field(1, key);
        inner.extend(len_delimited(2, value_payload));
        len_delimited(1, &inner)
    }

    #[test]
    fn decodes_all_value_types() {
        let mut bytes = Vec::new();
        bytes.extend(entry("b", &varint_field(1, 1)));
        bytes.extend(entry("f", &fixed32_field(2, 1.5f32.to_bits())));
        bytes.extend(entry("i", &varint_field(3, 42)));
        bytes.extend(entry("l", &varint_field(4, 1_735_689_600_000)));
        bytes.extend(entry("s", &string_field(5, "Hallo ÄÜÖ")));
        let mut set_payload = string_field(1, "a");
        set_payload.extend(string_field(1, "b"));
        set_payload.extend(string_field(1, "a")); // duplicate deduped
        bytes.extend(entry("set", &len_delimited(6, &set_payload)));
        bytes.extend(entry("d", &fixed64_field(7, 2.5f64.to_bits())));
        bytes.extend(entry("bytes", &len_delimited(8, &[0xde, 0xad])));

        let decoded = decode_legacy_preferences(&bytes).expect("decode");
        assert_eq!(decoded.len(), 8);
        assert_eq!(decoded[0], ("b".to_string(), LegacyValue::Boolean(true)));
        assert_eq!(decoded[1], ("f".to_string(), LegacyValue::Float(1.5)));
        assert_eq!(decoded[2], ("i".to_string(), LegacyValue::Int(42)));
        assert_eq!(
            decoded[3],
            ("l".to_string(), LegacyValue::Long(1_735_689_600_000))
        );
        assert_eq!(
            decoded[4],
            (
                "s".to_string(),
                LegacyValue::String("Hallo ÄÜÖ".to_string())
            )
        );
        assert_eq!(
            decoded[5],
            (
                "set".to_string(),
                LegacyValue::StringSet(vec!["a".to_string(), "b".to_string()])
            )
        );
        assert_eq!(decoded[6], ("d".to_string(), LegacyValue::Double(2.5)));
        assert_eq!(
            decoded[7],
            ("bytes".to_string(), LegacyValue::Bytes(vec![0xde, 0xad]))
        );
    }

    #[test]
    fn boolean_false_and_negative_long() {
        let mut bytes = Vec::new();
        bytes.extend(entry("b", &varint_field(1, 0)));
        // -1 as two's complement 64-bit varint (10 bytes)
        bytes.extend(entry("l", &varint_field(4, u64::MAX)));
        let decoded = decode_legacy_preferences(&bytes).expect("decode");
        assert_eq!(decoded[0].1, LegacyValue::Boolean(false));
        assert_eq!(decoded[1].1, LegacyValue::Long(-1));
    }

    #[test]
    fn unknown_fields_are_skipped_and_value_kept() {
        let mut value_payload = varint_field(3, 7);
        value_payload.extend(varint_field(99, 123)); // unknown field after value
        let mut bytes = entry("k", &value_payload);
        // unknown top-level entry field inside the entry
        let mut inner = string_field(1, "k2");
        inner.extend(len_delimited(2, &varint_field(4, 5)));
        inner.extend(varint_field(77, 1)); // unknown entry field
        bytes.extend(len_delimited(1, &inner));
        let decoded = decode_legacy_preferences(&bytes).expect("decode");
        assert_eq!(decoded[0], ("k".to_string(), LegacyValue::Int(7)));
        assert_eq!(decoded[1], ("k2".to_string(), LegacyValue::Long(5)));
    }

    #[test]
    fn rejects_duplicate_keys() {
        let mut bytes = entry("k", &varint_field(3, 1));
        bytes.extend(entry("k", &varint_field(3, 2)));
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn rejects_entry_without_key_or_value() {
        // entry with only a key
        let inner = string_field(1, "k");
        let bytes = len_delimited(1, &inner);
        assert!(decode_legacy_preferences(&bytes).is_err());
        // entry with only a value
        let inner = len_delimited(2, &varint_field(3, 1));
        let bytes = len_delimited(1, &inner);
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn rejects_wrong_top_level_tag() {
        // field 2 instead of field 1 at top level
        let bytes = len_delimited(2, b"x");
        assert!(decode_legacy_preferences(&bytes).is_err());
        // wire type 0 instead of 2
        let bytes = varint_field(1, 5);
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn rejects_truncated_varint() {
        let bytes = vec![0x80]; // continuation bit set, then EOF
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn rejects_oversized_tenth_varint_byte() {
        // 9 continuation bytes then a 10th byte with payload bits set
        let mut bytes = vec![0x80u8; 9];
        bytes.push(0x02);
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn rejects_invalid_utf8_string() {
        let mut value_payload = tag(5, 2);
        value_payload.extend(varint_bytes(2));
        value_payload.extend_from_slice(&[0xff, 0xfe]);
        let bytes = entry("k", &value_payload);
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn rejects_truncated_payload() {
        let mut bytes = entry("k", &varint_field(3, 1));
        bytes.truncate(bytes.len() - 2);
        assert!(decode_legacy_preferences(&bytes).is_err());
    }

    #[test]
    fn empty_input_decodes_to_empty_map() {
        let decoded = decode_legacy_preferences(&[]).expect("decode");
        assert!(decoded.is_empty());
    }
}
