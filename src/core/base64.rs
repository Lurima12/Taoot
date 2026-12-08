// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal standard base64 decoder.
//!
//! The SMS plugin forwards MMS/RCS thumbnails as base64 JPEG strings in its
//! JSON. Pulling in a crate for one four-byte alphabet is not worth the
//! dependency, so this decoder handles the padded, standard alphabet the
//! plugin sends and ignores whitespace.

/// Decode a standard base64 string. Returns `None` when the input contains a
/// character outside the alphabet or padding.
pub fn decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;

    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a') + 26,
            b'0'..=b'9' => u32::from(byte - b'0') + 52,
            b'+' => 62,
            b'/' => 63,
            // Padding and line breaks add no bits.
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decodes_padded_input() {
        assert_eq!(decode("aGVsbG8=").as_deref(), Some(b"hello".as_slice()));
        assert_eq!(decode("aGVsbG8h").as_deref(), Some(b"hello!".as_slice()));
        assert_eq!(decode("").as_deref(), Some(b"".as_slice()));
    }

    #[test]
    fn ignores_line_breaks() {
        assert_eq!(
            decode("aGVs\nbG8=\r\n").as_deref(),
            Some(b"hello".as_slice())
        );
    }

    #[test]
    fn rejects_foreign_characters() {
        assert_eq!(decode("aGV$bG8="), None);
        assert_eq!(decode("-----"), None);
    }
}
