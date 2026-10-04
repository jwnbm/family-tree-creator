//! Native rendering gate. This must run alone on an interactive desktop.
#[path = "support/large_fixture.rs"]
mod large_fixture;

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession},
    domain::geometry::{Point, Size},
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
    end: Option<Instant>,
    last: Option<Instant>,
    before: Option<Instant>,
    intervals: Vec<Duration>,
    render_times: Vec<Duration>,
    count: usize,
    graphics: String,
}

fn zoom_profile(seconds: f64) -> Result<f32, String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("zoom profile requires finite nonnegative elapsed seconds".into());
    }
    let phase = seconds.rem_euclid(5.0) / 2.5;
    let triangle = if phase <= 1.0 { phase } else { 2.0 - phase };
    Ok((0.3 * 10.0f64.powf(triangle)) as f32)
}

fn zoom_wheel_delta(current: f32, target: f32) -> Result<f32, String> {
    if !current.is_finite() || !target.is_finite() || current <= 0.0 || target <= 0.0 {
        return Err("zoom wheel mapping requires finite positive zoom values".into());
    }
    Ok((600.0 * (f64::from(target) / f64::from(current)).ln()) as f32)
}

fn apply_zoom_sample(
    window: &MainWindow,
    controller: &AppController<SqliteDocumentRepository>,
    target: f32,
) -> Result<(), String> {
    let dy = zoom_wheel_delta(controller.canvas_viewport().zoom, target)?;
    let pointer = Point { x: 960.0, y: 540.0 };
    let anchor = controller.canvas_viewport().screen_to_world(pointer);
    window.invoke_canvas_wheel(960.0, 540.0, 0.0, dy, true);
    let viewport = controller.canvas_viewport();
    let actual = viewport.screen_to_world(pointer);
    if (viewport.zoom - target).abs() > 0.0001
        || (actual.x - anchor.x).abs() > 0.05
        || (actual.y - anchor.y).abs() > 0.05
    {
        return Err(format!(
            "bound Ctrl-wheel did not reach target {target} preserving center: {viewport:?}"
        ));
    }
    Ok(())
}

#[test]
fn zoom_profile_sweeps_endpoints_and_logarithmic_midpoints() {
    for (seconds, expected) in [
        (0.0, 0.3),
        (1.25, 0.9486833),
        (2.5, 3.0),
        (3.75, 0.9486833),
        (5.0, 0.3),
        (7.5, 3.0),
        (10.0, 0.3),
    ] {
        assert!((zoom_profile(seconds).unwrap() - expected).abs() < 0.00001);
    }
}

#[test]
fn zoom_profile_and_wheel_mapping_reject_invalid_inputs() {
    for seconds in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(zoom_profile(seconds).is_err());
    }
    for (current, target) in [
        (f32::NAN, 1.0),
        (1.0, f32::INFINITY),
        (0.0, 1.0),
        (1.0, -0.3),
    ] {
        assert!(zoom_wheel_delta(current, target).is_err());
    }
}

#[test]
fn zoom_samples_use_bound_ctrl_wheel_and_preserve_pointer_world_point() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zoom-callback.sqlite");
    let repo = SqliteDocumentRepository::new();
    repo.save(&path, &large_fixture::large_document(2, 1))
        .unwrap();
    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    controller.set_canvas_viewport(large_fixture::central_viewport());
    let pointer = Point { x: 960.0, y: 540.0 };
    let anchor = controller.canvas_viewport().screen_to_world(pointer);
    for target in [0.3, 3.0, 0.3] {
        apply_zoom_sample(&window, &controller, target).unwrap();
        let viewport = controller.canvas_viewport();
        assert!((viewport.zoom - target).abs() < 0.00001);
        let actual = viewport.screen_to_world(pointer);
        assert!((actual.x - anchor.x).abs() < 0.01);
        assert!((actual.y - anchor.y).abs() < 0.01);
    }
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
    run_native(NativeWorkload::Pan);
}

