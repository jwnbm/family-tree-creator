//! Native rendering gate. This must run alone on an interactive desktop.
#[path = "support/large_fixture.rs"]
mod large_fixture;

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession},
    domain::geometry::Size,
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, MainWindow},
};
use slint::{ComponentHandle, Model, RenderingState};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Frames {
    start: Option<Instant>,
    last: Option<Instant>,
    before: Option<Instant>,
    intervals: Vec<Duration>,
    render_times: Vec<Duration>,
    count: usize,
    graphics: String,
}

fn validate_render_workload_size(size: Size) -> Result<(), String> {
    // Allow only logical-pixel rounding, not a smaller rendering workload.
    if (size.width - 1920.0).abs() <= 1.0 && (size.height - 1080.0).abs() <= 1.0 {
        Ok(())
    } else {
        Err(format!(
            "actual canvas {size:?} is not approximately 1920x1080 (tolerance 1 logical pixel)"
        ))
    }
}

#[test]
fn render_workload_size_rejects_smaller_actual_canvas() {
    for (width, height, valid) in [
        (1920.0, 1080.0, true),
        (1919.5, 1080.5, true),
        (1280.0, 720.0, false),
        (1920.0, 900.0, false),
        (1920.0, 1060.0, false),
        (1600.0, 1080.0, false),
        (f32::NAN, 1080.0, false),
    ] {
        assert_eq!(
            validate_render_workload_size(Size { width, height }).is_ok(),
            valid,
            "actual canvas {width}x{height}"
        );
    }
}

fn percentiles(label: &str, values: &mut [Duration]) {
    assert!(!values.is_empty(), "no {label}; rendering gate is blocked");
    values.sort_unstable();
    println!(
        "{label}: n={} median={:.3}ms p95={:.3}ms",
        values.len(),
        values[values.len() / 2].as_secs_f64() * 1000.0,
        values[(values.len() * 95).div_ceil(100) - 1].as_secs_f64() * 1000.0
    );
}

#[test]
#[ignore = "opens a real native window for an 11-second scripted pan; run this test alone"]
fn rendered_pan_5000() {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("femtovg".into())
        .select()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("render-performance.sqlite");
    let repo = SqliteDocumentRepository::new();
    repo.save(&path, &large_fixture::large_document(5000, 10000))
        .unwrap();
    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    // This native backend also reserves 20px for the menu, besides the
    // 30px + 44px headers and 28px status bar. Validate the resulting canvas
    // after layout rather than treating this request as the measured size.
    window
        .window()
        .set_size(slint::LogicalSize::new(2650.0, 1202.0));
    controller.set_canvas_viewport(large_fixture::central_viewport());
    let frames = Rc::new(RefCell::new(Frames::default()));
    let notifier_frames = frames.clone();
    window
        .window()
        .set_rendering_notifier(move |state, graphics| {
            let now = Instant::now();
            let mut frames = notifier_frames.borrow_mut();
            frames.graphics = format!("{graphics:?}");
            if let Some(start) = frames.start
                && now.duration_since(start) <= Duration::from_secs(10)
            {
                match state {
                    RenderingState::BeforeRendering => frames.before = Some(now),
                    RenderingState::AfterRendering => {
                        frames.count += 1;
                        if let Some(last) = frames.last.replace(now) {
                            frames.intervals.push(now.duration_since(last));
                        }
                        if let Some(before) = frames.before.take() {
                            frames.render_times.push(now.duration_since(before));
                        }
                    }
                    _ => {}
                }
            }
        })
        .expect("native renderer must support rendering notifications");
    window.show().unwrap();
    println!(
        "render harness pid={} backend=winit renderer=femtovg profile={} scale={} logical_window={:?} initial_requested_viewport={:?}",
        std::process::id(),
        if cfg!(debug_assertions) {
            "dev"
        } else {
            "release"
        },
        window.window().scale_factor(),
        window
            .window()
            .size()
            .to_logical(window.window().scale_factor()),
        controller.canvas_viewport().size
    );
    let start = Instant::now();
    let timer = slint::Timer::default();
    let tick_controller = controller.clone();
    let tick_frames = frames.clone();
    let tick_window = window.as_weak();
    let indexes = controller.canvas_index_builds();
    let culls = controller.canvas_scene_builds();
    let max_nodes = Rc::new(std::cell::Cell::new(0usize));
    let nodes = max_nodes.clone();
    let workload_failure = Rc::new(RefCell::new(None::<String>));
    let tick_failure = workload_failure.clone();
    let measured_ticks = Rc::new(std::cell::Cell::new(0usize));
    let ticks = measured_ticks.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(8),
        move || {
            let elapsed = start.elapsed();
            let mut viewport = tick_controller.canvas_viewport();
            if elapsed >= Duration::from_secs(1) {
                if let Err(error) = validate_render_workload_size(viewport.size) {
                    *tick_failure.borrow_mut() = Some(error);
                    // Quit first; asserting inside a callback could strand the native loop.
                    let _ = slint::quit_event_loop();
                    return;
                }
                ticks.set(ticks.get() + 1);
            }
            if tick_frames
                .borrow()
                .start
                .is_some_and(|start| start.elapsed() >= Duration::from_secs(10))
            {
                let _ = slint::quit_event_loop();
                return;
            }
            if elapsed >= Duration::from_secs(1) && tick_frames.borrow().start.is_none() {
                println!("sampling_start_actual_canvas={:?}", viewport.size);
                tick_frames.borrow_mut().start = Some(Instant::now());
            }
            let phase = elapsed.as_secs_f32() * std::f32::consts::TAU / 5.0;
            viewport.pan.x = large_fixture::central_viewport().pan.x + phase.sin() * 2400.0;
            viewport.pan.y = large_fixture::central_viewport().pan.y + phase.cos() * 600.0;
            tick_controller.set_canvas_viewport(viewport);
            if let Some(window) = tick_window.upgrade() {
                nodes.set(nodes.get().max(window.get_canvas_people().row_count()));
                window.window().request_redraw();
            }
        },
    );
    slint::run_event_loop().unwrap();
    timer.stop();
    window.hide().unwrap();
    let actual_size = controller.canvas_viewport().size;
    println!(
        "sampling_final_actual_canvas={actual_size:?} checked_ticks={} workload_failure={:?}",
        measured_ticks.get(),
        workload_failure.borrow()
    );
    assert!(
        workload_failure.borrow().is_none(),
        "native rendering workload invalid: {:?}",
        workload_failure.borrow()
    );
    validate_render_workload_size(actual_size).expect("final actual rendering workload");
    let mut frames = frames.borrow_mut();
    let fps = frames.count as f64 / 10.0;
    println!(
        "native AfterRendering callbacks: frames={} duration=10s fps={fps:.2} graphics={} max_nodes={} culls_delta={} indexes_delta={}",
        frames.count,
        frames.graphics,
        max_nodes.get(),
        controller.canvas_scene_builds() - culls,
        controller.canvas_index_builds() - indexes
    );
    percentiles(
        "rendered frame intervals (includes scheduling/presentation gaps)",
        &mut frames.intervals,
    );
    percentiles(
        "BeforeRendering to AfterRendering (excludes buffer swap)",
        &mut frames.render_times,
    );
    assert_eq!(controller.canvas_index_builds(), indexes);
    assert!(max_nodes.get() <= 400);
    assert!(
        fps >= 30.0,
        "native rendered FPS below 30 on provisional baseline"
    );
}
