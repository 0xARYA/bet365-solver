use std::fmt::Write;

use aes::Aes128;
use ctr::Ctr128BE;
use ctr::cipher::{KeyIvInit, StreamCipher};

use super::hashes::Fnv1a;

/// Four hashes of the time and the page's seed. The script calls this its key, but uses it
/// as the counter block and sends it in the clear.
pub fn initial_counter(now_ms: u64, seed: u32) -> [u8; 16] {
    let mut time = Fnv1a::new();
    write!(time, "0{now_ms}").expect("hashing text");

    let mut counter = [0; 16];
    for (index, word) in counter.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let mut hash = time;
        write!(hash, "{index}{seed}").expect("hashing text");
        word.copy_from_slice(&(hash.0 as i32).unsigned_abs().to_be_bytes());
    }
    counter
}

pub fn apply(key: &[u8; 16], counter: &[u8; 16], data: &mut [u8]) {
    Ctr128BE::<Aes128>::new(&(*key).into(), &(*counter).into()).apply_keystream(data);
}
