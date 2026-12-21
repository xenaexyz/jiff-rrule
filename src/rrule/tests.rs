//! Conformance, DST, fast-seek, round-trip, and adversarial tests for `jiff_rrule::rrule`.

#[cfg(feature = "tz")]
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::Timestamp;

use super::{RRule, RRuleError, RRuleSet};

fn utc(iso: &str) -> jiff::ZonedDateTime {
    iso.parse::<Timestamp>()
        .unwrap()
        .to_zoned_datetime(TimeZone::UTC)
}

#[cfg(feature = "tz")]
fn zoned(y: i16, m: i8, d: i8, h: i8, min: i8, tz_name: &str) -> jiff::ZonedDateTime {
    let tz = TimeZone::get(tz_name).unwrap();
    Date::constant(y, m, d)
        .to_datetime(Time::constant(h, min, 0, 0))
        .to_zoned_datetime(tz)
        .unwrap()
}

#[test]
fn expands_weekly_with_byday_and_wkst() {
    let rule = RRule::parse("RRULE:FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,WE,FR;COUNT=4;WKST=SU").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-05-01T09:00:00Z"),
            "2026-05-01T00:00:00Z".parse().unwrap(),
            "2026-06-01T00:00:00Z".parse().unwrap(),
            100,
        )
        .unwrap();
    let days: Vec<String> = occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2026-05-01", "2026-05-04", "2026-05-06", "2026-05-08"]);
}

#[test]
fn expands_weekly_interval_gt_1_and_skips_off_weeks() {
    let rule = RRule::parse("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;COUNT=4").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-01-06T10:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2026-03-01T00:00:00Z".parse().unwrap(),
            20,
        )
        .unwrap();
    let days: Vec<String> = occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2026-01-06", "2026-01-08", "2026-01-20", "2026-01-22"]);
}

#[test]
fn expands_monthly_last_friday_and_bysetpos() {
    let rule = RRule::parse("FREQ=MONTHLY;BYDAY=-1FR;COUNT=3").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-01-01T10:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2026-06-01T00:00:00Z".parse().unwrap(),
            100,
        )
        .unwrap();
    let days: Vec<String> = occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2026-01-30", "2026-02-27", "2026-03-27"]);

    let last_workday = RRule::parse("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=4").unwrap();
    let occs2 = last_workday
        .expand_in_range(
            &utc("2026-01-01T10:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2026-06-01T00:00:00Z".parse().unwrap(),
            100,
        )
        .unwrap();
    let days2: Vec<String> = occs2.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days2, vec!["2026-01-30", "2026-02-27", "2026-03-31", "2026-04-30"]);
}

#[test]
fn supports_multiple_bysetpos_positive_and_negative() {
    let rule = RRule::parse("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=1,-1;COUNT=4").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2026-04-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let days: Vec<String> = occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2026-01-01", "2026-01-30", "2026-02-02", "2026-02-27"]);
}

#[test]
fn supports_byweekno_byyearday_and_leap_day() {
    let week20 = RRule::parse("FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO;COUNT=2").unwrap();
    let occs = week20
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2028-01-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert_eq!(occs.len(), 2);
    assert_eq!(occs[0].date().to_string(), "2026-05-11");

    // 2026 is a 53-week ISO year; 2027 is a 52-week ISO year.
    let week53 = RRule::parse("FREQ=YEARLY;BYWEEKNO=53;BYDAY=MO;COUNT=2").unwrap();
    let occs_w53 = week53
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2033-01-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert_eq!(occs_w53.len(), 2);
    assert_eq!(occs_w53[0].date().to_string(), "2026-12-28");
    assert_eq!(occs_w53[1].date().to_string(), "2032-12-27");

    let last_day = RRule::parse("FREQ=YEARLY;BYYEARDAY=-1;COUNT=2").unwrap();
    let occs2 = last_day
        .expand_in_range(
            &utc("2024-01-01T08:00:00Z"),
            "2024-01-01T00:00:00Z".parse().unwrap(),
            "2027-01-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let days: Vec<String> = occs2.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2024-12-31", "2025-12-31"]);

    let leap = RRule::parse("FREQ=YEARLY;COUNT=2").unwrap();
    let occs3 = leap
        .expand_in_range(
            &utc("2024-02-29T12:00:00Z"),
            "2024-01-01T00:00:00Z".parse().unwrap(),
            "2033-01-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let leap_days: Vec<String> = occs3.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(leap_days, vec!["2024-02-29", "2028-02-29"]);
}

