//! Centralized cross-app date, time, civil-calendar, and interval-layout utilities backed by `jiff`.

pub mod rrule;

pub use jiff;
pub use jiff::civil::{Date, DateTime, Time, Weekday};
pub use jiff::tz::TimeZone;
pub use jiff::{SignedDuration, Span, Timestamp, ToSpan, Unit, ZonedDateTime};

/// Returns the current UTC [`Timestamp`].
#[must_use]
pub fn now_utc() -> Timestamp {
    Timestamp::now()
}

/// Returns the current UTC Unix timestamp in whole milliseconds.
#[must_use]
pub fn now_epoch_millis() -> i64 {
    Timestamp::now().as_millisecond()
}

/// Formats the current UTC timestamp as an RFC 3339 string (e.g. `2026-12-20T08:45:12.123456789Z`).
#[must_use]
pub fn now_rfc3339() -> String {
    Timestamp::now().to_string()
}

/// Formats the current UTC timestamp truncated to millisecond precision (`YYYY-MM-DDTHH:MM:SS.mmmZ`).
#[must_use]
pub fn now_rfc3339_millis() -> String {
    format_rfc3339_millis(Timestamp::now())
}

/// Formats an arbitrary [`Timestamp`] as whole-second UTC RFC 3339 (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn format_rfc3339_secs(ts: Timestamp) -> String {
    let dt = ts.to_zoned_datetime(TimeZone::UTC).datetime();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
    )
}

/// Formats an arbitrary [`Timestamp`] as millisecond-precision UTC RFC 3339 (`YYYY-MM-DDTHH:MM:SS.mmmZ`).
#[must_use]
pub fn format_rfc3339_millis(ts: Timestamp) -> String {
    let dt = ts.to_zoned_datetime(TimeZone::UTC).datetime();
    let millis = dt.subsec_nanosecond() / 1_000_000;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
        millis
    )
}

/// Formats the current UTC timestamp with fixed 9-digit nanosecond precision (`YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ`).
#[must_use]
pub fn now_rfc3339_nanos() -> String {
    format_rfc3339_nanos(Timestamp::now())
}

/// Formats an arbitrary [`Timestamp`] as fixed 9-digit nanosecond UTC RFC 3339 (`YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ`).
#[must_use]
pub fn format_rfc3339_nanos(ts: Timestamp) -> String {
    let dt = ts.to_zoned_datetime(TimeZone::UTC).datetime();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}Z",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
        dt.subsec_nanosecond()
    )
}

/// Formats the current UTC wall-clock time as `HH:MM:SS`.
#[must_use]
pub fn now_utc_hms() -> String {
    let dt = Timestamp::now().to_zoned_datetime(TimeZone::UTC).datetime();
    format!("{:02}:{:02}:{:02}", dt.hour(), dt.minute(), dt.second())
}

/// Returns today's UTC civil [`Date`].
#[must_use]
pub fn today_utc() -> Date {
    Timestamp::now().to_zoned_datetime(TimeZone::UTC).date()
}

/// Parses a canonical `YYYY-MM-DD` civil day key into a [`Date`].
pub fn parse_day_key(key: &str) -> Result<Date, String> {
    key.trim()
        .parse::<Date>()
        .map_err(|err| format!("invalid day key '{key}': {err}"))
}

/// Formats a civil [`Date`] as a canonical `YYYY-MM-DD` day key.
#[must_use]
pub fn format_day_key(date: Date) -> String {
    date.to_string()
}

/// Parses an RFC 3339 timestamp string into a UTC [`Timestamp`].
pub fn parse_rfc3339(input: &str) -> Result<Timestamp, String> {
    input
        .trim()
        .parse::<Timestamp>()
        .map_err(|err| format!("invalid RFC 3339 timestamp '{input}': {err}"))
}

/// Constructs a UTC [`Timestamp`] from Unix epoch seconds and sub-second nanoseconds.
pub fn timestamp_from_epoch_secs_nanos(secs: i64, subsec_nanos: i32) -> Result<Timestamp, String> {
    Timestamp::new(secs, subsec_nanos)
        .map_err(|err| format!("invalid epoch timestamp ({secs}s, {subsec_nanos}ns): {err}"))
}

/// Looks up an IANA time zone identifier (e.g. `"UTC"`, `"America/New_York"`, `"Asia/Tokyo"`).
#[cfg(feature = "tz")]
pub fn parse_iana_timezone(name: &str) -> Result<TimeZone, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("IANA timezone name is empty".to_owned());
    }
    TimeZone::get(trimmed).map_err(|err| format!("invalid IANA timezone '{trimmed}': {err}"))
}

