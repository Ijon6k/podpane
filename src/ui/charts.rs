//! Hand-drawn charts rendered through `gpui::canvas` / `PathBuilder`.
//!
//! No WebView, no DOM: every frame is painted by GPUI's native renderer, which
//! keeps the dashboard at display refresh rate.

use gpui_kit::prelude::*;
use gpui_kit::{
    canvas, div, linear_color_stop, linear_gradient, point, px, relative, AnyElement, App, Bounds,
    Hsla, IntoElement, PathBuilder, Pixels, Styled, Window,
};

use crate::theme;

// ---------------------------------------------------------------------------
// Area chart (CPU)
// ---------------------------------------------------------------------------

/// Filled area + stroke over `values`, normalised against `max`.
pub fn area_chart(values: Vec<f32>, max: f32, stroke: Hsla, fill: Hsla, height: f32) -> AnyElement {
    let values = if values.len() < 2 {
        vec![0.0, 0.0]
    } else {
        values
    };

    canvas(
        |_bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut App| {},
        move |bounds: Bounds<Pixels>, _state: (), window: &mut Window, _cx: &mut App| {
            let x0 = bounds.origin.x.as_f32();
            let y0 = bounds.origin.y.as_f32();
            let w = bounds.size.width.as_f32();
            let h = bounds.size.height.as_f32();

            let pad_top = 3.0;
            let pad_bottom = 2.0;
            let plot_h = (h - pad_top - pad_bottom).max(1.0);
            let bottom = y0 + h - pad_bottom;
            let max = if max <= 0.0 { 1.0 } else { max };

            let n = values.len();
            let step = w / (n as f32 - 1.0);
            let points: Vec<_> = values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = x0 + step * i as f32;
                    let norm = (v / max).clamp(0.0, 1.0);
                    let y = y0 + pad_top + plot_h * (1.0 - norm);
                    point(px(x), px(y))
                })
                .collect();

            let mut area = PathBuilder::fill();
            area.move_to(point(px(x0), px(bottom)));
            for p in &points {
                area.line_to(*p);
            }
            area.line_to(point(px(x0 + w), px(bottom)));
            area.line_to(point(px(x0), px(bottom)));

            if let Ok(path) = area.build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        90.0,
                        linear_color_stop(fill.opacity(0.50), 0.0),
                        linear_color_stop(fill.opacity(0.02), 1.0),
                    ),
                );
            }

            let mut line = PathBuilder::stroke(px(1.4));
            line.move_to(points[0]);
            for p in points.iter().skip(1) {
                line.line_to(*p);
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, stroke);
            }
        },
    )
    .h(px(height))
    .w_full()
    .into_any_element()
}

// ---------------------------------------------------------------------------
// Dual layer stacked area (Memory)
// ---------------------------------------------------------------------------

