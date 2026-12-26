use std::fmt::{self, Write};

use sha2::{Digest, Sha256};

use super::record::latin1;

/// FNV-1a. Text can be written to it in pieces.
#[derive(Clone, Copy)]
pub struct Fnv1a(pub u32);

impl Fnv1a {
    pub fn new() -> Self {
        Self(0x811c_9dc5)
    }

    pub fn of(text: &str) -> u32 {
        let mut hash = Self::new();
        hash.text(text);
        hash.0
    }

    pub fn text(&mut self, text: &str) {
        self.0 = latin1(text).fold(self.0, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
    }
}

impl Write for Fnv1a {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.text(text);
        Ok(())
    }
}

pub fn sha256_hex(text: &str) -> String {
    let bytes: Vec<u8> = latin1(text).collect();
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The script's own hash, used to seal the fields that describe the session. Text can be
/// written to it in pieces.
pub struct Mix<'t> {
    pub table: &'t [u32; 64],
    pub state: u32,
}

impl Write for Mix<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.state = latin1(text).fold(self.state, |state, byte| {
            mix_byte(self.table, state ^ u32::from(byte))
        });
        Ok(())
    }
}

fn mix_byte(table: &[u32; 64], mut value: u32) -> u32 {
    for (round, constant) in table.iter().take(4).enumerate() {
        value = mix_round(table, value.rotate_left(1) ^ constant, round);
    }
    value
}

fn mix_round(table: &[u32; 64], mut value: u32, offset: usize) -> u32 {
    for constant in &table[offset..offset + 8] {
        let mixed = value ^ constant;
        let low = (value & 0xffff).wrapping_mul(mixed & 0xffff) & 0xffff;
        let high = (value >> 16).wrapping_mul(mixed >> 16) & 0xffff;

        value = value.wrapping_add(low << 16).wrapping_add(high);
        value ^= value >> ((value & 15) + 1);
    }
    value
}