#[test]
fn expands_byhour_byminute_and_bysecond() {
    let rule = RRule::parse("FREQ=DAILY;BYHOUR=9,17;BYMINUTE=0,30;BYSECOND=0;COUNT=5").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-06-01T09:00:00Z"),
            "2026-06-01T00:00:00Z".parse().unwrap(),
            "2026-06-05T00:00:00Z".parse().unwrap(),
            20,
        )
        .unwrap();
    let times: Vec<String> = occs.iter().map(|z| z.timestamp().to_string()).collect();
    assert_eq!(
        times,
        vec![
            "2026-06-01T09:00:00Z",
            "2026-06-01T09:30:00Z",
            "2026-06-01T17:00:00Z",
            "2026-06-01T17:30:00Z",
            "2026-06-02T09:00:00Z",
        ]
    );
}

#[test]
fn supports_nth_helper_and_until_variants() {
    let rule = RRule::parse("FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=5").unwrap();
    let third = rule.nth(&utc("2026-05-01T09:00:00Z"), 2).unwrap().unwrap();
    assert_eq!(third.date().to_string(), "2026-05-06");
    assert_eq!(rule.nth(&utc("2026-05-01T09:00:00Z"), 5).unwrap(), None);

    let until_date = RRule::parse("FREQ=DAILY;UNTIL=20260503").unwrap();
    let occs = until_date
        .expand_in_range(
            &utc("2026-05-01T09:00:00Z"),
            "2026-05-01T00:00:00Z".parse().unwrap(),
            "2026-05-10T00:00:00Z".parse().unwrap(),
            20,
        )
        .unwrap();
    assert_eq!(occs.len(), 3);

    let until_utc = RRule::parse("FREQ=DAILY;UNTIL=20260503T085959Z").unwrap();
    let occs2 = until_utc
        .expand_in_range(
            &utc("2026-05-01T09:00:00Z"),
            "2026-05-01T00:00:00Z".parse().unwrap(),
            "2026-05-10T00:00:00Z".parse().unwrap(),
            20,
        )
        .unwrap();
    assert_eq!(occs2.len(), 2);
}

#[cfg(feature = "tz")]
#[test]
fn preserves_wall_clock_and_dedups_hourly_across_dst() {
    let start = zoned(2026, 3, 7, 9, 0, "America/New_York");
    let daily = RRule::parse("FREQ=DAILY;COUNT=3").unwrap();
    let occs = daily
        .expand_in_range(&start, start.timestamp(), "2026-03-15T00:00:00Z".parse().unwrap(), 10)
        .unwrap();
    assert_eq!(occs.len(), 3);
    assert_eq!(occs[0].timestamp().to_string(), "2026-03-07T14:00:00Z");
    assert_eq!(occs[1].timestamp().to_string(), "2026-03-08T13:00:00Z");
    assert_eq!(occs[2].timestamp().to_string(), "2026-03-09T13:00:00Z");

    let hourly_start = zoned(2026, 3, 8, 0, 30, "America/New_York");
    let hourly = RRule::parse("FREQ=HOURLY;COUNT=6").unwrap();
    let h_occs = hourly
        .expand_in_range(
            &hourly_start,
            hourly_start.timestamp(),
            "2026-03-09T00:00:00Z".parse().unwrap(),
            20,
        )
        .unwrap();
    let mut ts: Vec<Timestamp> = h_occs.iter().map(|z| z.timestamp()).collect();
    let len_before = ts.len();
    ts.sort();
    ts.dedup();
    assert_eq!(ts.len(), len_before, "hourly spring-forward must not emit duplicate UTC instants");
}

