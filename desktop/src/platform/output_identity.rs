//! How a Linux output is identified and named. Pure, so it is tested everywhere.
//!
//! An output is a device plus the port it plays through (speakers and headphones are two
//! routes of one card). Bluetooth headsets are one output whatever profile they are in: the
//! route changes between A2DP and HFP, the device does not.

pub struct DeviceRef<'a> {
    /// `device.name`, such as `alsa_card.pci-0000_00_03.0`.
    pub name: &'a str,
    pub description: &'a str,
    /// `device.api`, such as `alsa` or `bluez5`.
    pub api: &'a str,
}

pub struct RouteRef<'a> {
    /// The route's `name`, such as `analog-output-speaker`.
    pub name: &'a str,
    pub description: &'a str,
}

/// The stable uid profiles are saved under.
pub fn output_uid(dev: &DeviceRef, route: Option<&RouteRef>) -> String {
    match route {
        Some(r) if dev.api != "bluez5" => format!("{}#{}", dev.name, r.name),
        _ => dev.name.to_owned(),
    }
}

/// The port's name when the device has several output routes, otherwise the device's.
pub fn output_name(dev: &DeviceRef, route: Option<&RouteRef>, output_routes: usize) -> String {
    match route {
        Some(r) if output_routes > 1 && !r.description.is_empty() => r.description.to_owned(),
        _ => dev.description.to_owned(),
    }
}

/// The rate an output plays at: its sink's `audio.rate` when it says, else the rate of a
/// Bluetooth headset codec (`api.bluez5.codec`: CVSD 8 kHz, mSBC 16 kHz), else PipeWire's
/// default 48 kHz.
pub fn output_rate(audio_rate: Option<u32>, bluez_codec: Option<&str>) -> f64 {
    if let Some(r) = audio_rate.filter(|r| *r > 0) {
        return f64::from(r);
    }
    match bluez_codec {
        Some("cvsd") => 8_000.0,
        Some("msbc") => 16_000.0,
        _ => 48_000.0,
    }
}
