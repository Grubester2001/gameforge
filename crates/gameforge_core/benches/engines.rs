//! Benchmarks for the game engines: shuffling, poker hand evaluation and odds, puzzle
//! generation and hints, and one computer move on Hard for every board game (the target is under
//! 2 seconds each).

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use gameforge_core::ai::{Difficulty, SearchGame};
use gameforge_core::anagram::Anagram;
use gameforge_core::backgammon::{Backgammon, Board};
use gameforge_core::block_drop::BlockDrop;
use gameforge_core::bricks::{Bricks, Steer};
use gameforge_core::cards::{Card, Deck};
use gameforge_core::checkers::Checkers;
use gameforge_core::chess::{Chess, Position, mate};
use gameforge_core::chess_puzzles::MatePuzzle;
use gameforge_core::code_breaker::CodeBreaker;
use gameforge_core::connect_four::ConnectFour;
use gameforge_core::dots_and_boxes::{DotsAndBoxes, MAX_SIZE};
use gameforge_core::euchre::{self, Euchre};
use gameforge_core::freecell::FreeCell;
use gameforge_core::go::Go;
use gameforge_core::go_problems::GoProblem;
use gameforge_core::gomoku::Gomoku;
use gameforge_core::hanoi::Hanoi;
use gameforge_core::hearts::Hearts;
use gameforge_core::hex::Hex;
use gameforge_core::holdem::HoldEm;
use gameforge_core::lessons::Lesson;
use gameforge_core::letter_grid::LetterGrid;
use gameforge_core::lights_out::LightsOut;
use gameforge_core::mancala::Mancala;
use gameforge_core::math_sudoku::MathSudoku;
use gameforge_core::merge::NumberMerge;
use gameforge_core::minesweeper::{BoardConfig, Minesweeper};
use gameforge_core::morris::Morris;
use gameforge_core::poker::{Spot, equity, evaluate};
use gameforge_core::reversi::Reversi;
use gameforge_core::shogi::{Position as ShogiPosition, Shogi};
use gameforge_core::sliding::SlidingPuzzle;
use gameforge_core::snake::{Direction, Snake};
use gameforge_core::spades::{Phase, Spades};
use gameforge_core::sudoku::{self, Level};
use gameforge_core::table::Seated;
use gameforge_core::tile_pairs::TilePairs;
use gameforge_core::word_search::{Size, WordSearch};
use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;

/// Number of random seven-card hands evaluated per benchmark iteration.
const HANDS: usize = 1_000;

fn seven_card_hands() -> Vec<[Card; 7]> {
    let mut rng = StdRng::seed_from_u64(2026);
    (0..HANDS)
        .map(|_| {
            let mut deck = Deck::standard();
            deck.shuffle(&mut rng);
            let cards = deck.deal(7);
            std::array::from_fn(|index| cards[index])
        })
        .collect()
}

fn benchmarks(criterion: &mut Criterion) {
    let mut rng = StdRng::seed_from_u64(7);
    criterion.bench_function("shuffle 52-card deck", |bencher| {
        let mut deck = Deck::standard();
        bencher.iter(|| deck.shuffle(black_box(&mut rng)));
    });

    let mut seed = 0;
    criterion.bench_function("deal a solvable tile pairs layout", |bencher| {
        bencher.iter(|| {
            seed += 1;
            black_box(TilePairs::new(seed))
        });
    });

    let hands = seven_card_hands();
    criterion.bench_function("evaluate 1000 seven-card hands", |bencher| {
        bencher.iter(|| {
            for hand in &hands {
                black_box(evaluate(black_box(hand)).expect("seven cards"));
            }
        });
    });

    let hole = [hands[0][0], hands[0][1]];
    let preflop = Spot {
        hole: &hole,
        board: &[],
        board_size: 5,
        opponents: 3,
    };
    criterion.bench_function("hold'em equity, 20000 deals vs 3 (parallel)", |bencher| {
        bencher.iter(|| black_box(equity(black_box(preflop), 20_000, 1).expect("valid spot")));
    });

    let mut seed = 0;
    criterion.bench_function("generate expert sudoku", |bencher| {
        bencher.iter(|| {
            seed += 1;
            black_box(sudoku::generate(Level::Expert, black_box(seed)))
        });
    });

    criterion.bench_function("generate 9x9 math sudoku", |bencher| {
        bencher.iter(|| {
            seed += 1;
            black_box(MathSudoku::new(9, black_box(seed)))
        });
    });

    criterion.bench_function("generate 16x16 word search", |bencher| {
        bencher.iter(|| {
            seed += 1;
            black_box(WordSearch::new(Size::Large, black_box(seed)))
        });
    });

    let kiwipete =
        Position::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1")
            .expect("valid FEN");
    criterion.bench_function("chess perft 3 (kiwipete)", |bencher| {
        bencher.iter(|| black_box(black_box(&kiwipete).perft(3)));
    });

    let sliding = SlidingPuzzle::new(5, 1);
    criterion.bench_function("sliding puzzle 5x5 solving plan", |bencher| {
        bencher.iter(|| black_box(black_box(&sliding).plan()));
    });
    let freecell = FreeCell::new(1);
    criterion.bench_function("freecell deal 1 winning plan", |bencher| {
        bencher.iter(|| black_box(black_box(&freecell).plan()));
    });
    let mut code_breaker = CodeBreaker::new(3);
    code_breaker.guess([0, 0, 1, 1]).expect("a valid guess");
    criterion.bench_function("code breaker hint after one guess", |bencher| {
        bencher.iter(|| black_box(black_box(&code_breaker).hint()));
    });
    // An expert board opened in the middle: a typical first deduction.
    let mut minesweeper = Minesweeper::new(BoardConfig::EXPERT, 3);
    minesweeper.reveal(15, 8);
    criterion.bench_function("minesweeper expert hint", |bencher| {
        bencher.iter(|| black_box(black_box(&minesweeper).hint()));
    });
    let lights = LightsOut::new(1);
    criterion.bench_function("lights out hint", |bencher| {
        bencher.iter(|| black_box(black_box(&lights).hint()));
    });
    criterion.bench_function("anagram new puzzle", |bencher| {
        bencher.iter(|| black_box(Anagram::new(black_box(1))));
    });
    criterion.bench_function("letter grid new 5x5 board", |bencher| {
        bencher.iter(|| black_box(LetterGrid::new(5, black_box(1))));
    });
    let merge = NumberMerge::new(6, 1);
    criterion.bench_function("number merge 6x6 hint", |bencher| {
        bencher.iter(|| black_box(black_box(&merge).hint()));
    });
    let hanoi = Hanoi::new(Hanoi::MAX_DISKS);
    criterion.bench_function("hanoi next move, 8 disks", |bencher| {
        bencher.iter(|| black_box(black_box(&hanoi).next_move()));
    });

    let start = Board::default();
    criterion.bench_function("backgammon plays for 3-3 from the start", |bencher| {
        bencher.iter(|| black_box(black_box(&start).plays(0, [3, 3])));
    });
}