/// Returns `true` if `name` is a recognized IANA time zone identifier.
#[cfg(feature = "tz")]
#[must_use]
pub fn is_valid_iana_timezone(name: &str) -> bool {
    parse_iana_timezone(name).is_ok()
}

/// Converts a UTC [`Timestamp`] into a [`ZonedDateTime`] instant in the given IANA time zone.
#[cfg(feature = "tz")]
pub fn zoned_in_timezone(ts: Timestamp, tz_name: &str) -> Result<ZonedDateTime, String> {
    let tz = parse_iana_timezone(tz_name)?;
    Ok(ts.to_zoned_datetime(tz))
}

/// Parses an RFC 3339 timestamp and converts it into a [`ZonedDateTime`] instant in `tz_name`.
#[cfg(feature = "tz")]
pub fn zoned_from_rfc3339(iso: &str, tz_name: &str) -> Result<ZonedDateTime, String> {
    let ts = parse_rfc3339(iso)?;
    zoned_in_timezone(ts, tz_name)
}

/// Returns the local civil [`Date`] of `ts` in the given IANA time zone.
#[cfg(feature = "tz")]
pub fn local_date_in_timezone(ts: Timestamp, tz_name: &str) -> Result<Date, String> {
    Ok(zoned_in_timezone(ts, tz_name)?.date())
}

/// Returns the local `YYYY-MM-DD` day key of `ts` in the given IANA time zone.
#[cfg(feature = "tz")]
pub fn local_day_key_in_timezone(ts: Timestamp, tz_name: &str) -> Result<String, String> {
    Ok(format_day_key(local_date_in_timezone(ts, tz_name)?))
}

/// Parses an RFC 3339 timestamp and returns its local `YYYY-MM-DD` day key in `tz_name`.
#[cfg(feature = "tz")]
pub fn local_day_key_from_rfc3339(iso: &str, tz_name: &str) -> Result<String, String> {
    Ok(format_day_key(zoned_from_rfc3339(iso, tz_name)?.date()))
}

/// Returns the previous local `YYYY-MM-DD` day key (yesterday) for `ts` in `tz_name`.
#[cfg(feature = "tz")]
pub fn previous_local_day_key(ts: Timestamp, tz_name: &str) -> Result<String, String> {
    let local_today = local_date_in_timezone(ts, tz_name)?;
    let yesterday = add_days(local_today, -1)?;
    Ok(format_day_key(yesterday))
}

/// Returns `(current_day_key, previous_day_key)` in `tz_name` for `ts`.
#[cfg(feature = "tz")]
pub fn current_and_previous_local_day_keys(
    ts: Timestamp,
    tz_name: &str,
) -> Result<(String, String), String> {
    let current = local_date_in_timezone(ts, tz_name)?;
    let previous = add_days(current, -1)?;
    Ok((format_day_key(current), format_day_key(previous)))
}

/// Strictly resolves a local civil `(date, time)` in `tz_name` to a UTC [`Timestamp`].
///
/// Returns an error if the local wall-clock instant is nonexistent (DST spring-forward gap)
/// or ambiguous (DST fall-back fold).
#[cfg(feature = "tz")]
pub fn resolve_unambiguous_local_utc(
    date: Date,
    time: Time,
    tz_name: &str,
) -> Result<Timestamp, String> {
    let tz = parse_iana_timezone(tz_name)?;
    let dt = date.to_datetime(time);
    tz.to_ambiguous_zoned_datetime(dt)
        .unambiguous()
        .map(|z| z.timestamp())
        .map_err(|err| format!("local datetime {dt} in '{tz_name}' is ambiguous or invalid: {err}"))
}