/// Two stacked bands: host usage at the bottom, engine usage above it.
pub fn stacked_area_chart(
    host: Vec<f32>,
    engine: Vec<f32>,
    max: f32,
    host_color: Hsla,
    engine_color: Hsla,
    height: f32,
) -> AnyElement {
    let n = host.len().max(engine.len()).max(2);
    let host = resize(&host, n);
    let engine = resize(&engine, n);

    canvas(
        |_bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut App| {},
        move |bounds: Bounds<Pixels>, _state: (), window: &mut Window, _cx: &mut App| {
            let x0 = bounds.origin.x.as_f32();
            let y0 = bounds.origin.y.as_f32();
            let w = bounds.size.width.as_f32();
            let h = bounds.size.height.as_f32();

            let pad_top = 3.0;
            let pad_bottom = 2.0;
            let plot_h = (h - pad_top - pad_bottom).max(1.0);
            let bottom = y0 + h - pad_bottom;
            let max = if max <= 0.0 { 1.0 } else { max };
            let step = w / (n as f32 - 1.0);

            let mut host_pts = Vec::with_capacity(n);
            let mut top_pts = Vec::with_capacity(n);
            for i in 0..n {
                let x = x0 + step * i as f32;
                let host_v = (host[i] / max).clamp(0.0, 1.0);
                let engine_v = (engine[i] / max).clamp(0.0, 1.0);
                host_pts.push(point(px(x), px(y0 + pad_top + plot_h * (1.0 - host_v))));
                let stacked = (host_v + engine_v).clamp(0.0, 1.0);
                top_pts.push(point(px(x), px(y0 + pad_top + plot_h * (1.0 - stacked))));
            }

            // Host band: baseline -> host line.
            let mut host_area = PathBuilder::fill();
            host_area.move_to(point(px(x0), px(bottom)));
            for p in &host_pts {
                host_area.line_to(*p);
            }
            host_area.line_to(point(px(x0 + w), px(bottom)));
            host_area.line_to(point(px(x0), px(bottom)));
            if let Ok(path) = host_area.build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        90.0,
                        linear_color_stop(host_color.opacity(0.55), 0.0),
                        linear_color_stop(host_color.opacity(0.10), 1.0),
                    ),
                );
            }

            // Engine band: host line -> stacked top line.
            let mut engine_area = PathBuilder::fill();
            engine_area.move_to(host_pts[0]);
            for p in host_pts.iter().skip(1) {
                engine_area.line_to(*p);
            }
            for p in top_pts.iter().rev() {
                engine_area.line_to(*p);
            }
            engine_area.line_to(host_pts[0]);
            if let Ok(path) = engine_area.build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        90.0,
                        linear_color_stop(engine_color.opacity(0.65), 0.0),
                        linear_color_stop(engine_color.opacity(0.10), 1.0),
                    ),
                );
            }

            let mut host_line = PathBuilder::stroke(px(1.0));
            host_line.move_to(host_pts[0]);
            for p in host_pts.iter().skip(1) {
                host_line.line_to(*p);
            }
            if let Ok(path) = host_line.build() {
                window.paint_path(path, host_color.opacity(0.85));
            }

            let mut top_line = PathBuilder::stroke(px(1.2));
            top_line.move_to(top_pts[0]);
            for p in top_pts.iter().skip(1) {
                top_line.line_to(*p);
            }
            if let Ok(path) = top_line.build() {
                window.paint_path(path, engine_color);
            }
        },
    )
    .h(px(height))
    .w_full()
    .into_any_element()
}

fn resize(values: &[f32], len: usize) -> Vec<f32> {
    if values.len() == len {
        return values.to_vec();
    }
    (0..len)
        .map(|i| {
            let ix = ((i as f32 / len.max(1) as f32) * values.len() as f32) as usize;
            *values
                .get(ix.min(values.len().saturating_sub(1)))
                .unwrap_or(&0.0)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Segmented horizontal bar (Storage / Disk allocation)
// ---------------------------------------------------------------------------

/// Proportional bar. `segments` are `(fraction, color)`, fractions are of the
/// full track width (0.0 - 1.0). The track itself is `#1E222D`.
pub fn segmented_bar(segments: Vec<(f32, u32)>, height: f32) -> AnyElement {
    let mut row = div()
        .flex()
        .w_full()
        .h(px(height))
        .rounded(px(height / 2.0))
        .overflow_hidden()
        .bg(theme::c(theme::ACTIVE));

    for (fraction, hex) in segments {
        if fraction <= 0.0 {
            continue;
        }
        row = row.child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0.0, 1.0)))
                .bg(theme::c(hex)),
        );
    }

    row.into_any_element()
}

/// Six squares showing workload state at a glance.
pub fn workload_squares(running: usize, total: usize) -> AnyElement {
    let mut row = div().flex().items_center().gap_1();

    for i in 0..total {
        let color = if i < running {
            theme::c(theme::GREEN)
        } else {
            theme::c(0x232733)
        };
        row = row.child(div().w(px(22.)).h(px(18.)).rounded(px(4.)).bg(color));
    }

    row.into_any_element()
}
