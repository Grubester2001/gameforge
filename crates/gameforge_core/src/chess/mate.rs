//! Forced mates in one and two moves, for the mate-in-two puzzles.

// `prelude::*` brings rayon's parallel iterator traits into scope, the one wildcard import
// rayon is designed for.
use rayon::prelude::*;

use super::{Move, Position};

/// Whether the side to move is checkmated.
#[must_use]
pub fn is_checkmate(position: &Position) -> bool {
    position.in_check() && position.legal_moves().is_empty()
}

/// The moves that checkmate at once.
#[must_use]
pub fn mating_moves(position: &Position) -> Vec<Move> {
    position
        .legal_moves()
        .into_iter()
        .filter(|&mv| is_checkmate(&position.make(mv)))
        .collect()
}

/// Whether the side to move can checkmate at once.
fn has_mate(position: &Position) -> bool {
    position
        .legal_moves()
        .into_iter()
        .any(|mv| is_checkmate(&position.make(mv)))
}

/// Whether `first` forces mate on the following move: the opponent has a reply, and every
/// reply allows a checkmate.
#[must_use]
pub fn forces_mate_in_two(position: &Position, first: Move) -> bool {
    let after = position.make(first);
    let replies = after.legal_moves();
    !replies.is_empty()
        && replies
            .into_iter()
            .all(|reply| has_mate(&after.make(reply)))
}

/// Every first move that forces mate in two, checked on all CPU cores.
///
/// # Examples
///
/// ```
/// use gameforge_core::chess::{Position, mate};
///
/// // White mates in two with 1. Qh6, threatening Qg7 mate, whatever Black does.
/// let position = Position::from_fen("6k1/5p1p/5PpK/8/8/8/8/6Q1 w - - 0 1")?;
/// let keys = mate::mate_in_two_keys(&position);
/// assert!(!keys.is_empty());
/// # Ok::<(), gameforge_core::chess::FenError>(())
/// ```
#[must_use]
pub fn mate_in_two_keys(position: &Position) -> Vec<Move> {
    position
        .legal_moves()
        .into_par_iter()
        .filter(|&mv| forces_mate_in_two(position, mv))
        .collect()
}

/// The reply that resists a mate-in-two key the longest: the one leaving the fewest mating
/// moves, so the finish takes the most finding.
///
/// # Returns
///
/// `None` when the side to move has no legal move.
#[must_use]
pub fn toughest_reply(position: &Position) -> Option<Move> {
    position
        .legal_moves()
        .into_iter()
        .min_by_key(|&reply| mating_moves(&position.make(reply)).len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(fen: &str) -> Position {
        Position::from_fen(fen).expect("valid FEN")
    }

    #[test]
    fn checkmate_needs_check_and_no_moves() {
        let mated = position("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1");
        let stalemated = position("7k/8/6QK/8/8/8/8/8 b - - 0 1");

        assert!(is_checkmate(&mated));
        assert!(!is_checkmate(&stalemated));
    }

    #[test]
    fn mating_moves_finds_a_back_rank_mate() {
        let back_rank = position("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1");

        let mates = mating_moves(&back_rank);

        assert_eq!(mates.len(), 1);
        assert_eq!(mates[0].to, 56, "Ra8 mates");
    }

    #[test]
    fn a_quiet_queen_move_forces_mate_in_two() {
        let puzzle = position("6k1/5p1p/5PpK/8/8/8/8/6Q1 w - - 0 1");

        let keys = mate_in_two_keys(&puzzle);

        assert_eq!(mating_moves(&puzzle), Vec::new());
        assert!(keys.iter().all(|&key| forces_mate_in_two(&puzzle, key)));
        let after = puzzle.make(keys[0]);
        let reply = toughest_reply(&after).expect("Black can move");
        assert_ne!(mating_moves(&after.make(reply)), Vec::new());
    }

    #[test]
    fn a_stalemating_move_does_not_force_mate() {
        // Qg6 leaves Black no move but is not check: stalemate, not mate.
        let near_stalemate = position("7k/8/5Q1K/8/8/8/8/8 w - - 0 1");
        let stalemate = Move {
            from: 45,
            to: 46,
            promotion: None,
            special: super::super::Special::None,
        };

        assert!(!forces_mate_in_two(&near_stalemate, stalemate));
    }
}
