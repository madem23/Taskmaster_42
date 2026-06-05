
// Format current time as "YYYY-MM-DD HH:MM:SS"
pub fn format_timestamp(secs: u64) -> String {
    let (year, month, day, hour, min, sec) = epoch_to_datetime(secs);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, month, day, hour, min, sec)
}

/// Convert seconds to (year, month, day, hour, min, sec).
fn epoch_to_datetime(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let sec  = secs % 60;
    let mins = secs / 60;
    let min  = mins % 60;
    let hrs  = mins / 60;
    let hour = hrs % 24;
    let days = hrs / 24; //days since 01/01/1970

    let mut year = 1970u64;
    let mut remaining_days = days;
    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if remaining_days < days_in_year { break; }
        remaining_days -= days_in_year;
        year += 1;
    }

    let month_days = days_in_month(year);
    let mut month = 1u64;
    for &d in &month_days {
        if remaining_days < d { break; }
        remaining_days -= d;
        month += 1;
    }

    let day = remaining_days + 1;

    (year, month, day, hour, min, sec)
}

fn is_leap_year(year: u64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: u64) -> [u64; 12] {
    [
        31,
        if is_leap_year(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ]
}