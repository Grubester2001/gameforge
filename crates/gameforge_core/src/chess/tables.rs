//! Attack tables and hash keys, all computed at compile time by `const` code (so they cost
//! nothing at startup and live in the program's read-only data).

/// Squares a piece reaches in one step by each `(file, rank)` offset from `square`.
const fn step_attacks(square: usize, offsets: &[(i32, i32)]) -> u64 {
    // Squares are below 64, so these casts are exact.
    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
    let (file, rank) = ((square % 8) as i32, (square / 8) as i32);
    let mut mask = 0;
    let mut index = 0;
    while index < offsets.len() {
        let (to_file, to_rank) = (file + offsets[index].0, rank + offsets[index].1);
        if to_file >= 0 && to_file < 8 && to_rank >= 0 && to_rank < 8 {
            #[allow(clippy::cast_sign_loss)] // checked non-negative above
            let to = (to_rank * 8 + to_file) as u32;
            mask |= 1u64 << to;
        }
        index += 1;
    }
    mask
}

/// One table entry per square, from `offsets`.
const fn step_table(offsets: &[(i32, i32)]) -> [u64; 64] {
    let mut table = [0; 64];
    let mut square = 0;
    while square < 64 {
        table[square] = step_attacks(square, offsets);
        square += 1;
    }
    table
}

/// Squares a knight attacks from each square.
pub const KNIGHT_ATTACKS: [u64; 64] = step_table(&[
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
]);

/// Squares a king attacks from each square.
pub const KING_ATTACKS: [u64; 64] = step_table(&[
    (0, 1),
    (1, 1),
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
]);

/// Squares a pawn of each color attacks from each square.
pub const PAWN_ATTACKS: [[u64; 64]; 2] = [
    step_table(&[(-1, 1), (1, 1)]),
    step_table(&[(-1, -1), (1, -1)]),
];

/// The eight sliding directions as `(file, rank)` steps. The first four increase the
/// square number (the nearest blocker is the lowest set bit), the last four decrease it.
const DIRECTIONS: [(i32, i32); 8] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, -1),
    (-1, 0),
    (1, -1),
    (-1, -1),
];

/// Every square from each square to the board's edge in each direction.
const RAYS: [[u64; 64]; 8] = {
    let mut rays = [[0u64; 64]; 8];
    let mut direction = 0;
    while direction < 8 {
        let (file_step, rank_step) = DIRECTIONS[direction];
        let mut square = 0;
        while square < 64 {
            #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)] // below 64
            let (mut file, mut rank) = ((square % 8) as i32, (square / 8) as i32);
            let mut mask = 0u64;
            loop {
                file += file_step;
                rank += rank_step;
                if file < 0 || file >= 8 || rank < 0 || rank >= 8 {
                    break;
                }
                #[allow(clippy::cast_sign_loss)] // checked non-negative above
                let to = (rank * 8 + file) as u32;
                mask |= 1u64 << to;
            }
            rays[direction][square] = mask;
            square += 1;
        }
        direction += 1;
    }
    rays
};

/// Squares a slider reaches from `square` in `direction`, up to and including the first
/// occupied square.
fn ray_attacks(direction: usize, square: usize, occupied: u64) -> u64 {
    let ray = RAYS[direction][square];
    let blockers = ray & occupied;
    if blockers == 0 {
        return ray;
    }
    let nearest = if direction < 4 {
        blockers.trailing_zeros()
    } else {
        blockers.ilog2()
    };
    ray ^ RAYS[direction][nearest as usize]
}

/// Squares a bishop on `square` attacks with `occupied` squares blocking.
pub fn bishop_attacks(square: usize, occupied: u64) -> u64 {
    [2, 3, 6, 7].into_iter().fold(0, |mask, direction| {
        mask | ray_attacks(direction, square, occupied)
    })
}

/// Squares a rook on `square` attacks with `occupied` squares blocking.
pub fn rook_attacks(square: usize, occupied: u64) -> u64 {
    [0, 1, 4, 5].into_iter().fold(0, |mask, direction| {
        mask | ray_attacks(direction, square, occupied)
    })
}

/// Castling rights kept when a piece moves from or to each square: moving the king or a
/// rook, or capturing a rook, loses the matching rights.
pub const CASTLE_MASK: [u8; 64] = {
    let mut mask = [0b1111u8; 64];
    mask[0] = 0b1101; // a1: loses White queen side
    mask[4] = 0b1100; // e1: loses both White rights
    mask[7] = 0b1110; // h1: loses White king side
    mask[56] = 0b0111; // a8: loses Black queen side
    mask[60] = 0b0011; // e8: loses both Black rights
    mask[63] = 0b1011; // h8: loses Black king side
    mask
};

/// Random keys for Zobrist hashing: a position's hash is the XOR of the keys of what is
/// in it, so a move updates the hash with a few XORs.
pub struct ZobristKeys {
    /// One key per color, piece kind and square.
    pub pieces: [[[u64; 64]; 6]; 2],
    /// One key per set of castling rights.
    pub castling: [u64; 16],
    /// One key per en passant file.
    pub en_passant: [u64; 8],
    /// Toggled when Black is to move.
    pub side: u64,
}

/// The splitmix64 generator: a fixed seed gives the same keys in every build.
const fn splitmix(state: u64) -> (u64, u64) {
    let next = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = next;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (next, z ^ (z >> 31))
}

/// The hash keys.
pub const ZOBRIST: ZobristKeys = {
    let mut state = 0x5EED_C4E5_5000_0001;
    let mut keys = ZobristKeys {
        pieces: [[[0; 64]; 6]; 2],
        castling: [0; 16],
        en_passant: [0; 8],
        side: 0,
    };
    let mut color = 0;
    while color < 2 {
        let mut kind = 0;
        while kind < 6 {
            let mut square = 0;
            while square < 64 {
                let (next, key) = splitmix(state);
                state = next;
                keys.pieces[color][kind][square] = key;
                square += 1;
            }
            kind += 1;
        }
        color += 1;
    }
    let mut index = 0;
    while index < 16 {
        let (next, key) = splitmix(state);
        state = next;
        keys.castling[index] = key;
        index += 1;
    }
    index = 0;
    while index < 8 {
        let (next, key) = splitmix(state);
        state = next;
        keys.en_passant[index] = key;
        index += 1;
    }
    keys.side = splitmix(state).1;
    keys
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_tables_stay_on_the_board() {
        assert_eq!(KNIGHT_ATTACKS[0].count_ones(), 2); // a1: b3, c2
        assert_eq!(KNIGHT_ATTACKS[27].count_ones(), 8); // d4
        assert_eq!(KING_ATTACKS[63].count_ones(), 3); // h8
        assert_eq!(PAWN_ATTACKS[0][8], 1 << 17); // a2 attacks b3 only
        assert_eq!(PAWN_ATTACKS[1][55], 1 << 46); // h7 attacks g6 only
    }

    #[test]
    fn sliders_stop_at_the_first_blocker() {
        // Rook on a1 with a blocker on a4 and one on d1.
        let occupied = (1 << 24) | (1 << 3);
        let attacks = rook_attacks(0, occupied);
        let expected = (1 << 8) | (1 << 16) | (1 << 24) | (1 << 1) | (1 << 2) | (1 << 3);
        assert_eq!(attacks, expected);
        // Bishop on d4 on an empty board sees 13 squares.
        assert_eq!(bishop_attacks(27, 0).count_ones(), 13);
    }
}