#[test]
#[ignore = "opens a real native window for an 11-second Ctrl-wheel zoom; run this test alone"]
fn rendered_zoom_5000() {
    run_native(NativeWorkload::Zoom);
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum NativeWorkload {
    Pan,
    Zoom,
}

#[derive(Default)]
struct ZoomObservations {
    min: Option<f32>,
    max: f32,
    last_band: Option<usize>,
    band_ticks: [usize; 3],
    crossings: usize,
}

impl ZoomObservations {
    fn record(&mut self, zoom: f32) {
        self.min = Some(self.min.map_or(zoom, |min| min.min(zoom)));
        self.max = self.max.max(zoom);
        let band = if zoom < 0.5 {
            0
        } else if zoom < 1.5 {
            1
        } else {
            2
        };
        self.band_ticks[band] += 1;
        if self
            .last_band
            .replace(band)
            .is_some_and(|last| last != band)
        {
            self.crossings += 1;
        }
    }
}

fn run_native(workload: NativeWorkload) {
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
                && frames.end.is_none()
                && (workload == NativeWorkload::Zoom
                    || now.duration_since(start) <= Duration::from_secs(10))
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
        "render harness workload={workload:?} pid={} backend=winit renderer=femtovg profile={} scale={} logical_window={:?} initial_controller_viewport_before_loop={:?}",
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
    let zoom_observations = Rc::new(RefCell::new(ZoomObservations::default()));
    let tick_zoom = zoom_observations.clone();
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
                tick_frames.borrow_mut().end = Some(Instant::now());
                let _ = slint::quit_event_loop();
                return;
            }
            if elapsed >= Duration::from_secs(1) && tick_frames.borrow().start.is_none() {
                println!("sampling_start_actual_canvas={:?}", viewport.size);
                tick_frames.borrow_mut().start = Some(Instant::now());
            }
            if let Some(window) = tick_window.upgrade() {
                match workload {
                    NativeWorkload::Pan => {
                        let phase = elapsed.as_secs_f32() * std::f32::consts::TAU / 5.0;
                        viewport.pan.x =
                            large_fixture::central_viewport().pan.x + phase.sin() * 2400.0;
                        viewport.pan.y =
                            large_fixture::central_viewport().pan.y + phase.cos() * 600.0;
                        tick_controller.set_canvas_viewport(viewport);
                    }
                    NativeWorkload::Zoom => {
                        let seconds = tick_frames
                            .borrow()
                            .start
                            .map_or(elapsed.as_secs_f64(), |start| start.elapsed().as_secs_f64());
                        let result = zoom_profile(seconds).and_then(|target| {
                            apply_zoom_sample(&window, &tick_controller, target)
                        });
                        if let Err(error) = result {
                            *tick_failure.borrow_mut() = Some(error);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if tick_frames.borrow().start.is_some() {
                            tick_zoom
                                .borrow_mut()
                                .record(tick_controller.canvas_viewport().zoom);
                        }
                    }
                }
                if workload == NativeWorkload::Pan || tick_frames.borrow().start.is_some() {
                    nodes.set(nodes.get().max(window.get_canvas_people().row_count()));
                }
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
    let duration = if workload == NativeWorkload::Zoom {
        frames
            .end
            .unwrap()
            .duration_since(frames.start.unwrap())
            .as_secs_f64()
    } else {
        10.0
    };
    let fps = frames.count as f64 / duration;
    println!(
        "native AfterRendering callbacks workload={workload:?}: frames={} duration={duration:.6}s fps={fps:.2} graphics={} max_nodes={} culls_delta={} indexes_delta={}",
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
    if workload == NativeWorkload::Pan {
        assert!(max_nodes.get() <= 400);
    } else {
        let zoom = zoom_observations.borrow();
        println!(
            "measured zoom: min={:?} max={} distant/medium/near_ticks={:?} LOD_crossings={} final_zoom={}",
            zoom.min,
            zoom.max,
            zoom.band_ticks,
            zoom.crossings,
            controller.canvas_viewport().zoom
        );
        assert!(duration >= 10.0);
        assert!(zoom.min.is_some_and(|min| min <= 0.31));
        assert!(zoom.max >= 2.9);
        assert!(zoom.band_ticks.iter().all(|ticks| *ticks > 0));
        assert!(
            zoom.crossings >= 8,
            "two complete LOD sweeps must be observed"
        );
    }
    assert!(
        fps >= 30.0,
        "native {workload:?} rendered FPS below 30 on provisional baseline"
    );
}
