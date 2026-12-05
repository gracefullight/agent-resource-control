//! The conversation record path one `hook-exec` run carries
//! (conversation-cache contract, wave 1; SRS 12.8).
//!
//! The installed vendor hook writes the hidden `--arc-record <PATH>` after
//! its other options and before `--` (`crate::hooks::record_path`, Lane A):
//! the record path the hook payload documents (`transcript_path`). The
//! option is consumed like `--arc-event`: the child's argv, environment and
//! streams never carry it. It is scoped to the run here and read by the
//! birth observer as `BirthEvent::record_path`; it is sent only inside a
//! `conversation` birth report, and never logged.
use std::{
    cell::RefCell,
    ffi::OsString,
    path::{Path, PathBuf},
};

thread_local! {
    static RECORD: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The `hook-exec --arc-record` value: absolute, UTF-8, bounded and free of
/// control characters. Absent is today's route; a malformed value was not
/// written by the hook and is rejected before any child starts.
pub(in crate::exec) fn parse(value: Option<OsString>) -> Result<Option<PathBuf>, ()> {
    let Some(value) = value else {
        return Ok(None);
    };
    let text = value.into_string().map_err(|_| ())?;
    let bounded = !text.is_empty()
        && text.len() <= arc_ipc::sweep::birth::MAX_TEXT_BYTES
        && !text.chars().any(char::is_control);
    (bounded && Path::new(&text).is_absolute())
        .then(|| Some(PathBuf::from(text)))
        .ok_or(())
}

/// Scope one run to the record path it carries.
pub(in crate::exec) fn with_record<T>(record: Option<PathBuf>, run: impl FnOnce() -> T) -> T {
    struct Reset(Option<PathBuf>);
    impl Drop for Reset {
        fn drop(&mut self) {
            RECORD.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let previous = RECORD.with(|slot| slot.replace(record));
    let _reset = Reset(previous);
    run()
}

/// The record path of the scoped run, if any.
pub(in crate::exec) fn scoped() -> Option<PathBuf> {
    RECORD.with(|slot| slot.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_absolute_bounded_path_is_accepted_and_scoped_for_one_run() {
        assert_eq!(parse(None), Ok(None));
        let good = parse(Some("/h/.claude/projects/p/s.jsonl".into())).unwrap();
        assert_eq!(
            good.as_deref(),
            Some(Path::new("/h/.claude/projects/p/s.jsonl"))
        );
        for bad in ["s.jsonl", "", "/h/a\nb"] {
            assert_eq!(parse(Some(bad.into())), Err(()), "{bad:?}");
        }
        assert_eq!(scoped(), None);
        with_record(good.clone(), || assert_eq!(scoped(), good));
        assert_eq!(scoped(), None);
    }
}
