//! ETS 300 706 error-correcting codes used by teletext packets.

use super::tables_data::{HAMMING84, PARITY8, UNHAM84};

/// Encode the lower four bits of `value` as a Hamming 8/4 code word.
pub(crate) fn hamming84_encode(value: u8) -> u8 {
    HAMMING84[usize::from(value & 0x0f)]
}

/// Decode Hamming 8/4 to four data bits; uncorrectable reads as zero.
pub(crate) fn un_hamming84(value: u8) -> u8 {
    let r = UNHAM84[usize::from(value)];
    if r == 0xff { 0 } else { r & 0x0f }
}

/// Add the odd parity bit to a seven bit character.
pub(crate) fn odd_parity_encode(value: u8) -> u8 {
    let v = value & 0x7f;
    if PARITY8[usize::from(v)] == 1 {
        v
    } else {
        v | 0x80
    }
}

const DATA_BITS: [u32; 18] = [
    2, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 16, 17, 18, 19, 20, 21, 22,
];
const PROTECTION_BITS: [u32; 5] = [0, 1, 3, 7, 15];

/// Encode 18 bits into the 24-bit Hamming 24/18 code word.
pub(crate) fn hamming2418_encode(value: u32) -> u32 {
    let mut result = 0u32;
    for (i, bit) in DATA_BITS.iter().enumerate() {
        if (value >> i) & 1 != 0 {
            result |= 1 << bit;
        }
    }
    let mut syndrome = 0x1fu32;
    for i in 0..23u32 {
        if (result >> i) & 1 != 0 {
            syndrome ^= i + 1;
        }
    }
    for (i, bit) in PROTECTION_BITS.iter().enumerate() {
        if (syndrome >> i) & 1 != 0 {
            result |= 1 << bit;
        }
    }
    let ones = (0..24).map(|i| (result >> i) & 1).sum::<u32>();
    if ones % 2 == 0 {
        result |= 1 << 23;
    }
    result
}

/// Decode a 24-bit Hamming 24/18 code word; `None` on an uncorrectable
/// double error (C# returns `0xffffffff`).
pub(crate) fn un_hamming2418(value: u32) -> Option<u32> {
    let mut a = value;
    let mut test: i32 = 0;
    for i in 0..23u32 {
        test ^= (((a >> i) & 1) as i32) * (i as i32 + 33);
    }
    test ^= (((a >> 23) & 1) as i32) * 32;
    if test & 0x1f != 0x1f {
        if test & 0x20 == 0x20 {
            return None;
        }
        let shift = (30i32.wrapping_sub(test) as u32) & 31;
        a ^= 1 << shift;
    }
    let result = ((a & 0x0000_0004) >> 2)
        | ((a & 0x0000_0070) >> 3)
        | ((a & 0x0000_7f00) >> 4)
        | ((a & 0x007f_0000) >> 5);
    Some(result)
}
