//! Concurrent lanes for the outage modes of [`super::fault::MODES`] against
//! one real daemon. Each mode keeps its own fault proxy socket, control
//! sockets and markers; only the modes' deadline waits overlap.

/// Modes whose wrapped run waits out the wrapper's fail-open deadline. They
/// are spread over the lanes so those waits overlap. A misplaced mode only
/// changes how long a test takes, never what it asserts.
pub const DEADLINE_MODES: [&str; 6] = [
    "stall-register",
    "partial-register",
    "stall-claim",
    "shared-budget",
    "busy-register",
    "busy-claim",
];

/// Concurrent modes: at most three wrappers are live at once, inside the test
/// IPC profile's four concurrent requests.
pub const LANES: usize = 3;

/// `modes` with their index, dealt over [`LANES`] lanes: the deadline modes
/// round-robin, then the others round-robin, each lane in `modes` order.
pub fn lanes<'a>(modes: &[&'a str]) -> [Vec<(usize, &'a str)>; LANES] {
    let mut lanes: [Vec<(usize, &str)>; LANES] = Default::default();
    let (mut deadline, mut quick) = (0, 0);
    for (index, &mode) in modes.iter().enumerate() {
        let counter = if DEADLINE_MODES.contains(&mode) {
            &mut deadline
        } else {
            &mut quick
        };
        lanes[*counter % LANES].push((index, mode));
        *counter += 1;
    }
    lanes
}

/// Run `outage` for every mode, the lanes concurrently, and return the
/// results in `modes` order. A panic in any lane fails the caller.
pub fn run<'a, T: Send>(modes: &[&'a str], outage: impl Fn(usize, &'a str) -> T + Sync) -> Vec<T> {
    let lanes = lanes(modes);
    let outage = &outage;
    let mut results: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = lanes
            .iter()
            .map(|lane| {
                scope.spawn(move || {
                    lane.iter()
                        .map(|&(index, mode)| (index, outage(index, mode)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    results.sort_by_key(|(index, _)| *index);
    assert_eq!(results.len(), modes.len());
    results.into_iter().map(|(_, result)| result).collect()
}

#[test]
fn every_mode_is_dealt_once_and_the_deadline_modes_are_spread() {
    let modes = super::fault::MODES;
    let lanes = lanes(&modes);
    let mut dealt: Vec<usize> = lanes.iter().flatten().map(|(index, _)| *index).collect();
    dealt.sort_unstable();
    assert_eq!(dealt, (0..modes.len()).collect::<Vec<_>>());
    for lane in &lanes {
        let waits = lane
            .iter()
            .filter(|(_, m)| DEADLINE_MODES.contains(m))
            .count();
        assert_eq!(waits, DEADLINE_MODES.len() / LANES, "{lanes:?}");
    }
    for mode in DEADLINE_MODES {
        assert!(modes.contains(&mode), "{mode}");
    }
    let ran = run(&modes, |index, mode| (index, mode));
    assert_eq!(ran, modes.iter().copied().enumerate().collect::<Vec<_>>());
}
