//! The shogi course: how each piece moves, promotion, capturing and dropping pieces, the
//! pawn drop rules, check and checkmate.
//!
//! The learner always plays Sente, at the bottom. Positions are written in SFEN (see
//! [`Position::from_sfen`]).

use super::{Course, Step};
use crate::shogi::{Kind, Move, Position, Shogi, square_name};

/// What a shogi step's move must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Land on this square, such as "5e".
    Reach(&'static str),
    /// Move a piece of this kind on the board.
    Piece(Kind),
    /// Take an enemy piece.
    Capture,
    /// Promote a piece.
    Promote,
    /// Drop a piece from hand.
    Drop,
    /// Put the enemy king in check.
    Check,
    /// Checkmate.
    Mate,
}

/// The steps of the shogi course.
const STEPS: &[Step<&str, Goal>] = &[
    Step {
        title: "The pawn",
        text: "Shogi is played on a 9 x 9 board. Both players' pieces look alike: each piece \
               points toward its opponent, which shows whose it is. You are Sente, at the \
               bottom, moving up the board. The pawn steps one square straight forward, and \
               unlike in chess it also captures straight forward.",
        task: "Capture the enemy pawn with your pawn",
        setup: "4k4/9/9/9/4p4/4P4/9/9/4K4 b - 1",
        goal: Goal::Capture,
        done: "Right! A captured piece is not gone for good, as you will see.",
    },
    Step {
        title: "The lance",
        text: "The lance slides any distance straight forward, like a rook that can only go \
               one way. It cannot move sideways or back, or jump over pieces.",
        task: "Slide the lance up to 9d",
        setup: "4k4/9/9/9/9/9/9/9/L3K4 b - 1",
        goal: Goal::Reach("9d"),
        done: "Right! A lance guards its whole file.",
    },
    Step {
        title: "The knight",
        text: "The knight jumps two squares forward and one to the side, and nowhere else: \
               only the two squares ahead of it. Like the chess knight, it jumps over \
               anything in between.",
        task: "Jump the knight over the pawns",
        setup: "4k4/9/9/9/9/9/9/PPP6/1N2K4 b - 1",
        goal: Goal::Piece(Kind::Knight),
        done: "Right! It can never come back, so send it forward with care.",
    },
    Step {
        title: "The silver general",
        text: "The silver general steps one square forward or one square diagonally in any \
               direction: five squares in all. It cannot step straight sideways or straight \
               back.",
        task: "Step the silver diagonally back to 4f",
        setup: "4k4/9/9/9/4S4/9/9/9/4K4 b - 1",
        goal: Goal::Reach("4f"),
        done: "Right! The silver can retreat diagonally.",
    },
    Step {
        title: "The gold general",
        text: "The gold general steps one square in any direction except diagonally back: \
               six squares in all. Golds are the king's usual bodyguards.",
        task: "Step the gold sideways to 6e",
        setup: "4k4/9/9/9/4G4/9/9/9/4K4 b - 1",
        goal: Goal::Reach("6e"),
        done: "Right! Gold and silver together cover every direction.",
    },
    Step {
        title: "The king",
        text: "The king steps one square in any direction. Sente's king is written 玉 and \
               Gote's 王, but they move alike. The whole game is about catching the enemy \
               king, so never step where yours could be taken.",
        task: "Move the king one square",
        setup: "4k4/9/9/9/9/9/4P4/9/4K4 b - 1",
        goal: Goal::Piece(Kind::King),
        done: "Right! Keep him tucked away behind his generals.",
    },
    Step {
        title: "Rook and bishop",
        text: "The rook slides any distance along its row or column, and the bishop any \
               distance diagonally, just like their chess namesakes. Neither can jump over \
               pieces. They are the two strongest pieces.",
        task: "Capture the silver with your bishop",
        setup: "4k4/9/9/9/4s4/9/9/1B5R1/4K4 b - 1",
        goal: Goal::Capture,
        done: "Right! The silver now waits in your hand, beside the board.",
    },
    Step {
        title: "Promotion",
        text: "The three rows farthest from you are the promotion zone. A piece that moves \
               into, inside or out of it may promote: it turns over and shows red writing. \
               Pawns, lances, knights and silvers then move like a gold. Golds and kings \
               never promote. A piece that could never move again, like a pawn on the last \
               row, must promote.",
        task: "Move the silver into the zone and promote it",
        setup: "4k4/9/9/4S4/9/9/9/9/4K4 b - 1",
        goal: Goal::Promote,
        done: "Right! Choosing not to promote is allowed too, but here it is the stronger \
               choice.",
    },
    Step {
        title: "Dragon and horse",
        text: "A promoted rook, the dragon, keeps its rook moves and also steps one square \
               diagonally. A promoted bishop, the horse, keeps its bishop moves and also \
               steps one square straight. This horse can take the gold in a way no bishop \
               could.",
        task: "Capture the gold with the horse",
        setup: "4k4/9/9/4g4/4+B4/9/9/9/4K4 b - 1",
        goal: Goal::Capture,
        done: "Right! The horse and dragon are the strongest pieces on the board.",
    },
    Step {
        title: "Drops",
        text: "A captured piece joins your hand, unpromoted. On any turn, instead of moving, \
               you may drop a piece from your hand onto any empty square as your own. Click \
               the gold in your hand, at the right of the board, then an empty square.",
        task: "Drop the gold from your hand",
        setup: "4k4/9/9/9/9/9/9/9/4K4 b G 1",
        goal: Goal::Drop,
        done: "Right! Drops are what make shogi different: no piece is ever really lost.",
    },
    Step {
        title: "Pawn drops",
        text: "Pawns have three drop rules: no pawn on a file (column) that already has one \
               of your unpromoted pawns, none on the last row where it could never move, \
               and none that gives checkmate at once. You already have a pawn on file 5.",
        task: "Drop your pawn to attack a silver",
        setup: "4k4/9/9/4s1s2/9/9/4P4/9/4K4 b P 1",
        goal: Goal::Reach("3e"),
        done: "Right! File 3 was free; file 5 already had your pawn.",
    },
    Step {
        title: "Check",
        text: "A king that is attacked is in check. The player in check must get out of it \
               at once.",
        task: "Give check to the enemy king",
        setup: "4k4/9/9/9/9/9/9/7R1/4K4 b - 1",
        goal: Goal::Check,
        done: "Right! Gote must answer the check before anything else.",
    },
    Step {
        title: "Checkmate",
        text: "Checkmate, a check with no way out, wins the game. There is no stalemate in \
               shogi: a player with no legal move loses. Drops make mates easy: a gold \
               dropped right in front of the king, guarded from behind, is the classic \
               finish.",
        task: "Checkmate the enemy king",
        setup: "4k4/9/4P4/9/9/9/9/9/4K4 b G 1",
        goal: Goal::Mate,
        done: "Checkmate! That is everything you need to play a full game.",
    },
];

