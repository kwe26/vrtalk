//! ChaCha20 (RFC 8439), shared by the build script, which seals the trial key, and the app, which
//! opens it. Running it twice gives the original back.

pub fn chacha20(key: &[u8; 32], nonce: &[u8; 12], first_block: u32, data: &mut [u8]) {
    let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    for (i, chunk) in data.chunks_mut(64).enumerate() {
        let mut start = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        for (slot, bytes) in start[4..12].iter_mut().zip(key.chunks(4)) {
            *slot = word(bytes);
        }
        start[12] = first_block.wrapping_add(i as u32);
        for (slot, bytes) in start[13..].iter_mut().zip(nonce.chunks(4)) {
            *slot = word(bytes);
        }
        let mut s = start;
        for _ in 0..10 {
            for [a, b, c, d] in [
                [0, 4, 8, 12], [1, 5, 9, 13], [2, 6, 10, 14], [3, 7, 11, 15],
                [0, 5, 10, 15], [1, 6, 11, 12], [2, 7, 8, 13], [3, 4, 9, 14],
            ] {
                for (turn_d, turn_b) in [(16, 12), (8, 7)] {
                    s[a] = s[a].wrapping_add(s[b]);
                    s[d] = (s[d] ^ s[a]).rotate_left(turn_d);
                    s[c] = s[c].wrapping_add(s[d]);
                    s[b] = (s[b] ^ s[c]).rotate_left(turn_b);
                }
            }
        }
        let stream = s.iter().zip(start).flat_map(|(a, b)| a.wrapping_add(b).to_le_bytes());
        chunk.iter_mut().zip(stream).for_each(|(byte, k)| *byte ^= k);
    }
}