/// Resolves `[day 00:00:00, next_day 00:00:00 - 1ms]` in `tz_name` as UTC RFC 3339 strings.
#[cfg(feature = "tz")]
pub fn local_day_utc_bounds_rfc3339(day: Date, tz_name: &str) -> Result<(String, String), String> {
    let tz = parse_iana_timezone(tz_name)?;
    let next_day = add_days(day, 1)?;
    let start = tz
        .to_ambiguous_zoned_datetime(day.to_datetime(Time::MIN))
        .unambiguous()
        .map(|z| z.timestamp())
        .map_err(|err| format!("local datetime {day} 00:00:00 in '{tz_name}' is ambiguous or invalid: {err}"))?;
    let next_start = tz
        .to_ambiguous_zoned_datetime(next_day.to_datetime(Time::MIN))
        .unambiguous()
        .map(|z| z.timestamp())
        .map_err(|err| format!("local datetime {next_day} 00:00:00 in '{tz_name}' is ambiguous or invalid: {err}"))?;
    let end = next_start
        .checked_sub(1_i64.millisecond())
        .map_err(|err| format!("local day end underflow: {err}"))?;
    Ok((start.to_string(), end.to_string()))
}

/// Returns the host system's IANA time zone name, falling back to `"UTC"` if unavailable.
#[cfg(feature = "tz")]
#[must_use]
pub fn system_iana_timezone() -> String {
    TimeZone::system()
        .iana_name()
        .map(str::to_owned)
        .unwrap_or_else(|| "UTC".to_owned())
}

/// Resolves a local civil `(date, time)` in `tz` using RFC 5545 / IANA compatible disambiguation:
/// earlier instant on DST fold, shifted forward across a DST spring-forward gap.
pub fn resolve_lenient_local_zoned_with_tz(
    date: Date,
    time: Time,
    tz: &TimeZone,
) -> Result<ZonedDateTime, String> {
    let dt = date.to_datetime(time);
    tz.to_ambiguous_zoned_datetime(dt)
        .compatible()
        .map_err(|err| format!("local datetime {dt} is out of representable range: {err}"))
}

/// Resolves a local civil `(date, time)` in `tz_name` using compatible DST disambiguation.
#[cfg(feature = "tz")]
pub fn resolve_lenient_local_zoned(
    date: Date,
    time: Time,
    tz_name: &str,
) -> Result<ZonedDateTime, String> {
    let tz = parse_iana_timezone(tz_name)?;
    resolve_lenient_local_zoned_with_tz(date, time, &tz)
}

/// Returns all valid UTC instants corresponding to local civil `(date, time)` in `tz`:
/// `[None, None]` for a DST spring-forward gap, `[Some(t), None]` for unambiguous times,
/// and `[Some(first), Some(second)]` for a DST fall-back fold.
#[must_use]
pub fn resolve_local_utc_candidates(
    date: Date,
    time: Time,
    tz: &TimeZone,
) -> [Option<Timestamp>; 2] {
    use jiff::tz::AmbiguousOffset;

    let dt = date.to_datetime(time);
    let amb = tz.to_ambiguous_zoned_datetime(dt);
    match amb.offset() {
        AmbiguousOffset::Unambiguous { offset } => {
            [offset.to_timestamp(dt).ok(), None]
        }
        AmbiguousOffset::Gap { .. } => [None, None],
        AmbiguousOffset::Fold { before, after } => {
            [before.to_timestamp(dt).ok(), after.to_timestamp(dt).ok()]
        }
    }
}

/// Formats a [`ZonedDateTime`] instant as RFC 3339 with a numeric offset (no `[Zone/Name]` suffix).
#[must_use]
pub fn format_rfc3339_offset(zoned: &ZonedDateTime) -> String {
    let dt = zoned.datetime();
    let offset_secs = zoned.offset().seconds();
    let sign = if offset_secs < 0 { '-' } else { '+' };
    let abs = offset_secs.unsigned_abs();
    let oh = abs / 3600;
    let om = (abs % 3600) / 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{oh:02}:{om:02}",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
    )
}

/// Formats a civil [`Date`] as an ISO-8601 week key (`YYYY-Www`).
#[must_use]
pub fn iso_week_key(date: Date) -> String {
    let iso = date.iso_week_date();
    format!("{:04}-W{:02}", iso.year(), iso.week())
}

/// Formats a civil [`Date`] as a canonical month key (`YYYY-MM`).
#[must_use]
pub fn month_key(date: Date) -> String {
    format!("{:04}-{:02}", date.year(), date.month())
}

/// Adds `days` (positive or negative) to `date`.
pub fn add_days(date: Date, days: i32) -> Result<Date, String> {
    date.checked_add(i64::from(days).days())
        .map_err(|err| format!("date day arithmetic overflow: {err}"))
}

/// Adds `months` (positive or negative) to `date`, clamping end-of-month days (e.g. Jan 31 + 1m -> Feb 28/29).
pub fn add_months_clamped(date: Date, months: i32) -> Result<Date, String> {
    date.checked_add(i64::from(months).months())
        .map_err(|err| format!("date month arithmetic overflow: {err}"))
}