impl Course for Shogi {
    type Move = Move;
    type Setup = &'static str;
    type Goal = Goal;

    const STEPS: &'static [Step<&'static str, Goal>] = STEPS;

    fn set_up(setup: &&'static str) -> Self {
        Self::from_position(
            Position::from_sfen(setup).expect("the shogi lesson positions are valid SFEN"),
        )
    }

    fn legal_moves(&self) -> Vec<Move> {
        self.position().legal_moves()
    }

    fn meets(&self, goal: Goal, mv: Move) -> bool {
        let position = self.position();
        match (goal, mv) {
            (Goal::Reach(square), _) => square_name(mv.to()) == square,
            (Goal::Piece(kind), Move::Step { from, .. }) => {
                position.piece(from).is_some_and(|piece| piece.kind == kind)
            }
            (Goal::Capture, Move::Step { to, .. }) => position.piece(to).is_some(),
            (Goal::Promote, Move::Step { promote, .. }) => promote,
            (Goal::Drop, Move::Drop { .. }) => true,
            (Goal::Check, _) => position.make(mv).in_check(),
            (Goal::Mate, _) => {
                let after = position.make(mv);
                after.in_check() && after.legal_moves().is_empty()
            }
            (Goal::Piece(_) | Goal::Capture | Goal::Promote, Move::Drop { .. })
            | (Goal::Drop, Move::Step { .. }) => false,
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
    use crate::shogi::{GOTE, SENTE};

    type ShogiLesson = Lesson<Shogi>;

    /// Every move that does what lesson `number` asks.
    fn answers(number: usize) -> Result<Vec<Move>, LessonError> {
        let lesson = ShogiLesson::new(number)?;
        let goal = lesson.step().goal;
        Ok(lesson
            .legal_moves()
            .into_iter()
            .filter(|&mv| lesson.board().meets(goal, mv))
            .collect())
    }

    #[test]
    fn every_step_can_be_done_and_its_move_meets_the_goal() -> Result<(), LessonError> {
        for number in 1..=ShogiLesson::count() {
            let mut lesson = ShogiLesson::new(number)?;
            assert_eq!(lesson.board().position().side_to_move(), SENTE);
            let mv = lesson.solution_move().expect("every step has a right move");

            assert!(lesson.try_move(mv)?, "step {number}");
            assert_eq!(lesson.stage(), Stage::Done);
        }
        Ok(())
    }

    #[test]
    fn every_step_has_wrong_moves() -> Result<(), LessonError> {
        for number in 1..=ShogiLesson::count() {
            let lesson = ShogiLesson::new(number)?;

            assert!(
                answers(number)?.len() < lesson.legal_moves().len(),
                "{}",
                lesson.step().title
            );
        }
        Ok(())
    }

    #[test]
    fn the_answers_are_the_expected_moves() -> Result<(), LessonError> {
        let notation = |number| -> Result<Vec<String>, LessonError> {
            let lesson = ShogiLesson::new(number)?;
            Ok(answers(number)?
                .into_iter()
                .map(|mv| lesson.board().position().notation(mv))
                .collect())
        };

        assert_eq!(notation(1)?, ["Px5e"]);
        assert_eq!(notation(7)?, ["Bx5e"]);
        assert_eq!(notation(9)?, ["+Bx5d"]);
        assert_eq!(notation(11)?, ["P*3e"]);
        assert_eq!(notation(13)?, ["G*5b"]);
        Ok(())
    }

    #[test]
    fn the_file_with_a_pawn_refuses_a_pawn_drop() -> Result<(), LessonError> {
        let mut lesson = ShogiLesson::new(11)?;
        let doubled = Move::Drop {
            kind: Kind::Pawn,
            to: 40,
        };

        assert_eq!(lesson.try_move(doubled), Err(LessonError::Illegal));
        assert_eq!(lesson.wrong_tries(), 0);
        Ok(())
    }

    #[test]
    fn declining_promotion_is_a_wrong_move() -> Result<(), LessonError> {
        let mut lesson = ShogiLesson::new(8)?;
        let stay = Move::Step {
            from: 31,
            to: 22,
            promote: false,
        };

        assert!(!lesson.try_move(stay)?);
        assert!(lesson.try_move(Move::Step {
            from: 31,
            to: 22,
            promote: true
        })?);
        let promoted = lesson.board().position().piece(22).map(|piece| piece.kind);
        assert_eq!(promoted, Some(Kind::PromotedSilver));
        Ok(())
    }

    #[test]
    fn the_capture_lessons_put_the_piece_in_hand() -> Result<(), LessonError> {
        let mut lesson = ShogiLesson::new(7)?;
        lesson.reveal();

        let position = lesson.board().position();
        assert_eq!(position.in_hand(SENTE, Kind::Silver), 1);
        assert_eq!(position.side_to_move(), GOTE);
        Ok(())
    }
}
