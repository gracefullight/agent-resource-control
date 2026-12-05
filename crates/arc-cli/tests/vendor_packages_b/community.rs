//! VND-017: the community adapter contract suite. The SDK-only Acme Host
//! fixture (`tests/fixtures/community_adapter/`), installed into the host's
//! documented layout, runs the same parameterized cases as the official
//! adapters through built arcctl, bun and the real daemon. Its jobs are
//! never attributed to an official vendor.
use crate::{
    coordination, extension,
    vendor_lane_support::{assert_unchanged, community as c, eventually, Lane, Ran},
};
use serde_json::json;
use std::fs;

/// The host ran the call once, unchanged, with no ARC notice: the direct
/// run's streams and exit status.
fn ran_unchanged(reply: &serde_json::Value, expected: &Ran) {
    let ran = &reply["ran"];
    assert_eq!(ran["status"], json!(expected.status), "{reply}");
    assert_eq!(
        ran["stdout"],
        json!(String::from_utf8(expected.stdout.clone()).unwrap()),
        "{reply}"
    );
    assert_eq!(
        ran["stderr"],
        json!(String::from_utf8(expected.stderr.clone()).unwrap()),
        "{reply}"
    );
}

/// The host ran the call once through hook-exec's fail-open path: its own
/// TRACKING_UNAVAILABLE notice precedes the direct run's unchanged stderr,
/// with the direct run's stdout and exit status.
fn ran_after_fail_open_notice(reply: &serde_json::Value, expected: &Ran) {
    let ran = &reply["ran"];
    assert_eq!(ran["status"], json!(expected.status), "{reply}");
    assert_eq!(
        ran["stdout"],
        json!(String::from_utf8(expected.stdout.clone()).unwrap()),
        "{reply}"
    );
    let notice = "TRACKING_UNAVAILABLE\nCommand started. ARC tracking is unavailable. A lifecycle record may be absent.\nDo not launch another copy to recover tracking.\n";
    assert_eq!(
        ran["stderr"],
        json!(format!(
            "{notice}{}",
            String::from_utf8(expected.stderr.clone()).unwrap()
        )),
        "{reply}"
    );
}

#[test]
fn vnd_017_community_rewrite_runs_once_under_the_held_permit() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    c::assert_sdk_only();
    c::link_arcctl(&lane);
    c::install(&lane);

    let expected = lane.direct("cargo build");
    let reply = c::deliver(&lane, &c::call(&lane, "cargo build", false), &[], None);
    let managed = c::managed(&reply);

    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, &managed, &[]);
    eventually("the managed build is queued behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), 1, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), 2, "exactly one start");
    assert!(
        assert_unchanged(
            lane.stub.last(run.stdout(), run.stderr(), status.code()),
            &expected
        ),
        "it waited in the queue"
    );
    // The holder's vendor-less exec job and the one community job: no
    // official attribution anywhere, and the adapter stays out of the list.
    c::assert_community_jobs(&lane, 2, 1);
    c::assert_out_of_the_catalogue(&lane);
}

#[test]
fn vnd_017_community_duplicate_joins_one_job() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    c::link_arcctl(&lane);
    c::install(&lane);

    let first = c::deliver(&lane, &c::call(&lane, "cargo build", false), &[], None);
    let again = c::deliver(&lane, &c::call(&lane, "cargo build", false), &[], None);
    let (first, again) = (c::managed(&first), c::managed(&again));
    assert_eq!(
        c::event_key(&first),
        c::event_key(&again),
        "one call, one key"
    );

    let mut run = lane.spawn(&lane.project, &first, &[]);
    assert_eq!(run.wait("first delivery").code(), Some(7));
    assert_eq!(lane.jobs(), 1);
    let mut duplicate = lane.spawn(&lane.project, &again, &[]);
    assert_eq!(duplicate.wait("duplicate delivery").code(), Some(7));
    assert_eq!(lane.stub.count(), 2, "ARC never suppresses the command");
    assert_eq!(lane.jobs(), 1, "the duplicate joins the existing job");
    c::assert_community_jobs(&lane, 1, 1);
}

#[test]
fn vnd_017_community_switch_off_passes_through() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    c::link_arcctl(&lane);
    c::install(&lane);
    let expected = lane.direct("cargo build");

    // The global and the community switch pass every call through: the
    // host runs the original command once, and ARC records nothing.
    for switch in ["ARC_HOOKS_DISABLED", "ARC_COMMUNITY_ADAPTERS_DISABLED"] {
        let (jobs, starts) = (lane.jobs(), lane.stub.count());
        let reply = c::deliver(
            &lane,
            &c::call(&lane, "cargo build", true),
            &[(switch, "1")],
            None,
        );
        assert_eq!(
            reply["decision"],
            json!({"kind": "allow"}),
            "{switch}: {reply}"
        );
        // arcctl itself answered `allow`; the adapter did not fail open.
        assert_eq!(reply["outcome"], "answered", "{switch}: {reply}");
        ran_unchanged(&reply, &expected);
        assert_eq!(lane.stub.count(), starts + 1, "{switch}");
        assert_eq!(lane.jobs(), jobs, "{switch}: ARC records nothing");
    }

    // An official vendor's switch never applies to a community adapter:
    // neither the environment form nor `plugins disable pi` passes it
    // through.
    let reply = c::deliver(
        &lane,
        &c::call(&lane, "cargo build", false),
        &[("ARC_HOOKS_PI_DISABLED", "1")],
        None,
    );
    c::managed(&reply);
    lane.arcctl_ok(&["plugins", "disable", "pi"]);
    let reply = c::deliver(&lane, &c::call(&lane, "cargo build", false), &[], None);
    c::managed(&reply);
    lane.arcctl_ok(&["plugins", "enable", "pi"]);
    c::assert_community_jobs(&lane, 0, 0);
}

