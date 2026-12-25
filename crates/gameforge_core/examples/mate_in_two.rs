//! Generates the mate-in-two puzzles in `data/chess/mate_in_two.txt`.
//!
//! It plays games between weak computer players (a shallow search with some random moves,
//! so games differ) and keeps, at most once per game, a position where the side to move
//! has exactly one first move that forces mate in two and no mate in one, and where the
//! defender still has real material, so the puzzle is not a mop-up. Run it from the
//! repository root:
//!
//! ```text
//! cargo run --release -p gameforge_core --example mate_in_two -- 300 > crates/gameforge_core/data/chess/mate_in_two.txt
//! ```

use std::collections::HashSet;

use anyhow::{Context, Result};
use gameforge_core::ai::SearchGame;
use gameforge_core::chess::{Chess, Kind, Position, mate};
use rand::SeedableRng;
use rand::rngs::StdRng;

/// Search depth of the players.
const DEPTH: u32 = 2;
/// Chance of a random move, so the games differ.
const RANDOM_CHANCE: f64 = 0.3;
/// Plies before positions are considered, to skip the opening.
const SKIP_PLIES: usize = 16;
/// Longest game played, in plies.
const MAX_PLIES: usize = 200;
/// The fewest replies the defender must have after the key move.
const MIN_REPLIES: usize = 2;
/// The least material the defender keeps, in pawns (a rook's worth).
const MIN_DEFENDER_MATERIAL: u32 = 5;
/// The most material the attacker may be ahead, in pawns.
const MAX_LEAD: u32 = 8;
/// The fewest pieces on the board, kings and pawns included.
const MIN_PIECES: usize = 8;

fn main() -> Result<()> {
    let wanted: usize = std::env::args()
        .nth(1)
        .map_or(Ok(300), |text| text.parse())
        .context("the argument is the number of puzzles")?;
    let mut found = HashSet::with_capacity(wanted);
    let mut game_number = 0u64;
    while found.len() < wanted {
        if let Some(fen) = puzzle_from_game(game_number)
            && found.insert(fen.clone())
        {
            println!("{fen}");
            eprintln!("{} of {wanted} (game {game_number})", found.len());
        }
        game_number += 1;
    }
    Ok(())
}

/// The first puzzle position in a game played from `seed`, as a FEN line.
fn puzzle_from_game(seed: u64) -> Option<String> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut game = Chess::new();
    for ply in 0..MAX_PLIES {
        if game.outcome().is_some() {
            return None;
        }
        let position = *game.position();
        if ply >= SKIP_PLIES && is_balanced(&position) && mate::mating_moves(&position).is_empty() {
            let keys = mate::mate_in_two_keys(&position);
            if let [key] = keys.as_slice()
                && position.make(*key).legal_moves().len() >= MIN_REPLIES
            {
                return Some(position.fen());
            }
        }
        let mv = game.choose_move(DEPTH, RANDOM_CHANCE, &mut rng)?;
        game.play_move(mv).ok()?;
    }
    None
}

/// Whether the position has enough material on both sides to make an interesting puzzle.
fn is_balanced(position: &Position) -> bool {
    let mut material = [0u32; 2];
    let mut pieces = 0;
    for square in 0..64 {
        if let Some(piece) = position.piece(square) {
            pieces += 1;
            material[usize::from(piece.color)] += match piece.kind {
                Kind::Pawn => 1,
                Kind::Knight | Kind::Bishop => 3,
                Kind::Rook => 5,
                Kind::Queen => 9,
                Kind::King => 0,
            };
        }
    }
    let attacker = material[usize::from(position.side_to_move())];
    let defender = material[usize::from(1 - position.side_to_move())];
    pieces >= MIN_PIECES && defender >= MIN_DEFENDER_MATERIAL && attacker <= defender + MAX_LEAD
}
