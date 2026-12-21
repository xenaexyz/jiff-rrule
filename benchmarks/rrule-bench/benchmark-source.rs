use std::hint::black_box;
use std::str::FromStr;
use std::time::Instant;

use chrono::TimeZone as ChronoTimeZone;
use jiff_rrule::rrule::{RRule as JiffRRule, RRuleSet as JiffRRuleSet};
use jiff_rrule::{Date, Time, TimeZone, Timestamp};
use occur::sets::{RecurrenceSet as OccurSet, parse_dtstart as occur_parse_dtstart};
use rrule::{RRuleSet as CrateRRuleSet, Tz as RRuleTz};

fn bench_us<F: FnMut() -> usize>(iters: u32, mut f: F) -> (f64, usize) {
    let warm = f();
    black_box(warm);
    let start = Instant::now();
    let mut last = 0usize;
    for _ in 0..iters {
        last = black_box(f());
    }
    let elapsed_us = start.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(iters);
    (elapsed_us, last)
}

fn report3(
    scenario: &str,
    iters: u32,
    mut ours: impl FnMut() -> usize,
    mut occur_fn: impl FnMut() -> usize,
    mut rrule_fn: impl FnMut() -> usize,
) {
    let (ours_us, ours_n) = bench_us(iters, &mut ours);
    let (occur_us, occur_n) = bench_us(iters, &mut occur_fn);
    let (rrule_us, rrule_n) = bench_us(iters, &mut rrule_fn);
    let vs_rrule = rrule_us / ours_us.max(0.001);
    let vs_occur = occur_us / ours_us.max(0.001);
    println!(
        "| {scenario:<32} | {ours_us:>8.2} us (n={ours_n:<4}) | {occur_us:>8.2} us (n={occur_n:<4}) | {rrule_us:>8.2} us (n={rrule_n:<4}) | {vs_occur:>5.2}x | {vs_rrule:>5.2}x |"
    );
}

