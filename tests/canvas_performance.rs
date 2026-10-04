#[path = "support/large_fixture.rs"]
mod large_fixture;

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession},
    domain::layout::{LayoutEngine, LayoutHints},
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, MainWindow, canvas::SceneBuilder},
};
use large_fixture::{central_viewport, large_document};
use slint::Model;
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

fn report(label: &str, samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    println!(
        "{label}: n={} min={:.3}ms median={:.3}ms p95={:.3}ms",
        samples.len(),
        samples[0].as_secs_f64() * 1000.0,
        samples[samples.len() / 2].as_secs_f64() * 1000.0,
        p95.as_secs_f64() * 1000.0
    );
    p95
}

#[test]
#[ignore = "machine-dependent performance gate; run with --release --ignored --nocapture"]
fn performance_5000() {
    if cfg!(debug_assertions) {
        panic!("use cargo test --release -j 1 performance_5000 -- --ignored --nocapture");
    }
    let document = large_document(5000, 10000);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("performance.sqlite");
    let repo = SqliteDocumentRepository::new();
    let start = Instant::now();
    repo.save(&path, &document).unwrap();
    println!(
        "sqlite save: {:.3}ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    let start = Instant::now();
    let loaded = repo.load(&path).unwrap();
    println!(
        "sqlite load: {:.3}ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(loaded, document);
    let start = Instant::now();
    let layout = LayoutEngine::compute(&loaded, &LayoutHints::default()).unwrap();
    println!("layout: {:.3}ms", start.elapsed().as_secs_f64() * 1000.0);
    let start = Instant::now();
    let builder = SceneBuilder::new(&layout);
    println!(
        "bulk indexes: {:.3}ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    let mut viewport = central_viewport();
    for _ in 0..30 {
        black_box(builder.build(&viewport, &[]));
    }
    let mut samples = Vec::with_capacity(300);
    let mut max_nodes = 0;
    let mut max_edges = 0;
    for i in 0..300 {
        viewport.pan.x = central_viewport().pan.x + i as f32 * 2.0;
        let start = Instant::now();
        let scene = black_box(builder.build(&viewport, &[]));
        samples.push(start.elapsed());
        max_nodes = max_nodes.max(scene.nodes.len());
        max_edges = max_edges.max(scene.edges.len());
    }
    let p95 = report("scene builds", &mut samples);
    println!(
        "rows: max_nodes={max_nodes} max_edges={max_edges} index_rebuilds={}",
        builder.index_rebuilds()
    );
    assert!(max_nodes <= 400);
    assert_eq!(builder.index_rebuilds(), 1);
    assert!(
        p95 <= Duration::from_millis(33),
        "scene p95 exceeds provisional baseline gate"
    );

    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    controller.set_canvas_viewport(central_viewport());
    let builds = controller.canvas_scene_builds();
    let indexes = controller.canvas_index_builds();
    let changes = Box::pin(i_slint_core::model::ModelChangeListenerContainer::<Changes>::default());
    let edge_changes =
        Box::pin(i_slint_core::model::ModelChangeListenerContainer::<Changes>::default());
    window
        .get_canvas_people()
        .model_tracker()
        .attach_peer(changes.as_ref().model_peer());
    window
        .get_canvas_edges()
        .model_tracker()
        .attach_peer(edge_changes.as_ref().model_peer());
    let mut samples = Vec::with_capacity(300);
    for i in 0..300 {
        let mut v = central_viewport();
        v.pan.x += i as f32 * 2.0;
        let start = Instant::now();
        controller.set_canvas_viewport(v);
        samples.push(start.elapsed());
    }
    report(
        "buffered pan including model publication (not frames)",
        &mut samples,
    );
    println!(
        "published rows: people={} edges={} culls_delta={} indexes_delta={}",
        window.get_canvas_people().row_count(),
        window.get_canvas_edges().row_count(),
        controller.canvas_scene_builds() - builds,
        controller.canvas_index_builds() - indexes
    );
    println!(
        "buffered pan model notifications: people_rows={} edge_rows={} structural={} resets={}",
        changes.rows.get(),
        edge_changes.rows.get(),
        changes.structural.get() + edge_changes.structural.get(),
        changes.resets.get() + edge_changes.resets.get()
    );
    assert!(changes.rows.get() > 0);
    assert!(edge_changes.rows.get() > 0);
    assert_eq!(changes.structural.get(), 0);
    assert_eq!(changes.resets.get(), 0);
    assert_eq!(edge_changes.structural.get(), 0);
    assert_eq!(edge_changes.resets.get(), 0);
    assert_eq!(controller.canvas_index_builds(), indexes);
    assert_eq!(controller.canvas_scene_builds(), builds);
    assert!(window.get_canvas_people().row_count() <= 400);

    let targets: Vec<_> = window
        .get_canvas_people()
        .iter()
        .filter(|p| p.x >= 0.0 && p.x < 1700.0 && p.y >= 40.0 && p.y < 900.0)
        .take(2)
        .collect();
    assert_eq!(targets.len(), 2);
    let mut samples = Vec::with_capacity(100);
    for i in 0..100 {
        let row = &targets[i % 2];
        let start = Instant::now();
        window.invoke_canvas_clicked(row.x + 10.0, row.y + 10.0, false, 1);
        samples.push(start.elapsed());
        assert_eq!(controller.selected_person(), Some(row.id.parse().unwrap()));
    }
    report("selection including inspector/model sync", &mut samples);
    use slint::language::{PointerEvent, PointerEventButton as Button, PointerEventKind as Kind};
    let target = &targets[1];
    let target_id = target.id.parse().unwrap();
    let original = controller.relationship_document().persons[&target_id].position;
    let mut samples = Vec::with_capacity(100);
    for i in 0..100 {
        let offset = if i % 2 == 0 { 0.0 } else { 10.0 };
        let delta = if i % 2 == 0 { 10.0 } else { -10.0 };
        let start = Instant::now();
        for (kind, dx) in [
            (Kind::Down, offset),
            (Kind::Move, offset + delta),
            (Kind::Up, offset + delta),
        ] {
            let mut event = PointerEvent::default();
            event.button = Button::Left;
            event.kind = kind;
            window.invoke_canvas_pointer(event, target.x + 10.0 + dx, target.y + 10.0);
        }
        samples.push(start.elapsed());
        if i == 0 {
            assert_eq!(
                controller.relationship_document().persons[&target_id].position,
                family_tree_creator::domain::geometry::Point {
                    x: original.x + 10.0,
                    y: original.y
                }
            );
        }
    }
    report(
        "drag down/move/up including commit/model sync",
        &mut samples,
    );
    assert_eq!(controller.canvas_index_builds(), indexes);
    assert_eq!(
        controller.relationship_document().persons[&target_id].position,
        original
    );
    assert!(controller.is_dirty());
}

#[derive(Default)]
struct Changes {
    rows: std::cell::Cell<usize>,
    structural: std::cell::Cell<usize>,
    resets: std::cell::Cell<usize>,
}
impl i_slint_core::model::ModelChangeListener for Changes {
    fn row_changed(self: std::pin::Pin<&Self>, _: usize) {
        self.rows.set(self.rows.get() + 1);
    }
    fn row_added(self: std::pin::Pin<&Self>, _: usize, _: usize) {
        self.structural.set(self.structural.get() + 1);
    }
    fn row_removed(self: std::pin::Pin<&Self>, _: usize, _: usize) {
        self.structural.set(self.structural.get() + 1);
    }
    fn reset(self: std::pin::Pin<&Self>) {
        self.resets.set(self.resets.get() + 1);
    }
}
