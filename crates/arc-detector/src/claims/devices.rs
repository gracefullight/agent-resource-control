//! Emulator and simulator claims (TRF-017 item 3). A key is the device's
//! UDID (uppercased when it has the UDID shape), adb serial or AVD name.
use super::Claims;
use crate::admission_facts::ResourceKind;

/// `xcrun simctl` verbs whose next word is a device.
const SIMCTL_DEVICE_VERBS: &[&str] = &[
    "boot",
    "shutdown",
    "erase",
    "install",
    "uninstall",
    "launch",
    "terminate",
    "spawn",
    "openurl",
    "addmedia",
    "get_app_container",
    "push",
    "io",
    "keychain",
    "status_bar",
    "ui",
    "location",
    "pbcopy",
    "pbpaste",
];

fn udid_shape(value: &str) -> bool {
    let groups: Vec<&str> = value.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A device key, or `None` for an empty, placeholder (`booted`, `all`) or
/// non-printable value.
pub(super) fn device(value: &str) -> Option<String> {
    if value.is_empty()
        || matches!(value, "booted" | "all")
        || !value
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'@' | b','))
    {
        return None;
    }
    Some(if udid_shape(value) {
        value.to_ascii_uppercase()
    } else {
        value.to_owned()
    })
}

/// The value after `flag` (`flag V`, or `flag=V` when `joined`).
fn values<'a>(args: &'a [&'a str], flags: &'a [&'a str]) -> impl Iterator<Item = &'a str> + 'a {
    let mut iter = args.iter();
    std::iter::from_fn(move || {
        while let Some(word) = iter.next() {
            if flags.contains(word) {
                return Some(iter.next().copied().unwrap_or(""));
            }
            if let Some(value) = flags.iter().find_map(|flag| {
                flag.starts_with("--")
                    .then(|| word.strip_prefix(flag)?.strip_prefix('='))
                    .flatten()
            }) {
                return Some(value);
            }
        }
        None
    })
}

pub(super) fn from_argv(command: Option<(&str, &[&str])>, claims: &mut Claims) {
    let Some((name, args)) = command else {
        return;
    };
    let mut push = |value: &str| {
        if let Some(key) = device(value) {
            claims.push(ResourceKind::Device, key);
        }
    };
    match name {
        "xcodebuild" => {
            for destination in values(args, &["-destination"]) {
                for pair in destination.split(',') {
                    if let Some(id) = pair.trim().strip_prefix("id=") {
                        push(id);
                    }
                }
            }
        }
        "xcrun" => {
            if let ["simctl", verb, device, ..] = args {
                if SIMCTL_DEVICE_VERBS.contains(verb) {
                    push(device);
                }
            }
        }
        "simctl" => {
            if let [verb, device, ..] = args {
                if SIMCTL_DEVICE_VERBS.contains(verb) {
                    push(device);
                }
            }
        }
        "adb" => values(args, &["-s"]).for_each(push),
        "flutter" => values(args, &["-d", "--device-id"]).for_each(push),
        "emulator" => {
            values(args, &["-avd"]).for_each(&mut push);
            if let Some(name) = args.iter().find_map(|word| word.strip_prefix('@')) {
                push(name);
            }
        }
        _ => {}
    }
}
