use audiocurve_app::platform::output_identity::*;

const CARD: DeviceRef = DeviceRef {
    name: "alsa_card.pci-0000_00_03.0",
    description: "Built-in Audio",
    api: "alsa",
};
const BT: DeviceRef = DeviceRef {
    name: "bluez_card.AA_BB_CC_DD_EE_FF",
    description: "WH-1000XM5",
    api: "bluez5",
};

#[test]
fn a_card_output_is_the_device_and_its_route() {
    let r = RouteRef {
        name: "analog-output-lineout",
        description: "Line Out",
    };
    assert_eq!(
        output_uid(&CARD, Some(&r)),
        "alsa_card.pci-0000_00_03.0#analog-output-lineout"
    );
}

#[test]
fn bluetooth_is_one_output_whatever_the_profile() {
    let a2dp = RouteRef {
        name: "a2dp-output",
        description: "A2DP",
    };
    let hfp = RouteRef {
        name: "headset-output",
        description: "Headset",
    };
    assert_eq!(output_uid(&BT, Some(&a2dp)), "bluez_card.AA_BB_CC_DD_EE_FF");
    assert_eq!(output_uid(&BT, Some(&hfp)), output_uid(&BT, Some(&a2dp)));
}

#[test]
fn a_device_without_an_output_route_is_the_device() {
    assert_eq!(output_uid(&CARD, None), "alsa_card.pci-0000_00_03.0");
}

#[test]
fn names_say_the_port_only_when_the_card_has_several() {
    let spk = RouteRef {
        name: "analog-output-speaker",
        description: "Speakers",
    };
    assert_eq!(output_name(&CARD, Some(&spk), 2), "Speakers");
    assert_eq!(output_name(&CARD, Some(&spk), 1), "Built-in Audio");
}

#[test]
fn an_output_runs_at_its_own_rate_and_a_headset_profile_at_the_codecs() {
    // The hearing test refuses outputs below its minimum rate: an HFP headset must report
    // its 8 or 16 kHz, not the 48 kHz the tone stream is resampled from.
    assert_eq!(output_rate(Some(44_100), None), 44_100.0);
    assert_eq!(output_rate(None, Some("cvsd")), 8_000.0);
    assert_eq!(output_rate(None, Some("msbc")), 16_000.0);
    assert_eq!(output_rate(Some(16_000), Some("msbc")), 16_000.0);
    assert_eq!(output_rate(None, Some("sbc")), 48_000.0);
    assert_eq!(output_rate(None, None), 48_000.0);
}
