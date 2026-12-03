//! The tray's ear in its three states.
#![cfg(target_os = "linux")]

use audiocurve_app::platform::TrayIconState;
use audiocurve_app::platform::linux::icons::pixmap;

fn opaque(p: &[u8]) -> Vec<bool> {
    p.as_chunks::<4>().0.iter().map(|px| px[0] > 128).collect()
}

#[test]
fn the_three_states_differ_and_the_filled_ear_has_no_holes() {
    let [a, i, p] = [
        TrayIconState::Active,
        TrayIconState::Inactive,
        TrayIconState::Problem,
    ]
    .map(|s| opaque(&pixmap(s, 22)));
    assert!(a != i && i != p && a != p);
    // No row of the filled ear has a gap between its first and last opaque pixel: at 22 px a
    // cut-out reads as a slash.
    for row in a.chunks(22) {
        let on: Vec<usize> = (0..22).filter(|&x| row[x]).collect();
        if let (Some(f), Some(l)) = (on.first(), on.last()) {
            assert!(
                (*f..=*l).all(|x| row[x]),
                "a hole in the filled ear: {row:?}"
            );
        }
    }
}
