//! Benchmarks for the game engines: shuffling, poker hand evaluation and odds, and puzzle
//! generation.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use gameforge_core::backgammon::Board;
use gameforge_core::cards::{Card, Deck};
use gameforge_core::chess::Position;
use gameforge_core::math_sudoku::MathSudoku;
use gameforge_core::poker::{Spot, equity, evaluate};
use gameforge_core::sudoku::{self, Level};
use gameforge_core::word_search::{Size, WordSearch};
use rand::SeedableRng;
use rand::rngs::StdRng;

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

    let start = Board::default();
    criterion.bench_function("backgammon plays for 3-3 from the start", |bencher| {
        bencher.iter(|| black_box(black_box(&start).plays(0, [3, 3])));
    });
}

criterion_group!(card_benches, benchmarks);
criterion_main!(card_benches);