fn main() {
    let utc = TimeZone::UTC;
    let ny = TimeZone::get("America/New_York").expect("ny tz");

    let start_utc = Date::constant(2026, 1, 1)
        .to_datetime(Time::constant(9, 0, 0, 0))
        .to_zoned_datetime(utc)
        .expect("start_utc");
    let start_ny = Date::constant(2026, 1, 1)
        .to_datetime(Time::constant(9, 0, 0, 0))
        .to_zoned_datetime(ny.clone())
        .expect("start_ny");
    let far_end = Timestamp::new(2_524_608_000, 0).expect("2050-01-01");
    let seek_start = Date::constant(2031, 1, 1)
        .to_datetime(Time::constant(0, 0, 0, 0))
        .to_zoned_datetime(ny.clone())
        .expect("seek_start")
        .timestamp();
    let seek_end = Date::constant(2032, 1, 1)
        .to_datetime(Time::constant(0, 0, 0, 0))
        .to_zoned_datetime(ny)
        .expect("seek_end")
        .timestamp();

    let oc_seek_start = occur_parse_dtstart("TZID=America/New_York:20310101T000000").unwrap();
    let oc_seek_end = occur_parse_dtstart("TZID=America/New_York:20310115T000000").unwrap();
    let oc_seek_end_weekly = occur_parse_dtstart("TZID=America/New_York:20310201T000000").unwrap();

    let cr_start_ny = RRuleTz::America__New_York
        .with_ymd_and_hms(2026, 1, 1, 9, 0, 0)
        .unwrap();
    let cr_seek_start = RRuleTz::America__New_York
        .with_ymd_and_hms(2031, 1, 1, 0, 0, 0)
        .unwrap();

    println!("3-Way Benchmark (--release): jiff-rrule (jiff 1.1.0 + native rrule) vs occur 0.2.1 (jiff) vs rrule 0.14.0 (chrono + chrono-tz)");
    println!("Ratio columns: >1.00x means jiff-rrule is faster than that crate.");
    println!();
    println!(
        "| {:<32} | {:<18} | {:<18} | {:<18} | {:>6} | {:>6} |",
        "Scenario", "jiff-rrule", "occur 0.2.1", "rrule 0.14.0", "vs Occ", "vs Rrl"
    );
    println!(
        "|{:-<34}|{:-<20}|{:-<20}|{:-<20}|{:-<8}|{:-<8}|",
        "", "", "", "", "", ""
    );

    // 1. Parse DTSTART + RRULE (strictly apples-to-apples across all 3 crates)
    let rule_str = "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE,FR;UNTIL=20271231T235959Z";
    let ical_parse_str = format!("DTSTART:20260101T090000Z\nRRULE:{rule_str}");
    report3(
        "Parse DTSTART+RRULE",
        2_000,
        || usize::from(JiffRRuleSet::from_str(&ical_parse_str).is_ok()),
        || usize::from(OccurSet::parse(&ical_parse_str).is_ok()),
        || usize::from(CrateRRuleSet::from_str(&ical_parse_str).is_ok()),
    );

    // 2. Daily 1,000 occurrences (UTC)
    let r_daily = JiffRRule::from_str("FREQ=DAILY;COUNT=1000").unwrap();
    let oc_daily = OccurSet::parse("DTSTART:20260101T090000Z\nRRULE:FREQ=DAILY;COUNT=1000").unwrap();
    let cr_daily =
        CrateRRuleSet::from_str("DTSTART:20260101T090000Z\nRRULE:FREQ=DAILY;COUNT=1000").unwrap();
    report3(
        "Daily 1,000 (UTC)",
        200,
        || {
            r_daily
                .expand_in_range(&start_utc, start_utc.timestamp(), far_end, 1000)
                .unwrap()
                .len()
        },
        || oc_daily.iter().unwrap().take(1000).count(),
        || cr_daily.clone().all(1000).dates.len(),
    );

    // 3. Weekly BYDAY=MO,WE,FR 1,000 occurrences (America/New_York across DST)
    let r_weekly = JiffRRule::from_str("FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=1000").unwrap();
    let oc_weekly = OccurSet::parse(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=1000",
    )
    .unwrap();
    let cr_weekly = CrateRRuleSet::from_str(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=1000",
    )
    .unwrap();
    report3(
        "Weekly MO,WE,FR 1,000 (NY DST)",
        100,
        || {
            r_weekly
                .expand_in_range(&start_ny, start_ny.timestamp(), far_end, 1000)
                .unwrap()
                .len()
        },
        || oc_weekly.iter().unwrap().take(1000).count(),
        || cr_weekly.clone().all(1000).dates.len(),
    );

    // 4. Monthly BYSETPOS=-1 last weekday of month (120 = 10 years, NY)
    let r_last_wd =
        JiffRRule::from_str("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=120").unwrap();
    let oc_last_wd = OccurSet::parse(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=120",
    )
    .unwrap();
    let cr_last_wd = CrateRRuleSet::from_str(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=120",
    )
    .unwrap();
    report3(
        "Monthly last weekday 120 (NY)",
        100,
        || {
            r_last_wd
                .expand_in_range(&start_ny, start_ny.timestamp(), far_end, 120)
                .unwrap()
                .len()
        },
        || oc_last_wd.iter().unwrap().take(120).count(),
        || cr_last_wd.clone().all(120).dates.len(),
    );

    // 5. Yearly BYMONTH=1,6,12;BYDAY=1MO (60 occurrences = 20 years, NY)
    let r_yearly =
        JiffRRule::from_str("FREQ=YEARLY;BYMONTH=1,6,12;BYDAY=1MO;COUNT=60").unwrap();
    let oc_yearly = OccurSet::parse(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=YEARLY;BYMONTH=1,6,12;BYDAY=1MO;COUNT=60",
    )
    .unwrap();
    let cr_yearly = CrateRRuleSet::from_str(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=YEARLY;BYMONTH=1,6,12;BYDAY=1MO;COUNT=60",
    )
    .unwrap();
    report3(
        "Yearly 1MO Jan/Jun/Dec 60 (NY)",
        100,
        || {
            r_yearly
                .expand_in_range(&start_ny, start_ny.timestamp(), far_end, 60)
                .unwrap()
                .len()
        },
        || oc_yearly.iter().unwrap().take(60).count(),
        || cr_yearly.clone().all(60).dates.len(),
    );

    // 6. Far-future seek: Daily, range_start +5 years, no COUNT, limit 10
    let r_seek_daily = JiffRRule::from_str("FREQ=DAILY").unwrap();
    let oc_seek_daily =
        OccurSet::parse("DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=DAILY").unwrap();
    let cr_seek_daily = rrule::RRule::new(rrule::Frequency::Daily)
        .build(cr_start_ny)
        .unwrap();
    report3(
        "Far-future +5y Daily (10)",
        200,
        || {
            r_seek_daily
                .expand_in_range(&start_ny, seek_start, seek_end, 10)
                .unwrap()
                .len()
        },
        || {
            oc_seek_daily
                .between(&oc_seek_start, &oc_seek_end)
                .unwrap()
                .into_iter()
                .take(10)
                .count()
        },
        || {
            cr_seek_daily
                .into_iter()
                .skip_while(|d| *d < cr_seek_start)
                .take(10)
                .count()
        },
    );

    // 7. Far-future seek: Weekly BYDAY=MO,WE,FR, range_start +5 years, no COUNT, limit 10
    let r_seek_weekly = JiffRRule::from_str("FREQ=WEEKLY;BYDAY=MO,WE,FR").unwrap();
    let oc_seek_weekly = OccurSet::parse(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR",
    )
    .unwrap();
    let cr_seek_weekly = CrateRRuleSet::from_str(
        "DTSTART;TZID=America/New_York:20260101T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR",
    )
    .unwrap();
    report3(
        "Far-future +5y Weekly (10)",
        200,
        || {
            r_seek_weekly
                .expand_in_range(&start_ny, seek_start, seek_end, 10)
                .unwrap()
                .len()
        },
        || {
            oc_seek_weekly
                .between(&oc_seek_start, &oc_seek_end_weekly)
                .unwrap()
                .into_iter()
                .take(10)
                .count()
        },
        || {
            cr_seek_weekly
                .into_iter()
                .skip_while(|d| *d < cr_seek_start)
                .take(10)
                .count()
        },
    );
}