/// Returns the signed number of civil days from `from` to `to`.
pub fn days_between(from: Date, to: Date) -> Result<i32, String> {
    from.until(to)
        .map(|span| span.get_days())
        .map_err(|err| format!("day difference overflow between {from} and {to}: {err}"))
}

/// Returns the Monday starting the ISO week containing `date`.
pub fn week_start_monday(date: Date) -> Result<Date, String> {
    let offset = i64::from(date.weekday().to_monday_zero_offset());
    date.checked_sub(offset.days())
        .map_err(|err| format!("week start underflow for {date}: {err}"))
}

/// Returns the Sunday starting the US calendar week containing `date`.
pub fn week_start_sunday(date: Date) -> Result<Date, String> {
    let offset = i64::from(date.weekday().to_sunday_zero_offset());
    date.checked_sub(offset.days())
        .map_err(|err| format!("week start underflow for {date}: {err}"))
}

/// Builds the standard 6x7 (42-cell) civil date grid for a calendar month view.
#[cfg(feature = "calendar-ui")]
pub fn build_month_grid(year: i16, month: i8, monday_start: bool) -> Result<Vec<Date>, String> {
    let first = Date::new(year, month, 1)
        .map_err(|err| format!("invalid month {year:04}-{month:02}: {err}"))?;
    let start = if monday_start {
        week_start_monday(first)?
    } else {
        week_start_sunday(first)?
    };
    let mut grid = Vec::with_capacity(42);
    for offset in 0..42_i32 {
        grid.push(add_days(start, offset)?);
    }
    Ok(grid)
}

/// Returns the full English month name for `1..=12`.
#[cfg(feature = "calendar-ui")]
#[must_use]
pub const fn month_name(month: i8) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Unknown",
    }
}

/// Returns the 3-letter weekday abbreviation (`Mon`..`Sun`).
#[cfg(feature = "calendar-ui")]
#[must_use]
pub const fn weekday_short(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    }
}

/// Half-open minute-of-day interval `[start_min, end_min)` for day/week overlap packing.
#[cfg(feature = "calendar-ui")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeInterval {
    /// Caller-supplied stable interval identifier.
    pub id: u64,
    /// Inclusive start minute from midnight (`0..=1440`).
    pub start_min: u16,
    /// Exclusive end minute from midnight (`0..=1440`).
    pub end_min: u16,
}

/// Sweep-line column placement for a [`TimeInterval`] inside its overlap cluster.
#[cfg(feature = "calendar-ui")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedInterval {
    /// Caller-supplied stable interval identifier.
    pub id: u64,
    /// Zero-based assigned column within the overlap cluster.
    pub column: usize,
    /// Total columns used by the overlap cluster (`>= 1`).
    pub total_columns: usize,
}

