//! Required macOS acceptance; compile-only until all family implementations arrive.
#[cfg(not(target_os = "macos"))]
#[test]
fn required_native_platform() {
    panic!("native-tool-families acceptance requires macOS");
}
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "traffic_cli/process_cleanup.rs"]
mod cleanup;
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "support/native_fixture.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "support/mod.rs"]
mod serialization;
#[cfg(target_os = "macos")]
#[allow(dead_code, unused_imports)]
#[path = "traffic_native_tools/mod.rs"]
mod suite;

#[cfg(target_os = "macos")]
macro_rules! family {
    ($semantics:ident, $pairs:ident, $family:ident) => {
        #[test]
        fn $semantics() {
            suite::timing::family(stringify!($semantics), suite::$family::prewarm, |()| {
                suite::$family::semantics(suite::direct_read)
            });
        }
        #[test]
        fn $pairs() {
            suite::timing::family(stringify!($pairs), suite::$family::prewarm, |()| {
                suite::$family::pairs(suite::direct_read)
            });
        }
    };
}
#[cfg(target_os = "macos")]
family!(go_execution_semantics, go_ordered_pairs, go);
/// The four direct baselines are collected before the daemon fixture lock is
/// requested; only the managed comparisons run under it.
#[cfg(target_os = "macos")]
#[test]
fn swift_execution_semantics() {
    suite::timing::family(
        "swift_execution_semantics",
        suite::swift::prepared_baselines,
        |baselines| suite::swift::compare(suite::direct_read, baselines),
    );
}
#[cfg(target_os = "macos")]
#[test]
fn swift_ordered_pairs() {
    suite::swift::ordered_pairs("swift_ordered_pairs", suite::direct_read);
}
#[cfg(target_os = "macos")]
#[test]
fn synthetic_swift_stream_forwarding() {
    suite::prewarm_all();
    let _serial = serialization::serial();
    suite::swift::stream_forwarding(suite::direct_read);
}
#[cfg(target_os = "macos")]
family!(cmake_execution_semantics, cmake_ordered_pairs, cmake);

#[cfg(target_os = "macos")]
#[test]
fn go_seed_preparation_does_not_wait_for_the_daemon_fixture_lock() {
    use std::{sync::mpsc, time::Duration};

    let serial = serialization::serial();
    let (done, completion) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        suite::go::prewarm();
        done.send(()).unwrap();
    });
    let result = completion.recv_timeout(Duration::from_secs(300));
    // Release even on failure so an accidentally blocked worker can finish.
    drop(serial);
    worker.join().unwrap();
    result.expect("Go seed preparation waited for the daemon fixture lock");
}

/// The production family wrapper finishes daemon-independent preparation
/// (the Swift direct baselines) while another holder keeps the daemon fixture
/// lock, and starts the scenario (the managed comparisons) only under the lock
/// with the prepared value.
#[cfg(target_os = "macos")]
#[test]
fn family_preparation_finishes_while_the_daemon_fixture_lock_is_held_elsewhere() {
    use std::{sync::mpsc, time::Duration};

    const WATCHDOG: Duration = Duration::from_secs(60);
    // Once released, the lock is taken in turn by this binary's other family
    // scenarios (each up to about a minute on a loaded host), so the wrapper
    // can only acquire it after them. That queue and the process-wide native
    // prewarm barrier every scenario passes first, not the wrapper, bound this
    // wait; a diagnostic watchdog covering the whole binary keeps a real hang
    // visible without failing on an ordinary queue.
    const LOCK_QUEUE_WATCHDOG: Duration = Duration::from_secs(900);
    let serial = serialization::serial();
    let (prepared, preparation) = mpsc::channel();
    let (released, release) = mpsc::channel::<()>();
    let (started, scenario) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        suite::timing::family(
            "family_preparation_probe",
            || {
                // Preparation is complete while the other holder keeps the lock.
                prepared.send(()).unwrap();
                // Hand back only after that holder has let the lock go, so the
                // scenario below can find it held only if the wrapper took it.
                release
                    .recv_timeout(WATCHDOG)
                    .expect("holder never released");
                "baselines"
            },
            |value| {
                started
                    .send((value, serialization::held_in_process()))
                    .unwrap()
            },
        );
    });
    let result = preparation.recv_timeout(WATCHDOG);
    // Release even on failure so a blocked worker can finish.
    drop(serial);
    released.send(()).unwrap();
    result.expect("preparation waited for the daemon fixture lock");
    assert_eq!(
        scenario
            .recv_timeout(LOCK_QUEUE_WATCHDOG)
            .expect("scenario never acquired the daemon fixture lock"),
        ("baselines", true),
        "the scenario must run with the prepared value under the fixture lock"
    );
    worker.join().unwrap();
}
