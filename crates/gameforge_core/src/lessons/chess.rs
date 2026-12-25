//! The chess course: how each piece moves, the special moves, check and checkmate.
//!
//! The learner always plays White.

use super::{Course, Step};
use crate::chess::{Chess, Kind, Move, Special, mate, square_name};

/// What a chess step's move must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Land on this square, such as "a8".
    Reach(&'static str),
    /// Move a piece of this kind.
    Piece(Kind),
    /// Take an enemy piece.
    Capture,
    /// Turn a pawn into another piece.
    Promote,
    /// Castle.
    Castle,
    /// Take a pawn en passant.
    EnPassant,
    /// Put the enemy king in check.
    Check,
    /// Checkmate.
    Mate,
    /// Any legal move.
    Any,
}

/// The steps of the chess course.
const STEPS: &[Step<&str, Goal>] = &[
    Step {
        title: "The rook",
        text: "The rook moves in a straight line along its row or its column, as many \
               squares as it likes, but it cannot jump over other pieces.",
        task: "Slide the rook up to the far corner, a8",
        setup: "4k3/8/8/8/8/8/8/R3K3 w - - 0 1",
        goal: Goal::Reach("a8"),
        done: "Right! A rook on an open line reaches a long way.",
    },
    Step {
        title: "The bishop",
        text: "The bishop moves diagonally, as far as it likes. It stays on squares of one \
               color for the whole game.",
        task: "Move the bishop to h6",
        setup: "4k3/7p/8/8/8/8/8/2B1K3 w - - 0 1",
        goal: Goal::Reach("h6"),
        done: "Right! This bishop lives on the dark squares.",
    },
    Step {
        title: "The queen",
        text: "The queen moves like a rook and a bishop together: any distance along a \
               row, a column or a diagonal. She is the strongest piece.",
        task: "Move the queen to a4",
        setup: "4k3/8/8/8/8/8/8/3QK3 w - - 0 1",
        goal: Goal::Reach("a4"),
        done: "Right! A diagonal move this time.",
    },
    Step {
        title: "The knight",
        text: "The knight moves in an L: two squares one way and one square to the side. \
               It is the only piece that jumps over others.",
        task: "Jump the knight over the pawns",
        setup: "4k3/8/8/8/8/8/PPP5/1N2K3 w - - 0 1",
        goal: Goal::Piece(Kind::Knight),
        done: "Right! Nothing blocks a knight.",
    },
    Step {
        title: "The king",
        text: "The king moves one square in any direction. He is the piece the whole game \
               is about: never move him where he could be taken.",
        task: "Move the king one square",
        setup: "4k3/7p/8/8/8/8/8/4K3 w - - 0 1",
        goal: Goal::Piece(Kind::King),
        done: "Right! Slow, but he must be kept safe.",
    },
    Step {
        title: "The pawn",
        text: "Pawns move straight forward one square, never back. On its very first move \
               a pawn may go two squares instead.",
        task: "Move the pawn two squares, to e4",
        setup: "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1",
        goal: Goal::Reach("e4"),
        done: "Right! From here it goes one square at a time.",
    },
    Step {
        title: "Pawn captures",
        text: "A pawn captures differently from how it moves: one square diagonally \
               forward. A piece straight in front of it blocks it.",
        task: "Capture a black pawn with your pawn",
        setup: "4k3/8/8/3pp3/4P3/8/8/4K3 w - - 0 1",
        goal: Goal::Capture,
        done: "Right! Every other piece captures the way it moves; the pawn is the exception.",
    },
    Step {
        title: "Promotion",
        text: "A pawn that reaches the far side of the board becomes a queen, rook, bishop \
               or knight, whichever you choose. Most players pick a queen.",
        task: "Promote the pawn",
        setup: "4k3/1P6/8/8/8/8/8/4K3 w - - 0 1",
        goal: Goal::Promote,
        done: "Right! A new piece, and here it even gives check.",
    },
    Step {
        title: "Castling",
        text: "Once a game, the king may castle: he moves two squares toward a rook, and the \
               rook jumps over to his other side. Neither may have moved before, the squares \
               between them must be empty, and the king may not be in check or cross an \
               attacked square. Click the king, then the square two away.",
        task: "Castle, on either side",
        setup: "4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1",
        goal: Goal::Castle,
        done: "Right! Castling tucks the king away and brings a rook into play.",
    },
    Step {
        title: "En passant",
        text: "Black has just moved a pawn two squares, landing beside yours. Right now, \
               and only now, your pawn may capture it as if it had moved one square: \
               step diagonally behind it. This is called en passant.",
        task: "Capture the black pawn en passant",
        setup: "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
        goal: Goal::EnPassant,
        done: "Right! The captured pawn leaves the board even though you did not land on it.",
    },
    Step {
        title: "Check",
        text: "A king that is attacked is in check. The player in check must get out of it \
               at once.",
        task: "Give check to the black king",
        setup: "4k3/8/8/8/8/8/8/2Q1K3 w - - 0 1",
        goal: Goal::Check,
        done: "Right! Black must answer the check before anything else.",
    },
    Step {
        title: "Getting out of check",
        text: "Your king is in check from the rook. There are three ways out: move the king \
               to a safe square, put a piece in between, or capture the attacker. Only moves \
               that end the check are allowed.",
        task: "Get your king out of check",
        setup: "4r1k1/8/8/8/8/8/8/3QK1N1 w - - 0 1",
        goal: Goal::Any,
        done: "Right! Every allowed move here ends the check.",
    },
    Step {
        title: "Checkmate",
        text: "Checkmate is a check with no way out, and it wins the game. A king walled in \
               by its own pawns on the back row is a classic target.",
        task: "Checkmate the black king",
        setup: "6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1",
        goal: Goal::Mate,
        done: "Checkmate! The black pawns block their own king's escape.",
    },
    Step {
        title: "King and queen",
        text: "With a queen and your king against a lone king, drive it to the edge and mate \
               it there. Be careful: if the enemy king is not in check but has no legal move, \
               it is stalemate, and the game is only a draw.",
        task: "Checkmate the black king",
        setup: "k7/8/1K6/8/8/8/8/7Q w - - 0 1",
        goal: Goal::Mate,
        done: "Checkmate! That is everything you need to play a full game.",
    },
];

