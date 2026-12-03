//! The tray's ear in its three states, drawn as ARGB32 pixmaps (StatusNotifier's format:
//! big-endian A, R, G, B per pixel). Filled while processing, an outline while paused or
//! starting, and crossed out when off or failed, as on the Mac.

use crate::platform::TrayIconState;

/// Light grey: readable on the dark panels the StatusNotifier hosts use.
const INK: [u8; 3] = [0xe8, 0xe8, 0xe8];
/// Samples per pixel side, for smooth edges.
const SS: usize = 4;

/// Coverage of the point (x, y), in a unit square with y down.
fn coverage(state: TrayIconState, x: f32, y: f32) -> bool {
    // The ear's shell: an egg, wider at the top.
    let (cx, cy) = (0.52, 0.47);
    let (dx, dy) = (x - cx, y - cy);
    let rx = if dy < 0.0 { 0.30 } else { 0.25 };
    let shell = (dx / rx).powi(2) + (dy / 0.40).powi(2);
    // The opening on the lower left, where the shell curls in.
    let opening = x < 0.46 && y > 0.52;
    let line: f32 = 0.085;
    let outline = (0.58..=1.0).contains(&shell) && !opening;
    // The curl inside: a small arc and the lobe.
    let (ix, iy) = (x - 0.55, y - 0.42);
    let inner = (ix / 0.11).powi(2) + (iy / 0.14).powi(2);
    let curl = (0.45..=1.0).contains(&inner) && !(ix < 0.0 && iy > 0.0);
    let lobe = (x - 0.43).powi(2) + (y - 0.80).powi(2) < (line * 0.8).powi(2);
    let filled = shell < 1.0 && !opening;
    // The filled ear has no inner detail: at 22 px a cut-out reads as a slash.
    let ear = match state {
        TrayIconState::Active => filled,
        TrayIconState::Inactive => outline || curl || lobe,
        TrayIconState::Problem => outline || lobe,
    };
    let slash =
        state == TrayIconState::Problem && (x - y).abs() < line * 0.75 && (0.12..0.88).contains(&x);
    // A dark gap either side of the slash so it reads against the outline.
    let gap = state == TrayIconState::Problem && (x - y).abs() < line * 1.6 && !slash;
    (ear && !gap) || slash
}

/// The icon at `size` × `size` pixels.
pub fn pixmap(state: TrayIconState, size: usize) -> Vec<u8> {
    let mut data = vec![0u8; size * size * 4];
    for py in 0..size {
        for px in 0..size {
            let mut hits = 0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    hits += usize::from(coverage(state, x, y));
                }
            }
            let i = (py * size + px) * 4;
            data[i] = (hits * 255 / (SS * SS)) as u8;
            data[i + 1..i + 4].copy_from_slice(&INK);
        }
    }
    data
}