/// Assigns non-overlapping side-by-side columns to minute intervals using a sweep-line cluster pass.
#[cfg(feature = "calendar-ui")]
#[must_use]
pub fn layout_overlapping_intervals(intervals: &[TimeInterval]) -> Vec<PlacedInterval> {
    if intervals.is_empty() {
        return Vec::new();
    }
    let mut sorted = intervals.to_vec();
    sorted.sort_by_key(|iv| (iv.start_min, std::cmp::Reverse(iv.end_min), iv.id));

    let mut out = Vec::with_capacity(sorted.len());
    let mut cluster: Vec<(u64, usize)> = Vec::new();
    let mut col_ends: Vec<u16> = Vec::new();
    let mut cluster_end: u16 = 0;

    let flush = |cluster: &mut Vec<(u64, usize)>,
                 col_ends: &mut Vec<u16>,
                 out: &mut Vec<PlacedInterval>| {
        let total = col_ends.len().max(1);
        for (id, column) in cluster.drain(..) {
            out.push(PlacedInterval {
                id,
                column,
                total_columns: total,
            });
        }
        col_ends.clear();
    };

    for iv in sorted {
        let end = iv.end_min.max(iv.start_min.saturating_add(15));
        if !cluster.is_empty() && iv.start_min >= cluster_end {
            flush(&mut cluster, &mut col_ends, &mut out);
        }
        let col = if let Some(idx) = col_ends.iter().position(|&c_end| c_end <= iv.start_min) {
            col_ends[idx] = end;
            idx
        } else {
            col_ends.push(end);
            col_ends.len() - 1
        };
        cluster_end = cluster_end.max(end);
        cluster.push((iv.id, col));
    }
    flush(&mut cluster, &mut col_ends, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_millis_formats_canonical_utc() {
        let ts = Timestamp::from_millisecond(1_700_000_000_123).expect("valid ts");
        assert_eq!(format_rfc3339_millis(ts), "2023-11-14T22:13:20.123Z");
    }

    #[test]
    fn month_clamping_handles_leap_and_non_leap_years() {
        let jan31_leap = Date::constant(2024, 1, 31);
        assert_eq!(
            add_months_clamped(jan31_leap, 1).unwrap(),
            Date::constant(2024, 2, 29)
        );
        let jan31_common = Date::constant(2025, 1, 31);
        assert_eq!(
            add_months_clamped(jan31_common, 1).unwrap(),
            Date::constant(2025, 2, 28)
        );
    }

    #[cfg(feature = "calendar-ui")]
    #[test]
    fn iso_week_and_month_grid_are_exact() {
        let d = Date::constant(2026, 12, 20);
        assert_eq!(iso_week_key(d), "2026-W51");
        assert_eq!(month_key(d), "2026-12");
        let grid = build_month_grid(2026, 12, true).unwrap();
        assert_eq!(grid.len(), 42);
        assert_eq!(grid[0].weekday(), Weekday::Monday);
    }

    #[cfg(feature = "calendar-ui")]
    #[test]
    fn sweep_line_packs_overlapping_intervals() {
        let placed = layout_overlapping_intervals(&[
            TimeInterval { id: 1, start_min: 540, end_min: 600 },
            TimeInterval { id: 2, start_min: 570, end_min: 630 },
            TimeInterval { id: 3, start_min: 660, end_min: 720 },
        ]);
        assert_eq!(placed.len(), 3);
        assert_eq!(placed[0].total_columns, 2);
        assert_eq!(placed[1].total_columns, 2);
        assert_eq!(placed[2].total_columns, 1);
    }

    #[cfg(feature = "tz")]
    #[test]
    fn iana_timezone_validation_and_local_day_rollover() {
        assert!(is_valid_iana_timezone("UTC"));
        assert!(is_valid_iana_timezone("America/New_York"));
        assert!(is_valid_iana_timezone("Asia/Tokyo"));
        assert!(!is_valid_iana_timezone(""));
        assert!(!is_valid_iana_timezone("Mars/Olympus_Mons"));

        let iso = "2026-06-15T16:30:00Z";
        assert_eq!(
            local_day_key_from_rfc3339(iso, "Asia/Tokyo").unwrap(),
            "2026-06-16"
        );
        assert_eq!(
            local_day_key_from_rfc3339(iso, "America/Los_Angeles").unwrap(),
            "2026-06-15"
        );
        let ts = parse_rfc3339(iso).unwrap();
        assert_eq!(
            current_and_previous_local_day_keys(ts, "Asia/Tokyo").unwrap(),
            ("2026-06-16".to_owned(), "2026-06-15".to_owned())
        );
    }

    #[cfg(feature = "tz")]
    #[test]
    fn unambiguous_local_utc_rejects_dst_gap_and_fold() {
        // 2026-03-08 02:30 does not exist in America/New_York (spring-forward gap).
        assert!(resolve_unambiguous_local_utc(
            Date::constant(2026, 3, 8),
            Time::constant(2, 30, 0, 0),
            "America/New_York",
        )
        .is_err());

        // 2026-11-01 01:30 occurs twice in America/New_York (fall-back fold).
        assert!(resolve_unambiguous_local_utc(
            Date::constant(2026, 11, 1),
            Time::constant(1, 30, 0, 0),
            "America/New_York",
        )
        .is_err());

        // Normal afternoon wall-clock time resolves unambiguously.
        let ts = resolve_unambiguous_local_utc(
            Date::constant(2026, 6, 15),
            Time::constant(10, 0, 0, 0),
            "America/New_York",
        )
        .unwrap();
        assert_eq!(ts.to_string(), "2026-06-15T14:00:00Z");

        let (start, end) =
            local_day_utc_bounds_rfc3339(Date::constant(2026, 6, 15), "Asia/Tokyo").unwrap();
        assert_eq!(start, "2026-06-14T15:00:00Z");
        assert_eq!(end, "2026-06-15T14:59:59.999Z");
    }
}
