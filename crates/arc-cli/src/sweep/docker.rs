//! Lane B: `arcctl sweep docker status` rendering (SWP-032, AT-SWP-20): the
//! availability, its plain-language reason, the switches and the last and
//! next compatibility check, in the same words as the desktop.
use arc_ipc::sweep::docker::DockerStatus;

/// `YYYY-MM-DD HH:MM UTC` of a millisecond epoch time.
fn utc(ms: u64) -> String {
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

pub(super) fn print(status: &DockerStatus) {
    let switch = if status.switch_enabled { "on" } else { "off" };
    let named = if status.named_volumes_enabled {
        "on"
    } else {
        "off"
    };
    match (&status.reason, &status.message) {
        (None, _) => println!("Docker Sweep available. Switch {switch}."),
        (Some(_), Some(message)) => {
            println!("Docker Sweep unavailable: {message}. Switch {switch}.")
        }
        (Some(_), None) => println!("Docker Sweep unavailable. Switch {switch}."),
    }
    println!("Also Delete Named Volumes: {named}.");
    if let Some(at) = status.last_checked_at_ms {
        println!("Last checked: {}.", utc(at));
    }
    if let Some(at) = status.next_check_at_ms {
        println!("Next check: {}.", utc(at));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn check_times_render_in_utc() {
        assert_eq!(super::utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(super::utc(1_709_208_000_123), "2024-02-29 12:00 UTC");
    }
}