/// `game` after `plies` random legal moves: a typical middle game, where searches are
/// slowest.
/// The puzzle solvers: mate in two, and life and death.
fn puzzles(criterion: &mut Criterion) {
    let puzzle = MatePuzzle::new(1).map(|puzzle| *puzzle.chess().position());
    if let Ok(position) = puzzle {
        criterion.bench_function("chess mate-in-two keys (parallel)", |bencher| {
            bencher.iter(|| black_box(mate::mate_in_two_keys(black_box(&position))));
        });
    }
    if let Ok(problem) = GoProblem::new(7) {
        criterion.bench_function("go problem (bulky five) solution move", |bencher| {
            bencher.iter(|| black_box(black_box(&problem).solution_move()));
        });
    }
    if let Ok(lesson) = Lesson::<Go>::new(9) {
        criterion.bench_function("go lesson (two eyes) solution move", |bencher| {
            bencher.iter(|| black_box(black_box(&lesson).solution_move()));
        });
    }
    // The last lesson checks each move for checkmate, the costliest goal.
    if let Ok(lesson) = Lesson::<Shogi>::new(Lesson::<Shogi>::count()) {
        criterion.bench_function("shogi lesson (checkmate) solution move", |bencher| {
            bencher.iter(|| black_box(black_box(&lesson).solution_move()));
        });
    }
    let start = "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1";
    criterion.bench_function("shogi sfen (starting position)", |bencher| {
        bencher.iter(|| black_box(ShogiPosition::from_sfen(black_box(start))));
    });
}

/// A search of the catalog, run on every key typed in the search box.
fn catalog_search(criterion: &mut Criterion) {
    criterion.bench_function("search the catalog for \"hold em\"", |bencher| {
        bencher.iter(|| gameforge_core::search(black_box("hold em")).len());
    });
}

/// One frame's work in each arcade game: far below a 60 Hz frame's 16 ms.
fn arcade(criterion: &mut Criterion) {
    criterion.bench_function("snake: start and step to the wall", |bencher| {
        bencher.iter(|| {
            let mut snake = Snake::new(black_box(1));
            snake.turn(Direction::Right);
            std::iter::from_fn(|| snake.step()).count()
        });
    });
    let mut bricks = Bricks::new(1);
    bricks.launch();
    criterion.bench_function("brick breaker: one second of play (120 steps)", |bencher| {
        bencher.iter(|| {
            for _ in 0..120 {
                let target = bricks.ball().0;
                black_box(bricks.step(Steer::Toward(target)));
            }
        });
    });
    criterion.bench_function(
        "block drop: hard-drop shapes until the well fills",
        |bencher| {
            bencher.iter(|| {
                let mut game = BlockDrop::new(black_box(3));
                while game.finish().is_none() {
                    game.hard_drop();
                }
                game.score()
            });
        },
    );
}

