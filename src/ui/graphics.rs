use super::*;
use gpui::{Animation, AnimationExt, Bounds, canvas, fill, point, size};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::sync::OnceLock;
use std::time::Duration;

struct Dot {
    x: f32,
    y: f32,
    angle: f32,
    brightness: f32,
    tint: u32,
}

fn dots(columns: usize) -> Vec<Dot> {
    let n = columns as f32;
    let center = (n - 1.) / 2.;
    let orbit = n * 0.34;
    let mut dots = Vec::new();
    for row in 0..columns {
        for col in 0..columns {
            let x = col as f32 - center;
            let y = row as f32 - center;
            let distance = x.hypot(y);
            let angle = y.atan2(x);
            let board = (angle / FRAC_PI_4).round() * FRAC_PI_4;
            let d = (x - orbit * board.cos()).hypot(y - orbit * board.sin());
            let mut coverage = (n * 0.12 + 0.5 - distance).max(n * 0.065 + 0.5 - d).min(1.);
            if (distance - orbit).abs() < 0.5 && (row + col).is_multiple_of(2) {
                coverage = coverage.max(0.25);
            }
            if coverage <= 0.12 {
                continue;
            }

            // Keep the same dot colors as Simul's app icon.
            let mut h = (row as u32 * 73_856_093) ^ (col as u32 * 19_349_663);
            h ^= h >> 13;
            h = h.wrapping_mul(0x5bd1_e995);
            h ^= h >> 15;
            let noise = (h % 10_000) as f32 / 10_000.;
            dots.push(Dot {
                x: col as f32 + 0.19,
                y: row as f32 + 0.19,
                angle,
                brightness: 0.22 + 0.6 * coverage * (0.55 + 0.45 * noise),
                tint: if noise < 0.07 { 0x73bddb } else { WHITE },
            });
        }
    }
    dots
}

pub(super) fn dot_matrix(width: f32) -> AnyElement {
    static LARGE: OnceLock<Vec<Dot>> = OnceLock::new();
    static SMALL: OnceLock<Vec<Dot>> = OnceLock::new();
    let (columns, cache) = if width > 50. {
        (48, &LARGE)
    } else {
        (24, &SMALL)
    };
    let dots = cache.get_or_init(|| dots(columns));
    let cell = px(width / columns as f32);
    let dot = cell * 0.62;
    let paint = move |phase: f32| {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for sample in dots {
                    let highlight = (sample.angle - phase * TAU).cos().max(0.).powi(10) * 0.55;
                    let origin = bounds.origin + point(cell * sample.x, cell * sample.y);
                    let color = rgb(sample.tint).alpha(sample.brightness + highlight);
                    window.paint_quad(
                        fill(Bounds::new(origin, size(dot, dot)), color).corner_radii(dot * 0.2),
                    );
                }
            },
        )
        .size_full()
    };
    let area = div().size(px(width)).flex_none();
    if columns == 24 {
        return area.child(paint(0.)).into_any_element();
    }
    // A single sweep leaves the new-session page at rest after opening.
    area.with_animation(
        "mark",
        Animation::new(Duration::from_secs_f32(TAU / 1.15)).with_max_fps(18.),
        move |area, phase| area.child(paint(phase)),
    )
    .into_any_element()
}

pub(super) fn robot(tint: u32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let color = rgb(tint);
            let area =
                |x, y, w, h| Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)));
            window.paint_quad(
                gpui::outline(area(1.5, 3.5, 10., 8.5), color, Default::default())
                    .corner_radii(px(2.5)),
            );
            for (x, y, w, h) in [
                (5.9, 1., 1.2, 3.),
                (5.5, 0.5, 2., 2.),
                (0., 6., 1.25, 3.),
                (11.75, 6., 1.25, 3.),
                (4., 6.5, 1.5, 2.5),
                (7.5, 6.5, 1.5, 2.5),
            ] {
                window.paint_quad(fill(area(x, y, w, h), color).corner_radii(px(0.75)));
            }
        },
    )
    .size(px(13.))
    .flex_none()
    .into_any_element()
}

// A side and the next quarter-circle form one quarter of a 32 pt tile.
fn edge(phase: f32) -> (f32, f32) {
    let quarter = phase.rem_euclid(1.) * 4.;
    let distance = quarter.fract() * (16. + 7. * FRAC_PI_2);
    let (x, y) = if distance <= 16. {
        (8. + distance, 1.)
    } else {
        let angle = (distance - 16.) / 7.;
        (24. + 7. * angle.sin(), 8. - 7. * angle.cos())
    };
    match quarter as u8 {
        0 => (x, y),
        1 => (32. - y, x),
        2 => (32. - x, 32. - y),
        _ => (y, 32. - x),
    }
}

pub(super) fn working_border(accent: u32, reduced_motion: bool) -> AnyElement {
    let border = div()
        .absolute()
        .inset_0()
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(accent).alpha(if reduced_motion { 0.9 } else { 0.28 }));
    if reduced_motion {
        return border.into_any_element();
    }

    border
        .with_animation(
            "activity",
            Animation::new(Duration::from_millis(1600))
                .repeat_synced()
                .with_max_fps(24.),
            move |border, phase| {
                border.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for i in 0..48 {
                                let (x, y) = edge(phase - i as f32 / 128.);
                                let origin = bounds.origin + point(px(x - 1.), px(y - 1.));
                                let color = rgb(accent).alpha((1. - i as f32 / 48.).powi(2));
                                window.paint_quad(
                                    fill(Bounds::new(origin, size(px(2.), px(2.))), color)
                                        .corner_radii(px(1.)),
                                );
                            }
                        },
                    )
                    .absolute()
                    .top(px(-1.))
                    .left(px(-1.))
                    .size(px(32.)),
                )
            },
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_stays_on_the_tile_and_wraps() {
        for n in 0..128 {
            let (x, y) = edge(n as f32 / 128.);
            assert!((1.0..=31.).contains(&x) && (1.0..=31.).contains(&y));
            assert_eq!(edge(n as f32 / 128.), edge((n - 128) as f32 / 128.));
        }
    }

    #[test]
    fn both_matrix_sizes_have_teal_and_white_dots() {
        for columns in [24, 48] {
            let samples = dots(columns);
            assert!(samples.iter().any(|dot| dot.tint == WHITE));
            assert!(samples.iter().any(|dot| dot.tint != WHITE));
        }
    }
}
