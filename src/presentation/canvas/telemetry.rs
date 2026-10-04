//! Opt-in dev-build rendering diagnostics. Notification intervals are not scene times.
use std::time::Instant;

pub fn attach(window: &slint::Window) -> Result<(), slint::SetRenderingNotifierError> {
    let mut last = None;
    let mut samples = Vec::with_capacity(120);
    window.set_rendering_notifier(move |state, graphics| {
        if let slint::RenderingState::AfterRendering = state {
            let now = Instant::now();
            if let Some(previous) = last.replace(now) {
                samples.push(now.duration_since(previous).as_secs_f64() * 1000.0);
            }
            if samples.len() == 120 {
                samples.sort_by(f64::total_cmp);
                tracing::debug!(target: "canvas", renderer = ?graphics, median_ms = samples[60], p95_ms = samples[113], "rendered frame notification intervals");
                samples.clear();
            }
        }
    })
}