#[cfg(feature = "tz")]
#[test]
fn preserves_wall_clock_across_berlin_sydney_and_tokyo() {
    // Europe/Berlin fall-back on 2026-10-25 (CEST +02:00 -> CET +01:00).
    let berlin_start = zoned(2026, 10, 24, 9, 0, "Europe/Berlin");
    let daily = RRule::parse("FREQ=DAILY;COUNT=3").unwrap();
    let b_occs = daily
        .expand_in_range(
            &berlin_start,
            berlin_start.timestamp(),
            "2026-11-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert_eq!(b_occs[0].timestamp().to_string(), "2026-10-24T07:00:00Z");
    assert_eq!(b_occs[1].timestamp().to_string(), "2026-10-25T08:00:00Z");
    assert_eq!(b_occs[2].timestamp().to_string(), "2026-10-26T08:00:00Z");

    // Australia/Sydney spring-forward on 2026-10-04 (AEST +10:00 -> AEDT +11:00).
    let sydney_start = zoned(2026, 10, 3, 9, 0, "Australia/Sydney");
    let s_occs = daily
        .expand_in_range(
            &sydney_start,
            sydney_start.timestamp(),
            "2026-10-10T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert_eq!(s_occs[0].timestamp().to_string(), "2026-10-02T23:00:00Z");
    assert_eq!(s_occs[1].timestamp().to_string(), "2026-10-03T22:00:00Z");
    assert_eq!(s_occs[2].timestamp().to_string(), "2026-10-04T22:00:00Z");

    // Asia/Tokyo has no DST; UTC offset stays +09:00.
    let tokyo_start = zoned(2026, 3, 7, 9, 0, "Asia/Tokyo");
    let t_occs = daily
        .expand_in_range(
            &tokyo_start,
            tokyo_start.timestamp(),
            "2026-03-15T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert_eq!(t_occs[0].timestamp().to_string(), "2026-03-07T00:00:00Z");
    assert_eq!(t_occs[1].timestamp().to_string(), "2026-03-08T00:00:00Z");
    assert_eq!(t_occs[2].timestamp().to_string(), "2026-03-09T00:00:00Z");
}

#[test]
fn fast_seek_far_future_and_unsatisfiable_terminate() {
    let daily = RRule::parse("FREQ=DAILY").unwrap();
    let occs = daily
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2040-06-01T00:00:00Z".parse().unwrap(),
            "2040-06-11T00:00:00Z".parse().unwrap(),
            50,
        )
        .unwrap();
    assert_eq!(occs.len(), 10);
    assert_eq!(occs[0].date().to_string(), "2040-06-01");

    let weekly = RRule::parse("FREQ=WEEKLY;BYDAY=MO,WE,FR").unwrap();
    let w_occs = weekly
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2040-06-01T00:00:00Z".parse().unwrap(),
            "2040-06-15T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert_eq!(w_occs.len(), 6);
    assert_eq!(w_occs[0].date().to_string(), "2040-06-01");

    let impossible = RRule::parse("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30").unwrap();
    let none = impossible
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2100-01-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert!(none.is_empty());
}

#[test]
fn handles_rruleset_until_display_roundtrip_and_errors() {
    let set = RRuleSet::parse(
        "RRULE:FREQ=DAILY;COUNT=4\nRDATE:20260510T090000Z\nEXDATE:20260502T090000Z",
    )
    .unwrap();
    let occs = set
        .expand_in_range(
            &utc("2026-05-01T09:00:00Z"),
            "2026-05-01T00:00:00Z".parse().unwrap(),
            "2026-05-15T00:00:00Z".parse().unwrap(),
            20,
        )
        .unwrap();
    let days: Vec<String> = occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2026-05-01", "2026-05-03", "2026-05-04", "2026-05-10"]);

    let complex = RRule::parse(
        "FREQ=YEARLY;INTERVAL=2;BYMONTH=1,6;BYDAY=-1FR;BYSETPOS=-1;UNTIL=20301231T235959;WKST=SU",
    )
    .unwrap();
    assert_eq!(RRule::parse(&complex.to_string()), Ok(complex));

    assert_eq!(RRule::parse(""), Err(RRuleError::Empty));
    assert_eq!(RRule::parse("INTERVAL=2"), Err(RRuleError::MissingFreq));
    assert_eq!(
        RRule::parse("FREQ=DAILY;COUNT=2;UNTIL=20260503"),
        Err(RRuleError::ConflictingCountAndUntil)
    );
    assert!(RRule::parse("FREQ=DAILY;INTERVAL=0").is_err());
    assert!(RRule::parse("FREQ=MONTHLY;BYDAY=0MO").is_err());
    assert!(RRule::parse("FREQ=MONTHLY;BYMONTHDAY=0").is_err());
    assert!(RRule::parse("FREQ=MONTHLY;BYSETPOS=0").is_err());

    let rule = RRule::parse("FREQ=DAILY").unwrap();
    let ts: Timestamp = "2026-05-01T00:00:00Z".parse().unwrap();
    assert_eq!(
        rule.expand_in_range(&utc("2026-05-01T09:00:00Z"), ts, ts, 5),
        Err(RRuleError::InvalidRange)
    );
}

#[test]
fn rejects_non_ascii_and_invalid_rfc5545_combinations_without_panicking() {
    assert!(RRule::parse("FREQ=MONTHLY;BYDAY=\u{00E9}a").is_err());
    assert!(RRule::parse("FREQ=DAILY;UNTIL=20260\u{00E9}1T120000Z").is_err());
    assert!(RRule::parse("FREQ=DAILY;UNTIL=20260\u{00E9}1T120000").is_err());
    assert!(RRule::parse("a\u{65E5}\u{672C}").is_err());
    assert!(RRuleSet::parse("EXDATE:20260\u{00E9}1T120000Z").is_err());

    // Duplicate parameters and RFC 5545 Section 3.3.10 structural constraints.
    assert!(RRule::parse("FREQ=DAILY;FREQ=WEEKLY").is_err());
    assert!(RRule::parse("FREQ=WEEKLY;BYDAY=1MO").is_err());
    assert!(RRule::parse("FREQ=DAILY;BYDAY=1MO").is_err());
    assert!(RRule::parse("FREQ=MONTHLY;BYWEEKNO=1").is_err());
    assert!(RRule::parse("FREQ=WEEKLY;BYMONTHDAY=1").is_err());
    assert!(RRule::parse("FREQ=MONTHLY;BYYEARDAY=1").is_err());
    assert!(RRule::parse("FREQ=DAILY;INTERVAL=+2").is_err());
    assert!(RRule::parse("FREQ=DAILY;COUNT=+3").is_err());

    // FromStr for RRuleSet.
    let parsed: RRuleSet = "RRULE:FREQ=DAILY;COUNT=2".parse().unwrap();
    assert_eq!(parsed.rrules.len(), 1);
}

#[test]
fn filtered_daily_resets_empty_streak_past_11_years_and_nth_past_2100() {
    // Previously terminated after 4,001 cumulative non-matching days (~11 years).
    let rule = RRule::parse("FREQ=DAILY;BYMONTH=1;BYDAY=MO").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-01-05T09:00:00Z"),
            "2026-01-05T00:00:00Z".parse().unwrap(),
            "2050-01-01T00:00:00Z".parse().unwrap(),
            200,
        )
        .unwrap();
    assert!(
        occs.last().unwrap().date().year() >= 2049,
        "filtered daily rule must not stop early at ~2037"
    );

    // Previously returned Ok(None) for occurrences past 2100-01-01.
    let yearly = RRule::parse("FREQ=YEARLY;COUNT=100").unwrap();
    let ninetieth = yearly.nth(&utc("2026-01-01T00:00:00Z"), 90).unwrap().unwrap();
    assert_eq!(ninetieth.date().year(), 2116);
}

#[test]
fn weekno_preserves_year_boundary_spillover_days() {
    // ISO week 1 of 2026 (WKST=MO) starts on 2025-12-29.
    let w1 = RRule::parse("FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO;COUNT=1").unwrap();
    let occs = w1
        .expand_in_range(
            &utc("2025-12-01T09:00:00Z"),
            "2025-12-01T00:00:00Z".parse().unwrap(),
            "2027-01-01T00:00:00Z".parse().unwrap(),
            5,
        )
        .unwrap();
    assert_eq!(occs[0].date().to_string(), "2025-12-29");
}

#[cfg(feature = "tz")]
#[test]
fn dedups_daily_byhour_across_spring_forward_gap() {
    // America/New_York 2026-03-08 02:15 shifts to 03:15 EDT, colliding with 03:15.
    let start = zoned(2026, 3, 8, 2, 15, "America/New_York");
    let rule = RRule::parse("FREQ=DAILY;BYHOUR=2,3;BYMINUTE=15;COUNT=3").unwrap();
    let occs = rule
        .expand_in_range(
            &start,
            start.timestamp(),
            "2026-03-10T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let mut ts: Vec<Timestamp> = occs.iter().map(|z| z.timestamp()).collect();
    let before = ts.len();
    ts.sort();
    ts.dedup();
    assert_eq!(ts.len(), before, "spring-forward gap must not duplicate UTC instant");
}

#[cfg(feature = "exrule")]
#[test]
fn exrule_excludes_beyond_old_1024_cap() {
    let set = RRuleSet::parse("RRULE:FREQ=DAILY;COUNT=60\nEXRULE:FREQ=HOURLY").unwrap();
    let occs = set
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2026-04-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    assert!(occs.is_empty());
}

#[cfg(feature = "tz")]
#[test]
fn parses_dtstart_tzid_and_value_date_parameters() {
    let set = RRuleSet::parse(
        "DTSTART;TZID=America/New_York:20260307T090000\n\
         RRULE:FREQ=DAILY;COUNT=4\n\
         RDATE;TZID=America/New_York:20260312T100000\n\
         EXDATE;TZID=America/New_York:20260308T090000",
    )
    .unwrap();
    let occs = set
        .expand(
            "2026-03-01T00:00:00Z".parse().unwrap(),
            "2026-03-20T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let ts: Vec<String> = occs.iter().map(|z| z.timestamp().to_string()).collect();
    // 2026-03-08 is DST spring-forward in NY; 09:00 EST->EDT is excluded.
    assert_eq!(
        ts,
        vec![
            "2026-03-07T14:00:00Z",
            "2026-03-09T13:00:00Z",
            "2026-03-10T13:00:00Z",
            "2026-03-12T14:00:00Z",
        ]
    );

    // VALUE=DATE support on DTSTART and EXDATE.
    let date_set = RRuleSet::parse(
        "DTSTART;VALUE=DATE:20260501\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;VALUE=DATE:20260502",
    )
    .unwrap();
    let d_occs = date_set
        .expand(
            "2026-05-01T00:00:00Z".parse().unwrap(),
            "2026-05-10T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let days: Vec<String> = d_occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(days, vec!["2026-05-01", "2026-05-03"]);

    // Missing DTSTART returns an explicit error on expand().
    let no_start = RRuleSet::parse("RRULE:FREQ=DAILY;COUNT=2").unwrap();
    assert_eq!(
        no_start.expand(
            "2026-05-01T00:00:00Z".parse().unwrap(),
            "2026-05-10T00:00:00Z".parse().unwrap(),
            10,
        ),
        Err(RRuleError::MissingDtStart)
    );
}

#[test]
fn streaming_nth_closed_form_and_subdaily_utc_byhour_jump() {
    let daily = RRule::parse("FREQ=DAILY;INTERVAL=3").unwrap();
    let occ = daily.nth(&utc("2026-01-01T09:00:00Z"), 1_000).unwrap().unwrap();
    // 3000 days after 2026-01-01.
    assert_eq!(occ.date().to_string(), "2034-03-20");

    let weekly = RRule::parse("FREQ=WEEKLY;INTERVAL=2").unwrap();
    let w_occ = weekly.nth(&utc("2026-01-01T09:00:00Z"), 10).unwrap().unwrap();
    assert_eq!(w_occ.date().to_string(), "2026-05-21");

    let hourly = RRule::parse("FREQ=HOURLY;BYHOUR=9,17;COUNT=5").unwrap();
    let h_occs = hourly
        .expand_in_range(
            &utc("2026-06-01T09:00:00Z"),
            "2026-06-01T00:00:00Z".parse().unwrap(),
            "2026-06-10T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let times: Vec<String> = h_occs.iter().map(|z| z.timestamp().to_string()).collect();
    assert_eq!(
        times,
        vec![
            "2026-06-01T09:00:00Z",
            "2026-06-01T17:00:00Z",
            "2026-06-02T09:00:00Z",
            "2026-06-02T17:00:00Z",
            "2026-06-03T09:00:00Z",
        ]
    );

    let set = RRuleSet::parse("RRULE:FREQ=DAILY;COUNT=5\nEXDATE:20260502T090000Z").unwrap();
    let second = set.nth(&utc("2026-05-01T09:00:00Z"), 1).unwrap().unwrap();
    assert_eq!(second.date().to_string(), "2026-05-03");

    let yearly_byday = RRule::parse("FREQ=YEARLY;BYDAY=1MO,-1FR;COUNT=4").unwrap();
    let y_occs = yearly_byday
        .expand_in_range(
            &utc("2026-01-01T09:00:00Z"),
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2029-01-01T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let y_days: Vec<String> = y_occs.iter().map(|z| z.date().to_string()).collect();
    assert_eq!(
        y_days,
        vec!["2026-01-05", "2026-12-25", "2027-01-04", "2027-12-31"]
    );
}

#[cfg(feature = "serde")]
#[test]
fn rrule_and_rruleset_implement_serde() {
    fn assert_serde<T: serde::Serialize + for<'de> serde::Deserialize<'de>>() {}
    assert_serde::<super::Frequency>();
    assert_serde::<super::ByDay>();
    assert_serde::<super::UntilValue>();
    assert_serde::<RRule>();
    assert_serde::<RRuleSet>();
}

#[test]
fn thermonuclear_edge_cases_ordering_quotes_and_display_roundtrip() {
    // 1. Unsorted BYHOUR in DAILY must emit in strict chronological order without duplicates.
    let rule = RRule::parse("FREQ=DAILY;BYHOUR=17,9,17;COUNT=3").unwrap();
    let occs = rule
        .expand_in_range(
            &utc("2026-06-01T08:00:00Z"),
            "2026-06-01T00:00:00Z".parse().unwrap(),
            "2026-06-05T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let times: Vec<String> = occs.iter().map(|z| z.timestamp().to_string()).collect();
    assert_eq!(
        times,
        vec![
            "2026-06-01T09:00:00Z",
            "2026-06-01T17:00:00Z",
            "2026-06-02T09:00:00Z",
        ]
    );

    // 2. Huge INTERVAL (> i32::MAX) must not wrap to negative during fast-seek.
    let huge = RRule::parse("FREQ=MONTHLY;INTERVAL=3000000000").unwrap();
    let res = huge.expand_in_range(
        &utc("2026-01-01T09:00:00Z"),
        "2030-01-01T00:00:00Z".parse().unwrap(),
        "2031-01-01T00:00:00Z".parse().unwrap(),
        5,
    );
    assert!(res.is_ok() || matches!(res, Err(RRuleError::Overflow(_))));

    // 3. RRuleSet Display round-trip.
    let set = RRuleSet::parse(
        "DTSTART:20260501T090000Z\nRRULE:FREQ=DAILY;COUNT=4\nRDATE:20260510T090000Z\nEXDATE:20260502T090000Z",
    )
    .unwrap();
    let rendered = set.to_string();
    assert_eq!(RRuleSet::parse(&rendered).unwrap(), set);

    // 4. Single-pass RRuleSet::nth with EXDATEs on filtered rule.
    let filtered = RRuleSet::parse(
        "RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\nEXDATE:20260504T090000Z",
    )
    .unwrap();
    let second = filtered.nth(&utc("2026-05-01T09:00:00Z"), 1).unwrap().unwrap();
    assert_eq!(second.date().to_string(), "2026-05-06");
}

#[cfg(feature = "tz")]
#[test]
fn exdate_before_dtstart_and_quoted_tzid_resolve_correctly() {
    let set = RRuleSet::parse(
        "EXDATE:20260308T090000\n\
         DTSTART;TZID=\"America/New_York\":20260307T090000\n\
         RRULE:FREQ=DAILY;COUNT=3",
    )
    .unwrap();
    let occs = set
        .expand(
            "2026-03-01T00:00:00Z".parse().unwrap(),
            "2026-03-15T00:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
    let ts: Vec<String> = occs.iter().map(|z| z.timestamp().to_string()).collect();
    assert_eq!(ts, vec!["2026-03-07T14:00:00Z", "2026-03-09T13:00:00Z"]);
    assert_eq!(RRuleSet::parse(&set.to_string()).unwrap(), set);
}

#[test]
fn rrule_matches_next_after_and_prev_before() {
    let dt_start = utc("2026-05-01T09:00:00Z"); // Friday
    let rule = RRule::parse("FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=5").unwrap();
    // Occurrences: May 1 (Fri), May 4 (Mon), May 6 (Wed), May 8 (Fri), May 11 (Mon)

    // matches
    assert!(rule.matches(&dt_start, "2026-05-01T09:00:00Z".parse().unwrap()).unwrap());
    assert!(rule.matches(&dt_start, "2026-05-06T09:00:00Z".parse().unwrap()).unwrap());
    assert!(rule.matches(&dt_start, "2026-05-11T09:00:00Z".parse().unwrap()).unwrap());
    assert!(!rule.matches(&dt_start, "2026-05-05T09:00:00Z".parse().unwrap()).unwrap());
    assert!(!rule.matches(&dt_start, "2026-05-13T09:00:00Z".parse().unwrap()).unwrap()); // past COUNT
    assert!(!rule.matches(&dt_start, "2026-04-29T09:00:00Z".parse().unwrap()).unwrap()); // before dtstart

    // next_after (inclusive vs exclusive)
    let may6 = "2026-05-06T09:00:00Z".parse().unwrap();
    assert_eq!(
        rule.next_after(&dt_start, may6, true).unwrap().unwrap().date().to_string(),
        "2026-05-06"
    );
    assert_eq!(
        rule.next_after(&dt_start, may6, false).unwrap().unwrap().date().to_string(),
        "2026-05-08"
    );
    let may11 = "2026-05-11T09:00:00Z".parse().unwrap();
    assert!(rule.next_after(&dt_start, may11, false).unwrap().is_none());

    // prev_before (inclusive vs exclusive)
    assert_eq!(
        rule.prev_before(&dt_start, may6, true).unwrap().unwrap().date().to_string(),
        "2026-05-06"
    );
    assert_eq!(
        rule.prev_before(&dt_start, may6, false).unwrap().unwrap().date().to_string(),
        "2026-05-04"
    );
    assert_eq!(
        rule.prev_before(&dt_start, "2026-06-01T00:00:00Z".parse().unwrap(), true)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-11"
    );
    assert!(rule.prev_before(&dt_start, dt_start.timestamp(), false).unwrap().is_none());
}

#[test]
fn rruleset_matches_next_after_and_prev_before_with_exdate_and_rdate() {
    let dt_start = utc("2026-05-01T09:00:00Z");
    let set = RRuleSet::parse(
        "RRULE:FREQ=DAILY;COUNT=4\n\
         EXDATE:20260502T090000Z\n\
         RDATE:20260508T090000Z",
    )
    .unwrap();
    // Base DAILY COUNT=4: May 1, 2, 3, 4; minus EXDATE May 2; plus RDATE May 8:
    // Effective set: May 1, May 3, May 4, May 8.

    assert!(set.matches(&dt_start, "2026-05-01T09:00:00Z".parse().unwrap()).unwrap());
    assert!(!set.matches(&dt_start, "2026-05-02T09:00:00Z".parse().unwrap()).unwrap());
    assert!(set.matches(&dt_start, "2026-05-03T09:00:00Z".parse().unwrap()).unwrap());
    assert!(set.matches(&dt_start, "2026-05-08T09:00:00Z".parse().unwrap()).unwrap());

    assert_eq!(
        set.next_after(&dt_start, "2026-05-01T09:00:00Z".parse().unwrap(), false)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-03"
    );
    assert_eq!(
        set.next_after(&dt_start, "2026-05-04T09:00:00Z".parse().unwrap(), false)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-08"
    );
    assert_eq!(
        set.prev_before(&dt_start, "2026-05-03T09:00:00Z".parse().unwrap(), false)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-01"
    );
    assert_eq!(
        set.prev_before(&dt_start, "2026-05-10T00:00:00Z".parse().unwrap(), true)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-08"
    );
}

#[cfg(feature = "exrule")]
#[test]
fn rruleset_matches_next_after_and_prev_before_with_exrule() {
    let dt_start = utc("2026-05-01T09:00:00Z");
    let set = RRuleSet::parse(
        "RRULE:FREQ=DAILY;COUNT=5\n\
         EXDATE:20260502T090000Z\n\
         EXRULE:FREQ=DAILY;BYDAY=SU\n\
         RDATE:20260508T090000Z",
    )
    .unwrap();
    // Base DAILY COUNT=5: May 1 (Fri), 2 (Sat), 3 (Sun), 4 (Mon), 5 (Tue)
    // Minus EXDATE May 2, minus EXRULE Sun (May 3), plus RDATE May 8:
    // Effective set: May 1, May 4, May 5, May 8.

    assert!(!set.matches(&dt_start, "2026-05-03T09:00:00Z".parse().unwrap()).unwrap());
    assert_eq!(
        set.next_after(&dt_start, "2026-05-01T09:00:00Z".parse().unwrap(), false)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-04"
    );
    assert_eq!(
        set.prev_before(&dt_start, "2026-05-04T09:00:00Z".parse().unwrap(), false)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-01"
    );

    // Unbounded sub-daily EXRULE must never materialize to Timestamp::MAX during cursor queries.
    let hourly_ex = RRuleSet::parse(
        "RRULE:FREQ=DAILY;COUNT=3\n\
         EXRULE:FREQ=HOURLY;BYDAY=SA",
    )
    .unwrap();
    // May 1 (Fri), May 2 (Sat - excluded), May 3 (Sun)
    assert_eq!(
        hourly_ex
            .next_after(&dt_start, "2026-05-01T09:00:00Z".parse().unwrap(), false)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-03"
    );
    assert_eq!(
        hourly_ex
            .prev_before(&dt_start, jiff::Timestamp::MAX, true)
            .unwrap()
            .unwrap()
            .date()
            .to_string(),
        "2026-05-03"
    );
}
