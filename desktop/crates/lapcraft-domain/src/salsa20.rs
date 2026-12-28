#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
))]
pub fn apply_xor(key: &[u8; 32], nonce: &[u8; 8], input: &[u8]) -> Vec<u8> {
    lapcraft_blood::apply_xor(key, nonce, input)
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
mod native {
    const SIGMA: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

    pub fn apply_xor(key: &[u8; 32], nonce: &[u8; 8], input: &[u8]) -> Vec<u8> {
        if input.is_empty() {
            return Vec::new();
        }
        let key_words = read_key(key);
        let mut state = [
            SIGMA[0],
            key_words[0],
            key_words[1],
            key_words[2],
            key_words[3],
            SIGMA[1],
            u32::from_le_bytes(nonce[0..4].try_into().expect("nonce word")),
            u32::from_le_bytes(nonce[4..8].try_into().expect("nonce word")),
            0,
            0,
            SIGMA[2],
            key_words[4],
            key_words[5],
            key_words[6],
            key_words[7],
            SIGMA[3],
        ];
        let mut output = vec![0u8; input.len()];
        for (index, chunk) in input.chunks(64).enumerate() {
            state[8] = index as u32;
            state[9] = 0;
            let block = block_bytes(&state);
            for (offset, byte) in chunk.iter().enumerate() {
                output[index * 64 + offset] = block[offset] ^ byte;
            }
        }
        output
    }

    fn read_key(key: &[u8; 32]) -> [u32; 8] {
        let mut words = [0u32; 8];
        for (index, word) in words.iter_mut().enumerate() {
            let start = index * 4;
            *word =
                u32::from_le_bytes([key[start], key[start + 1], key[start + 2], key[start + 3]]);
        }
        words
    }

    fn block_bytes(state: &[u32; 16]) -> [u8; 64] {
        let mut working = *state;
        for _ in 0..10 {
            quarter_round(&mut working, 0, 4, 8, 12);
            quarter_round(&mut working, 5, 9, 13, 1);
            quarter_round(&mut working, 10, 14, 2, 6);
            quarter_round(&mut working, 15, 3, 7, 11);
            quarter_round(&mut working, 0, 1, 2, 3);
            quarter_round(&mut working, 5, 6, 7, 4);
            quarter_round(&mut working, 10, 11, 8, 9);
            quarter_round(&mut working, 15, 12, 13, 14);
        }
        let mut bytes = [0u8; 64];
        for (index, word) in working.iter().enumerate() {
            bytes[index * 4..index * 4 + 4]
                .copy_from_slice(&word.wrapping_add(state[index]).to_le_bytes());
        }
        bytes
    }

    fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
        state[b] ^= state[a].wrapping_add(state[d]).rotate_left(7);
        state[c] ^= state[b].wrapping_add(state[a]).rotate_left(9);
        state[d] ^= state[c].wrapping_add(state[b]).rotate_left(13);
        state[a] ^= state[d].wrapping_add(state[c]).rotate_left(18);
    }
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
pub use native::apply_xor;