#[test]
fn vnd_017_community_fails_open_when_the_daemon_is_down() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    c::link_arcctl(&lane);
    c::install(&lane);
    let expected = lane.direct("cargo build");

    // With no daemon at the socket the rewrite still answers, and the
    // managed command runs once through hook-exec's own fail-open path.
    let missing = lane.scratch("no-daemon.sock");
    let starts = lane.stub.count();
    let reply = c::deliver(
        &lane,
        &c::call(&lane, "cargo build", true),
        &[],
        Some(&missing),
    );
    assert_eq!(reply["decision"]["kind"], "replace", "{reply}");
    assert_eq!(reply["outcome"], "answered", "{reply}");
    ran_after_fail_open_notice(&reply, &expected);
    assert_eq!(lane.stub.count(), starts + 1);
    assert_eq!(lane.jobs(), 0, "no daemon records nothing");

    // With arcctl gone the adapter itself fails open and the host runs the
    // original command once.
    fs::remove_file(lane.daemon.fixture.root.join("bin/arcctl")).unwrap();
    let reply = c::deliver(&lane, &c::call(&lane, "cargo build", true), &[], None);
    assert_eq!(reply["decision"], json!({"kind": "allow"}), "{reply}");
    assert_eq!(reply["outcome"], "fail-open", "{reply}");
    ran_unchanged(&reply, &expected);
    assert_eq!(lane.stub.count(), starts + 2);
    c::assert_community_jobs(&lane, 0, 0);
}

#[test]
fn vnd_017_community_install_and_uninstall_round_trip() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    c::link_arcctl(&lane);
    let expected = lane.direct("cargo build");

    // The user's own Acme Host state, present before the adapter.
    let host_root = lane.home().join(".acme");
    fs::create_dir_all(c::extensions(&lane)).unwrap();
    fs::write(host_root.join("settings.json"), "{\"theme\": \"user\"}\n").unwrap();

    // Before install the host has no adapter: the call runs unchanged and
    // ARC records nothing. This also settles anything bun itself writes.
    let reply = c::deliver(&lane, &c::call(&lane, "cargo build", true), &[], None);
    assert_eq!(reply["adapters"], 0, "{reply}");
    assert_eq!(reply["outcome"], json!(null), "{reply}");
    assert_eq!(reply["decision"], json!({"kind": "allow"}), "{reply}");
    ran_unchanged(&reply, &expected);
    let home = vec![lane.home().to_path_buf()];
    let before = extension::tree(&home);

    // The bun-run host installs the SDK-only package into its documented
    // layout: exactly the adapter file appears, and nothing else in HOME
    // (no ARC configuration) changes.
    let dir = c::install(&lane);
    let installed = c::extensions(&lane).join(c::ADAPTER_ID);
    let after = extension::tree(&home);
    assert_eq!(
        after
            .iter()
            .filter(|(path, _)| path.starts_with(&installed))
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            (installed.clone(), None),
            (dir.clone(), None),
            (
                dir.join("adapter.ts"),
                Some(c::adapter_source().as_bytes().to_vec())
            ),
        ],
        "the install wrote exactly the adapter file"
    );
    assert_eq!(
        after
            .into_iter()
            .filter(|(path, _)| !path.starts_with(&installed))
            .collect::<Vec<_>>(),
        before,
        "the install changed nothing else in HOME"
    );

    // The installed adapter answers through built arcctl and the daemon.
    let reply = c::deliver(&lane, &c::call(&lane, "cargo build", false), &[], None);
    c::managed(&reply);

    // A community id is not an ARC install target: the registry refuses it.
    for action in ["install", "uninstall"] {
        let refused = lane.arcctl(&["plugins", action, c::ADAPTER_ID, "--scope", "user"]);
        assert!(!refused.status.success(), "{action}: {refused:?}");
    }

    // The host uninstalls the adapter: every HOME byte is restored.
    c::uninstall(&lane);
    assert_eq!(extension::tree(&home), before, "original bytes");

    // After uninstall the host no longer routes calls through ARC: one
    // unchanged start of the original command, and no job.
    let (jobs, starts) = (lane.jobs(), lane.stub.count());
    let reply = c::deliver(&lane, &c::call(&lane, "cargo build", true), &[], None);
    assert_eq!(reply["adapters"], 0, "{reply}");
    assert_eq!(reply["outcome"], json!(null), "{reply}");
    assert_eq!(reply["decision"], json!({"kind": "allow"}), "{reply}");
    ran_unchanged(&reply, &expected);
    assert_eq!(lane.stub.count(), starts + 1, "exactly one start");
    assert_eq!(lane.jobs(), jobs, "ARC records nothing");
    assert_eq!(extension::tree(&home), before, "the call wrote nothing");
    c::assert_out_of_the_catalogue(&lane);
    c::assert_community_jobs(&lane, 0, 0);
}
