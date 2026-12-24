//! Frame-time benchmarks: one full frame (layout, painting and tessellation into
//! triangles) on the busiest screens. At 60 fps a frame has 16.7 ms; these should take a
//! small fraction of that, leaving the rest for the GPU.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gameforge::GameForgeApp;

/// The app at a typical window size, with `game` from `category` open and its welcome
/// dismissed.
fn open(category: &str, game: &str) -> Harness<'static, GameForgeApp> {
    let mut harness = Harness::builder()
        .with_size([1280.0, 900.0])
        .build_eframe(|creation_context| GameForgeApp::new(creation_context));
    for label in [category, game, "Start playing"] {
        harness.get_by_label(label).click();
        harness.run();
    }
    harness
}

fn frames(criterion: &mut Criterion) {
    let screens = [
        ("Card Games", "Spider Solitaire"),
        ("Card Games", "Texas Hold 'em"),
        ("Board Games", "Chess"),
        ("Brain Games", "Minesweeper"),
        ("Word Games", "Word Search"),
    ];
    for (category, game) in screens {
        let mut harness = open(category, game);
        criterion.bench_function(&format!("frame: {game}"), |bencher| {
            bencher.iter(|| {
                harness.step();
                let shapes = harness.output().shapes.clone();
                black_box(harness.ctx.tessellate(shapes, 1.0))
            });
        });
    }
}

criterion_group!(benches, frames);
criterion_main!(benches);
