//! User-visible text that names the computer or the menu bar item, per platform. The UI asks
//! for a `Text` and gets the English source key for `tr`, so it needs no platform checks.

use crate::platform::Wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    BackgroundExplain,
    StopOtherSound,
    TurnOffOtherProcessing,
    ShowInMenuBar,
    ReopenFromIcon,
}

impl Text {
    pub const ALL: [Text; 5] = [
        Text::BackgroundExplain,
        Text::StopOtherSound,
        Text::TurnOffOtherProcessing,
        Text::ShowInMenuBar,
        Text::ReopenFromIcon,
    ];
}

/// The English source key of `t` in `w`'s wording.
pub fn source(w: Wording, t: Text) -> &'static str {
    match (w, t) {
        (Wording::Mac, Text::BackgroundExplain) => {
            "AudioCurve keeps processing what your Mac plays when its window is closed."
        }
        (Wording::Linux, Text::BackgroundExplain) => {
            "AudioCurve keeps processing what your computer plays when its window is closed."
        }
        (Wording::Mac, Text::StopOtherSound) => "Stop other sound on the Mac.",
        (Wording::Linux, Text::StopOtherSound) => "Stop other sound on the computer.",
        (Wording::Mac, Text::TurnOffOtherProcessing) => {
            "Turn off any system-wide EQ or sound enhancer, and the AudioCurve Audio Unit in other apps."
        }
        (Wording::Linux, Text::TurnOffOtherProcessing) => {
            "Turn off any system-wide EQ or sound enhancer."
        }
        (Wording::Mac, Text::ShowInMenuBar) => "Show in menu bar",
        (Wording::Linux, Text::ShowInMenuBar) => "Show in system tray",
        (Wording::Mac, Text::ReopenFromIcon) => {
            "Open AudioCurve from its app icon to get back to the window."
        }
        (Wording::Linux, Text::ReopenFromIcon) => {
            "Open AudioCurve from the application menu to get back to the window."
        }
    }
}