impl Course for Chess {
    type Move = Move;
    type Setup = &'static str;
    type Goal = Goal;

    const STEPS: &'static [Step<&'static str, Goal>] = STEPS;

    fn set_up(setup: &&'static str) -> Self {
        Self::from_fen(setup).expect("the chess lesson positions are valid FEN")
    }

    fn legal_moves(&self) -> Vec<Move> {
        self.position().legal_moves()
    }

    fn meets(&self, goal: Goal, mv: Move) -> bool {
        let position = self.position();
        match goal {
            Goal::Reach(square) => square_name(mv.to) == square,
            Goal::Piece(kind) => position
                .piece(mv.from)
                .is_some_and(|piece| piece.kind == kind),
            Goal::Capture => mv.special == Special::EnPassant || position.piece(mv.to).is_some(),
            Goal::Promote => mv.promotion.is_some(),
            Goal::Castle => mv.special == Special::Castle,
            Goal::EnPassant => mv.special == Special::EnPassant,
            Goal::Check => position.make(mv).in_check(),
            Goal::Mate => mate::is_checkmate(&position.make(mv)),
            Goal::Any => true,
        }
    }

    fn play(&mut self, mv: Move) {
        // `legal_moves` offered the move, so the game accepts it.
        let played = self.play_move(mv);
        debug_assert!(played.is_ok(), "a legal lesson move was refused");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lessons::{Lesson, LessonError, Stage};

    type ChessLesson = Lesson<Chess>;

    #[test]
    fn every_step_can_be_done_and_its_move_meets_the_goal() -> Result<(), LessonError> {
        for number in 1..=ChessLesson::count() {
            let mut lesson = ChessLesson::new(number)?;
            let mv = lesson.solution_move().expect("every step has a right move");

            assert!(lesson.try_move(mv)?, "step {number}");
            assert_eq!(lesson.stage(), Stage::Done);
        }
        Ok(())
    }

    #[test]
    fn only_the_free_steps_accept_every_move() -> Result<(), LessonError> {
        let mut free = Vec::new();
        for number in 1..=ChessLesson::count() {
            let lesson = ChessLesson::new(number)?;
            let goal = lesson.step().goal;
            if lesson
                .legal_moves()
                .iter()
                .all(|&mv| lesson.board().meets(goal, mv))
            {
                free.push(lesson.step().title);
            }
        }

        assert_eq!(free, ["The king", "Getting out of check"]);
        Ok(())
    }

    #[test]
    fn a_wrong_move_leaves_the_board_alone() -> Result<(), LessonError> {
        let mut lesson = ChessLesson::new(7)?;
        let king_move = lesson
            .legal_moves()
            .into_iter()
            .find(|mv| square_name(mv.from) == "e1")
            .expect("the king can move");

        assert!(!lesson.try_move(king_move)?);

        assert_eq!(lesson.board().moves(), []);
        assert_eq!(lesson.wrong_tries(), 1);
        Ok(())
    }

    #[test]
    fn en_passant_counts_as_a_capture() -> Result<(), LessonError> {
        let lesson = ChessLesson::new(10)?;
        let mv = lesson.solution_move().expect("en passant");

        assert!(lesson.board().meets(Goal::Capture, mv));
        assert_eq!(square_name(mv.to), "d6");
        Ok(())
    }
}
