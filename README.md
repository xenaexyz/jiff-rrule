# jiff-rrule

**RFC 5545 recurrence for Rust, built on [`jiff`](https://github.com/BurntSushi/jiff).**

`jiff-rrule` is an independent community crate. It is not affiliated with the `jiff` project or BurntSushi.

```toml
[dependencies]
jiff-rrule = "0.1"
```

## Features

| Feature | Default | Description |
|---|---:|---|
| `tz` | Yes | Enables system and bundled IANA time-zone lookups through `jiff`. |
| `serde` | Yes | Enables optional `Serialize` / `Deserialize` support for recurrence and interval types. |
| `calendar-ui` | Yes | Enables month grids, display names, and overlap interval packing. |
| `exrule` | No | Enables obsolete RFC 2445 `EXRULE` exclusion rules in `RRuleSet`. |

For recurrence without `serde` or calendar UI helpers:

```toml
[dependencies]
jiff-rrule = { version = "0.1", default-features = false, features = ["tz"] }
```

## Quickstart

```rust
use jiff_rrule::rrule::RRule;
use jiff_rrule::{Date, Time, TimeZone, Timestamp};

let tz = TimeZone::get("America/New_York")?;
let start = Date::constant(2026, 1, 1)
    .to_datetime(Time::constant(9, 0, 0, 0))
    .to_zoned_datetime(tz)?;
let range_end: Timestamp = "2027-01-01T00:00:00Z".parse()?;

let rule = RRule::parse("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=12")?;
let last_weekdays = rule.expand_in_range(&start, start.timestamp(), range_end, 12)?;
assert_eq!(last_weekdays.len(), 12);

let first = rule.next_after(&start, start.timestamp(), true)?.unwrap();
assert!(rule.matches(&start, first.timestamp())?);
let previous = rule.prev_before(&start, last_weekdays[1].timestamp(), false)?.unwrap();
assert_eq!(previous.timestamp(), first.timestamp());
# Ok::<(), Box<dyn std::error::Error>>(())
```

The API includes parsing and formatting, RFC 5545 structural validation, range expansion, direct membership checks, cursor navigation, `RDATE` / `EXDATE`, and optional `EXRULE` support.

## Release benchmark

Measured with `cargo +1.98.1 run --release` on Windows against `occur 0.2.1` (jiff) and `rrule 0.14.0` (chrono + chrono-tz). Ratios above `1.00x` mean `jiff-rrule` was faster for that scenario. These are historical comparison results; none of the comparison crates are dependencies of `jiff-rrule`.

| Scenario | `jiff-rrule` | `occur 0.2.1` | `rrule 0.14.0` | vs `occur` | vs `rrule` |
|---|---:|---:|---:|---:|---:|
| Parse `DTSTART` + `RRULE` | **1.19 us** | 5.43 us | 5.42 us | **4.57x** | **4.56x** |
| Daily 1,000 (UTC) | **91.23 us** | 334.56 us | 345.56 us | **3.67x** | **3.79x** |
| Weekly MO,WE,FR 1,000 (NY DST) | **273.28 us** | 283.55 us | 334.00 us | **1.04x** | **1.22x** |
| Monthly last weekday 120 (NY) | **64.61 us** | 163.40 us | 141.85 us | **2.53x** | **2.20x** |
| Yearly 1MO Jan/Jun/Dec 60 (NY) | **27.30 us** | 36.05 us | 91.80 us | **1.32x** | **3.36x** |
| Far-future +5y Daily (10) | **2.69 us** | 8.82 us | 553.62 us | **3.28x** | **205.73x** |
| Far-future +5y Weekly (10) | **3.53 us** | 7.77 us | 220.18 us | **2.20x** | **62.43x** |

The original benchmark source is retained in [`benchmarks/rrule-bench`](benchmarks/rrule-bench) as an archive. It is not a Cargo package and is excluded from the published crate.

## License

Licensed under the [MIT License](LICENSE-MIT).
