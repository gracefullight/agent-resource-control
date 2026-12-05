//! Check fixture cleanup on an assertion failure, independently of the observer.
use super::*;

#[test]
fn captured_identity_is_killed_on_unwind_without_signalling_another_child() {
    let test = "meter::savings::supervise::interleavings_tests::guard_tests::captured_identity_is_killed_on_unwind_without_signalling_another_child";
    if std::env::var(CASE).ok().as_deref() == Some("identity-guard") {
        loop {
            unsafe { libc::pause() };
        }
    }
    let home = Scratch::new();
    let mut owned = ChildGuard(
        command("identity-guard", test, &home.0, &[])
            .spawn()
            .unwrap(),
        true,
    );
    let mut unrelated = ChildGuard(
        command("identity-guard", test, &home.0, &[])
            .spawn()
            .unwrap(),
        true,
    );
    let identity = ProcessIdentity::capture(owned.0.id()).unwrap();
    assert_eq!(probe_live(&identity), IdentityStatus::VerifiedMatch);
    let result = std::panic::catch_unwind(|| {
        let _guard = IdentityGuard(identity);
        panic!("exercise identity cleanup on unwind");
    });
    assert!(result.is_err());
    assert_eq!(wait_child(&mut owned).signal(), Some(libc::SIGKILL));
    assert!(unrelated.0.try_wait().unwrap().is_none());
}