/// Computer players in the trick-taking games.
fn trick_games(criterion: &mut Criterion) {
    let hearts = Hearts::new(1);
    criterion.bench_function("hearts view for a network seat", |bencher| {
        bencher.iter(|| black_box(black_box(&hearts).view(black_box(2))));
    });
    if let Ok(holdem) = HoldEm::new(1, 9) {
        criterion.bench_function("hold 'em view for a network seat (9 seats)", |bencher| {
            bencher.iter(|| black_box(black_box(&holdem).view(black_box(4))));
        });
    }
    criterion.bench_function("euchre hand called and played by computers", |bencher| {
        bencher.iter(|| {
            let mut game = Euchre::new(black_box(1));
            while let Some(call) = game.computer_call() {
                let _ = game.call(call);
            }
            if let Some(card) = game.computer_discard() {
                let _ = game.discard(card);
            }
            while let Some(card) = game.computer_card() {
                let _ = game.play(card);
            }
            black_box(game.phase() == euchre::Phase::HandOver)
        });
    });
    criterion.bench_function("spades hand bid and played by computers", |bencher| {
        bencher.iter(|| {
            let mut game = Spades::new(black_box(1));
            while let Some(bid) = game.computer_bid() {
                let _ = game.bid(bid);
            }
            while let Some(card) = game.computer_card() {
                let _ = game.play(card);
            }
            black_box(game.phase() == Phase::HandOver)
        });
    });
}

fn middle_game<G: SearchGame>(mut game: G, plies: usize) -> G {
    let mut rng = StdRng::seed_from_u64(7);
    for _ in 0..plies {
        // `choose` picks a random element; `None` means the game ended early.
        let Some(&mv) = game.legal_moves().choose(&mut rng) else {
            break;
        };
        game = game.play(mv);
    }
    game
}

/// Benchmark one Hard computer move for `game`, given its difficulty settings.
fn bench_hard_move<G: SearchGame>(
    criterion: &mut Criterion,
    name: &str,
    game: &G,
    settings: fn(Difficulty) -> (u32, f64),
) {
    let (depth, _) = settings(Difficulty::Hard);
    let mut rng = StdRng::seed_from_u64(1);
    criterion.bench_function(&format!("hard {name} move, middle game"), |bencher| {
        bencher.iter(|| black_box(game.choose_move(depth, 0.0, &mut rng)));
    });
}

fn hard_moves(criterion: &mut Criterion) {
    bench_hard_move(
        criterion,
        "checkers",
        &middle_game(Checkers::new(), 12),
        Checkers::ai_settings,
    );
    bench_hard_move(
        criterion,
        "chess",
        &middle_game(Chess::new(), 16),
        Chess::ai_settings,
    );
    bench_hard_move(
        criterion,
        "connect four",
        &middle_game(ConnectFour::new(), 8),
        ConnectFour::ai_settings,
    );
    let dots = DotsAndBoxes::new(MAX_SIZE, MAX_SIZE).expect("largest board is valid");
    bench_hard_move(
        criterion,
        "dots and boxes (8 x 8)",
        &middle_game(dots, 40),
        DotsAndBoxes::ai_settings,
    );
    bench_hard_move(
        criterion,
        "go (9 x 9)",
        &middle_game(Go::new(), 20),
        Go::ai_settings,
    );
    bench_hard_move(
        criterion,
        "gomoku",
        &middle_game(Gomoku::new(), 16),
        Gomoku::ai_settings,
    );
    bench_hard_move(
        criterion,
        "hex (11 x 11)",
        &middle_game(Hex::new(), 20),
        Hex::ai_settings,
    );
    bench_hard_move(
        criterion,
        "mancala",
        &middle_game(Mancala::new(), 6),
        Mancala::ai_settings,
    );
    bench_hard_move(
        criterion,
        "nine men's morris (placing)",
        &middle_game(Morris::new(), 8),
        Morris::ai_settings,
    );
    bench_hard_move(
        criterion,
        "nine men's morris (moving)",
        &middle_game(Morris::new(), 24),
        Morris::ai_settings,
    );
    bench_hard_move(
        criterion,
        "reversi",
        &middle_game(Reversi::new(), 20),
        Reversi::ai_settings,
    );
    bench_hard_move(
        criterion,
        "shogi",
        &middle_game(Shogi::new(), 20),
        Shogi::ai_settings,
    );

    let mut rng = StdRng::seed_from_u64(3);
    let mut backgammon = Backgammon::new(false, &mut rng);
    // A game may start with the opening roll already made; a second roll is refused.
    let _ = backgammon.roll(&mut rng);
    let (depth, _) = Backgammon::ai_settings(Difficulty::Hard);
    criterion.bench_function("hard backgammon play", |bencher| {
        bencher.iter(|| black_box(backgammon.choose_play(depth, 0.0, &mut rng)));
    });
}

criterion_group!(
    card_benches,
    benchmarks,
    trick_games,
    puzzles,
    arcade,
    catalog_search
);
criterion_group! {
    name = ai_benches;
    // Searches on Hard take up to 1.5 s, so ten samples each keep the run short.
    config = Criterion::default().sample_size(10);
    targets = hard_moves
}
criterion_main!(card_benches, ai_benches);
