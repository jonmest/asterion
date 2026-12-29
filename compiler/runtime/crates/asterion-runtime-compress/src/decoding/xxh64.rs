//! XXH64, the check at the end of a frame of zstd (RFC 8878, 3.1.1). `ruzstd` calculates it only with
//! another package, so it is here.

use std::mem;

const PRIMES: [u64; 5] = [
    0x9e37_79b1_85eb_ca87,
    0xc2b2_ae3d_27d4_eb4f,
    0x1656_67b1_9e37_79f9,
    0x85eb_ca77_c2b2_ae63,
    0x27d4_eb2f_1656_67c5,
];

/// The digest of bytes that come in parts, with the seed zero.
#[derive(Debug, Clone)]
pub(super) struct Xxh64 {
    lanes: [u64; 4],
    /// Bytes that are fewer than the 32 that go into the lanes at once.
    rest: Vec<u8>,
    length: u64,
}

impl Xxh64 {
    /// The digest of no bytes.
    pub(super) fn new() -> Self {
        let [first, second, ..] = PRIMES;
        Self {
            lanes: [
                first.wrapping_add(second),
                second,
                0,
                0u64.wrapping_sub(first),
            ],
            rest: Vec::with_capacity(32),
            length: 0,
        }
    }

    /// Adds the next bytes.
    pub(super) fn update(&mut self, bytes: &[u8]) {
        self.length = self
            .length
            .wrapping_add(u64::try_from(bytes.len()).unwrap_or(0));
        let missing = (32 - self.rest.len()).min(bytes.len());
        let (first, bytes) = if self.rest.is_empty() {
            (&[][..], bytes)
        } else {
            bytes.split_at(missing)
        };
        self.rest.extend_from_slice(first);
        if self.rest.len() == 32 {
            let rest = mem::take(&mut self.rest);
            self.stripes(&rest);
        }
        let whole = bytes.len() - bytes.len() % 32;
        let (stripes, left) = bytes.split_at(whole);
        self.stripes(stripes);
        self.rest.extend_from_slice(left);
    }

    /// Mixes stripes of 32 bytes into the lanes.
    fn stripes(&mut self, bytes: &[u8]) {
        for stripe in bytes.chunks_exact(32) {
            for (lane, word) in self.lanes.iter_mut().zip(stripe.chunks_exact(8)) {
                *lane = round(*lane, eight(word));
            }
        }
    }

    /// The digest of all bytes so far.
    pub(super) fn finish(&self) -> u64 {
        let [first, second, third, fourth, fifth] = PRIMES;
        let mut hash = if self.length < 32 {
            fifth
        } else {
            let turns = [1, 7, 12, 18];
            let mixed = self.lanes.iter().zip(turns);
            let mixed = mixed.fold(0u64, |sum, (lane, turn)| {
                sum.wrapping_add(lane.rotate_left(turn))
            });
            self.lanes.iter().fold(mixed, |hash, lane| {
                let hash = hash ^ round(0, *lane);
                hash.wrapping_mul(first).wrapping_add(fourth)
            })
        };
        hash = hash.wrapping_add(self.length);
        let mut words = self.rest.chunks_exact(8);
        for word in &mut words {
            hash ^= round(0, eight(word));
            hash = hash
                .rotate_left(27)
                .wrapping_mul(first)
                .wrapping_add(fourth);
        }
        let mut halves = words.remainder().chunks_exact(4);
        for half in &mut halves {
            hash ^= eight(half).wrapping_mul(first);
            hash = hash
                .rotate_left(23)
                .wrapping_mul(second)
                .wrapping_add(third);
        }
        for byte in halves.remainder() {
            hash ^= u64::from(*byte).wrapping_mul(fifth);
            hash = hash.rotate_left(11).wrapping_mul(first);
        }
        hash = (hash ^ (hash >> 33)).wrapping_mul(second);
        hash = (hash ^ (hash >> 29)).wrapping_mul(third);
        hash ^ (hash >> 32)
    }
}

fn round(lane: u64, word: u64) -> u64 {
    let [first, second, ..] = PRIMES;
    lane.wrapping_add(word.wrapping_mul(second))
        .rotate_left(31)
        .wrapping_mul(first)
}

/// Up to eight bytes as a number, the smallest one first.
fn eight(bytes: &[u8]) -> u64 {
    let bytes = bytes.iter().rev();
    bytes.fold(0, |word, byte| word << 8 | u64::from(*byte))
}

#[cfg(test)]
mod tests {
    use super::Xxh64;

    /// The right half of each digest is what `zstd --check` 1.5.7 writes for the same bytes.
    // [PRG-73]
    #[test]
    fn the_digest_is_that_of_zstd_and_does_not_depend_on_the_parts() {
        let bytes: Vec<u8> = (0..=255).cycle().take(1000).collect();
        for (count, right) in [
            (0, 0x51d8_e999),
            (1, 0xdb05_2768),
            (31, 0x9b4d_8ee1),
            (32, 0x16ff_32b4),
            (1000, 0x0eba_4078),
        ] {
            let bytes = bytes.get(..count).unwrap();
            for size in [1, 7, 31, 32, 33, 1000] {
                let mut digest = Xxh64::new();
                for part in bytes.chunks(size) {
                    digest.update(part);
                }
                let given = digest.finish() & 0xffff_ffff;
                assert_eq!(given, right, "{count} bytes by {size}");
            }
        }
    }
}
