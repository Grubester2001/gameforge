//! Benchmarks for the card engine: shuffling and poker hand evaluation.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use gameforge_core::cards::{Card, Deck};
use gameforge_core::poker::evaluate;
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
}

criterion_group!(card_benches, benchmarks);
criterion_main!(card_benches);
