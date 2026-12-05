//! The human rendering of `arcctl sweep roots list` (SWP-026): per root its
//! state, last and next scan as UTC times, and the figures the daemon keeps
//! for it (outstanding candidates, protected with the most frequent reason,
//! measured reclaimed bytes).
use arc_ipc::sweep::project::{RootEntry, RootState, RootsResult};

/// `YYYY-MM-DD HH:MM UTC` of a millisecond epoch time.
pub(super) fn utc(ms: u64) -> String {
    let seconds = ms / 1000;
    let days = (seconds / 86_400) as i64;
    let (hour, minute) = ((seconds % 86_400) / 3600, (seconds % 3600) / 60);
    // Civil date from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn time(at: Option<u64>) -> String {
    at.map_or_else(|| "not yet".to_owned(), utc)
}

pub(super) fn line(root: &RootEntry) -> String {
    let state = match root.state {
        RootState::Active => "Active",
        RootState::Paused => "Paused",
    };
    let top = root
        .top_protection_reason
        .as_deref()
        .map(|reason| format!(" (top reason: {reason})"))
        .unwrap_or_default();
    format!(
        "{} · {state} · last scan {} · next scan {} · Candidates {} · Protected {}{top} · Reclaimed {} bytes",
        root.path,
        time(root.last_scan_at_ms),
        time(root.next_scan_at_ms),
        root.candidate_count,
        root.protected_count,
        root.reclaimed_bytes
    )
}

pub(super) fn print(result: &RootsResult) {
    if result.roots.is_empty() {
        println!("No project folders registered. Sweep My Project Folders is off.");
        return;
    }
    for root in &result.roots {
        println!("{}", line(root));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_render_in_utc_and_a_missing_scan_says_not_yet() {
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc(1_709_208_000_123), "2024-02-29 12:00 UTC");
        assert_eq!(time(None), "not yet");
    }

    #[test]
    fn a_root_line_carries_its_state_scans_and_figures() {
        let root = RootEntry {
            path: "/w/a".into(),
            state: RootState::Paused,
            registered_at_ms: 1,
            last_scan_at_ms: Some(1_709_208_000_000),
            next_scan_at_ms: None,
            candidate_count: 2,
            protected_count: 3,
            top_protection_reason: Some("open file".into()),
            reclaimed_bytes: 4096,
        };
        assert_eq!(
            line(&root),
            "/w/a · Paused · last scan 2024-02-29 12:00 UTC · next scan not yet · \
             Candidates 2 · Protected 3 (top reason: open file) · Reclaimed 4096 bytes"
        );
    }
}
