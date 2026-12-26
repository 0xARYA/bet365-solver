use std::fmt::{Display, Write};

/// Appends fields in the script's wire format: key length, key, little-endian value length,
/// value.
pub struct Record<'b>(pub &'b mut Vec<u8>);

impl Record<'_> {
    /// Writes the value in place, and its length once it is known.
    pub fn nested(&mut self, key: &str, write: impl FnOnce(&mut Vec<u8>)) {
        self.0.push(key.len() as u8);
        self.0.extend_from_slice(key.as_bytes());
        self.0.extend_from_slice(&[0; 2]);

        let start = self.0.len();
        write(self.0);
        let length = (self.0.len() - start) as u16;
        self.0[start - 2..start].copy_from_slice(&length.to_le_bytes());
    }

    pub fn bytes(&mut self, key: &str, value: &[u8]) {
        self.nested(key, |bytes| bytes.extend_from_slice(value));
    }

    pub fn text(&mut self, key: &str, value: &str) {
        self.nested(key, |bytes| push_text(bytes, value));
    }

    /// Text put together from pieces.
    pub fn display(&mut self, key: &str, value: impl Display) {
        self.nested(key, |bytes| {
            write!(Latin1(bytes), "{value}").expect("writing to a vector");
        });
    }

    pub fn optional_text(&mut self, key: &str, value: Option<&str>) {
        if let Some(value) = value {
            self.text(key, value);
        }
    }

    /// Written only when there is something to say.
    pub fn non_empty_text(&mut self, key: &str, value: Option<&str>) {
        self.optional_text(key, value.filter(|value| !value.is_empty()));
    }

    /// Stored in 1, 2, 4 or 8 bytes by magnitude; negative numbers keep only the low byte.
    pub fn integer(&mut self, key: &str, value: i64) {
        let width = match value {
            ..=0xff => 1,
            0x100..=0xffff => 2,
            0x1_0000..=0x7fff_ffff => 4,
            _ => 8,
        };
        self.bytes(key, &value.to_le_bytes()[..width]);
    }
}

struct Latin1<'b>(&'b mut Vec<u8>);

impl Write for Latin1<'_> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        push_text(self.0, text);
        Ok(())
    }
}

pub fn push_text(bytes: &mut Vec<u8>, text: &str) {
    if text.is_ascii() {
        bytes.extend_from_slice(text.as_bytes());
    } else {
        bytes.extend(latin1(text));
    }
}

/// One byte per UTF-16 unit, as the script encrypts it: units past 255 become zero.
pub fn latin1(text: &str) -> impl Iterator<Item = u8> {
    text.encode_utf16()
        .map(|unit| u8::try_from(unit).unwrap_or(0))
}
