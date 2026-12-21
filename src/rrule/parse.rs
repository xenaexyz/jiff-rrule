//! Strict, allocation-light, UTF-8-safe RFC 5545 parser for `RRule` and `RRuleSet`.

use std::str::FromStr;

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::Timestamp;

use super::types::{ByDay, Frequency, RRule, RRuleError, RRuleSet, UntilValue};

impl FromStr for Frequency {
    type Err = RRuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("SECONDLY") {
            Ok(Self::Secondly)
        } else if t.eq_ignore_ascii_case("MINUTELY") {
            Ok(Self::Minutely)
        } else if t.eq_ignore_ascii_case("HOURLY") {
            Ok(Self::Hourly)
        } else if t.eq_ignore_ascii_case("DAILY") {
            Ok(Self::Daily)
        } else if t.eq_ignore_ascii_case("WEEKLY") {
            Ok(Self::Weekly)
        } else if t.eq_ignore_ascii_case("MONTHLY") {
            Ok(Self::Monthly)
        } else if t.eq_ignore_ascii_case("YEARLY") {
            Ok(Self::Yearly)
        } else {
            Err(RRuleError::UnsupportedFreq(t.to_owned()))
        }
    }
}

impl FromStr for ByDay {
    type Err = RRuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.len() < 2 || !trimmed.is_ascii() {
            return Err(RRuleError::InvalidValue {
                param: "BYDAY",
                value: s.to_owned(),
            });
        }
        let split = trimmed.len() - 2;
        let (ord_str, day_str) = trimmed.split_at(split);
        let weekday = parse_weekday(day_str)?;
        let ordinal = if ord_str.is_empty() {
            None
        } else {
            let ord = ord_str.parse::<i8>().map_err(|_| RRuleError::InvalidValue {
                param: "BYDAY",
                value: s.to_owned(),
            })?;
            if ord == 0 || !(-53..=53).contains(&ord) {
                return Err(RRuleError::OutOfRange {
                    param: "BYDAY",
                    value: s.to_owned(),
                });
            }
            Some(ord)
        };
        Ok(Self { weekday, ordinal })
    }
}

impl FromStr for RRule {
    type Err = RRuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl FromStr for RRuleSet {
    type Err = RRuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

// Bit flags for duplicate-parameter rejection in RRule::parse.
const SEEN_FREQ: u16 = 1 << 0;
const SEEN_INTERVAL: u16 = 1 << 1;
const SEEN_COUNT: u16 = 1 << 2;
const SEEN_UNTIL: u16 = 1 << 3;
const SEEN_BYMONTH: u16 = 1 << 4;
const SEEN_BYWEEKNO: u16 = 1 << 5;
const SEEN_BYYEARDAY: u16 = 1 << 6;
const SEEN_BYMONTHDAY: u16 = 1 << 7;
const SEEN_BYDAY: u16 = 1 << 8;
const SEEN_BYSETPOS: u16 = 1 << 9;
const SEEN_BYHOUR: u16 = 1 << 10;
const SEEN_BYMINUTE: u16 = 1 << 11;
const SEEN_BYSECOND: u16 = 1 << 12;
const SEEN_WKST: u16 = 1 << 13;

#[inline]
fn mark_seen(seen: &mut u16, bit: u16, raw_key: &str) -> Result<(), RRuleError> {
    if (*seen & bit) != 0 {
        return Err(RRuleError::InvalidToken(format!(
            "duplicate parameter '{raw_key}'"
        )));
    }
    *seen |= bit;
    Ok(())
}

impl RRule {
    /// Parses an RFC 5545 `RRULE` string (with or without a leading `RRULE:` prefix).
    pub fn parse(raw: &str) -> Result<Self, RRuleError> {
        let trimmed = raw.trim();
        let body = if trimmed
            .as_bytes()
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"RRULE:"))
        {
            trimmed[6..].trim()
        } else {
            trimmed
        };
        if body.is_empty() {
            return Err(RRuleError::Empty);
        }

        let mut seen = 0u16;
        let mut freq: Option<Frequency> = None;
        let mut interval: u32 = 1;
        let mut count: Option<usize> = None;
        let mut until: Option<UntilValue> = None;
        let mut by_month = Vec::new();
        let mut by_week_no = Vec::new();
        let mut by_year_day = Vec::new();
        let mut by_month_day = Vec::new();
        let mut by_day = Vec::new();
        let mut by_set_pos = Vec::new();
        let mut by_hour = Vec::new();
        let mut by_minute = Vec::new();
        let mut by_second = Vec::new();
        let mut week_start = Weekday::Monday;

        for part in body.split(';').filter(|p| !p.trim().is_empty()) {
            let (raw_key, raw_value) = part
                .split_once('=')
                .ok_or_else(|| RRuleError::InvalidToken(part.to_owned()))?;
            let key = raw_key.trim();
            let value = raw_value.trim();

            if key.eq_ignore_ascii_case("FREQ") {
                mark_seen(&mut seen, SEEN_FREQ, key)?;
                freq = Some(value.parse()?);
            } else if key.eq_ignore_ascii_case("INTERVAL") {
                mark_seen(&mut seen, SEEN_INTERVAL, key)?;
                interval = value
                    .strip_prefix('+')
                    .map_or(Some(value), |_| None)
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|&v| v >= 1)
                    .ok_or_else(|| RRuleError::OutOfRange {
                        param: "INTERVAL",
                        value: value.to_owned(),
                    })?;
            } else if key.eq_ignore_ascii_case("COUNT") {
                mark_seen(&mut seen, SEEN_COUNT, key)?;
                count = Some(
                    value
                        .strip_prefix('+')
                        .map_or(Some(value), |_| None)
                        .and_then(|v| v.parse::<usize>().ok())
                        .filter(|&v| v >= 1)
                        .ok_or_else(|| RRuleError::OutOfRange {
                            param: "COUNT",
                            value: value.to_owned(),
                        })?,
                );
            } else if key.eq_ignore_ascii_case("UNTIL") {
                mark_seen(&mut seen, SEEN_UNTIL, key)?;
                until = Some(parse_until(value)?);
            } else if key.eq_ignore_ascii_case("BYMONTH") {
                mark_seen(&mut seen, SEEN_BYMONTH, key)?;
                by_month = parse_int_list::<i8>(value, 1, 12, false, "BYMONTH")?;
            } else if key.eq_ignore_ascii_case("BYWEEKNO") {
                mark_seen(&mut seen, SEEN_BYWEEKNO, key)?;
                by_week_no = parse_int_list::<i8>(value, -53, 53, true, "BYWEEKNO")?;
            } else if key.eq_ignore_ascii_case("BYYEARDAY") {
                mark_seen(&mut seen, SEEN_BYYEARDAY, key)?;
                by_year_day = parse_int_list::<i16>(value, -366, 366, true, "BYYEARDAY")?;
            } else if key.eq_ignore_ascii_case("BYMONTHDAY") {
                mark_seen(&mut seen, SEEN_BYMONTHDAY, key)?;
                by_month_day = parse_int_list::<i8>(value, -31, 31, true, "BYMONTHDAY")?;
            } else if key.eq_ignore_ascii_case("BYDAY") {
                mark_seen(&mut seen, SEEN_BYDAY, key)?;
                by_day = value
                    .split(',')
                    .map(str::parse::<ByDay>)
                    .collect::<Result<Vec<_>, _>>()?;
            } else if key.eq_ignore_ascii_case("BYSETPOS") {
                mark_seen(&mut seen, SEEN_BYSETPOS, key)?;
                by_set_pos = parse_int_list::<i16>(value, -366, 366, true, "BYSETPOS")?;
            } else if key.eq_ignore_ascii_case("BYHOUR") {
                mark_seen(&mut seen, SEEN_BYHOUR, key)?;
                by_hour = parse_int_list::<i8>(value, 0, 23, false, "BYHOUR")?;
            } else if key.eq_ignore_ascii_case("BYMINUTE") {
                mark_seen(&mut seen, SEEN_BYMINUTE, key)?;
                by_minute = parse_int_list::<i8>(value, 0, 59, false, "BYMINUTE")?;
            } else if key.eq_ignore_ascii_case("BYSECOND") {
                mark_seen(&mut seen, SEEN_BYSECOND, key)?;
                by_second = parse_int_list::<i8>(value, 0, 59, false, "BYSECOND")?;
            } else if key.eq_ignore_ascii_case("WKST") {
                mark_seen(&mut seen, SEEN_WKST, key)?;
                week_start = parse_weekday(value)?;
            } else {
                return Err(RRuleError::UnsupportedParameter(key.to_owned()));
            }
        }

        if count.is_some() && until.is_some() {
            return Err(RRuleError::ConflictingCountAndUntil);
        }

        let freq = freq.ok_or(RRuleError::MissingFreq)?;

        // RFC 5545 Section 3.3.10 structural constraints.
        if !by_week_no.is_empty() && freq != Frequency::Yearly {
            return Err(RRuleError::InvalidValue {
                param: "BYWEEKNO",
                value: "only valid with FREQ=YEARLY".to_owned(),
            });
        }
        if !by_year_day.is_empty()
            && matches!(freq, Frequency::Daily | Frequency::Weekly | Frequency::Monthly)
        {
            return Err(RRuleError::InvalidValue {
                param: "BYYEARDAY",
                value: "not valid with DAILY, WEEKLY, or MONTHLY".to_owned(),
            });
        }
        if !by_month_day.is_empty() && freq == Frequency::Weekly {
            return Err(RRuleError::InvalidValue {
                param: "BYMONTHDAY",
                value: "not valid with FREQ=WEEKLY".to_owned(),
            });
        }
        let has_byday_ordinal = by_day.iter().any(|b| b.ordinal.is_some());
        if has_byday_ordinal
            && (!matches!(freq, Frequency::Monthly | Frequency::Yearly)
                || (freq == Frequency::Yearly && !by_week_no.is_empty()))
        {
            return Err(RRuleError::InvalidValue {
                param: "BYDAY",
                value: "ordinals are only valid with MONTHLY or YEARLY (without BYWEEKNO)"
                    .to_owned(),
            });
        }

        Ok(Self {
            freq,
            interval,
            count,
            until,
            by_month,
            by_week_no,
            by_year_day,
            by_month_day,
            by_day,
            by_set_pos,
            by_hour,
            by_minute,
            by_second,
            week_start,
        })
    }
}

impl RRuleSet {
    /// Parses newline-delimited RFC 5545 `DTSTART`, `RRULE`, `RDATE`, `EXDATE`, and (when enabled) `EXRULE` lines.
    ///
    /// Supports `;TZID=<iana>` (including quoted values) and `;VALUE=DATE` / `;VALUE=DATE-TIME`
    /// property parameters on `DTSTART`, `RDATE`, and `EXDATE`, regardless of line ordering.
    pub fn parse(raw: &str) -> Result<Self, RRuleError> {
        let mut set = Self::default();
        let mut deferred_dates: Vec<(bool, PropertyParams<'_>, &str)> = Vec::new();

        for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let Some((header, value)) = line.split_once(':') else {
                return Err(RRuleError::InvalidToken(line.to_owned()));
            };
            let mut parts = header.split(';');
            let prop = parts.next().unwrap_or(header).trim();
            let params = parse_property_params(parts)?;

            if prop.eq_ignore_ascii_case("DTSTART") {
                if set.dtstart.is_some() {
                    return Err(RRuleError::InvalidToken("duplicate DTSTART".to_owned()));
                }
                let tz = resolve_param_tz(params.tzid, None)?;
                set.dtstart = Some(parse_zoned_token(value, "DTSTART", &tz, params.value_date)?);
            } else if prop.eq_ignore_ascii_case("RRULE") {
                set.rrules.push(RRule::parse(value)?);
            } else if prop.eq_ignore_ascii_case("RDATE") {
                deferred_dates.push((true, params, value));
            } else if prop.eq_ignore_ascii_case("EXDATE") {
                deferred_dates.push((false, params, value));
            } else if cfg!(feature = "exrule") && prop.eq_ignore_ascii_case("EXRULE") {
                #[cfg(feature = "exrule")]
                set.exrules.push(RRule::parse(value)?);
            } else {
                return Err(RRuleError::UnsupportedParameter(prop.to_owned()));
            }
        }

        // Resolve RDATE/EXDATE after DTSTART so floating values inherit DTSTART's timezone
        // regardless of property order in the input block.
        for (is_rdate, params, value) in deferred_dates {
            let param_name = if is_rdate { "RDATE" } else { "EXDATE" };
            let tz = resolve_param_tz(params.tzid, set.dtstart.as_ref())?;
            let target = if is_rdate {
                &mut set.rdates
            } else {
                &mut set.exdates
            };
            for tok in value.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                let zoned = parse_zoned_token(tok, param_name, &tz, params.value_date)?;
                target.push(zoned.timestamp());
            }
        }

        Ok(set)
    }
}

#[derive(Default)]
struct PropertyParams<'a> {
    tzid: Option<&'a str>,
    value_date: Option<bool>,
}

fn parse_property_params<'a>(
    parts: impl Iterator<Item = &'a str>,
) -> Result<PropertyParams<'a>, RRuleError> {
    let mut out = PropertyParams::default();
    for raw in parts {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            return Err(RRuleError::InvalidToken(trimmed.to_owned()));
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim();
        if key.eq_ignore_ascii_case("TZID") {
            if out.tzid.is_some() {
                return Err(RRuleError::InvalidToken("duplicate TZID".to_owned()));
            }
            if val.is_empty() {
                return Err(RRuleError::InvalidValue {
                    param: "TZID",
                    value: val.to_owned(),
                });
            }
            out.tzid = Some(val);
        } else if key.eq_ignore_ascii_case("VALUE") {
            if out.value_date.is_some() {
                return Err(RRuleError::InvalidToken("duplicate VALUE".to_owned()));
            }
            if val.eq_ignore_ascii_case("DATE") {
                out.value_date = Some(true);
            } else if val.eq_ignore_ascii_case("DATE-TIME") {
                out.value_date = Some(false);
            } else {
                return Err(RRuleError::InvalidValue {
                    param: "VALUE",
                    value: val.to_owned(),
                });
            }
        } else {
            return Err(RRuleError::UnsupportedParameter(key.to_owned()));
        }
    }
    Ok(out)
}

fn resolve_param_tz(
    tzid: Option<&str>,
    dtstart: Option<&jiff::ZonedDateTime>,
) -> Result<TimeZone, RRuleError> {
    match tzid {
        Some(name) => {
            if name.eq_ignore_ascii_case("UTC") {
                return Ok(TimeZone::UTC);
            }
            #[cfg(feature = "tz")]
            {
                TimeZone::get(name).map_err(|_| RRuleError::InvalidValue {
                    param: "TZID",
                    value: name.to_owned(),
                })
            }
            #[cfg(not(feature = "tz"))]
            {
                Err(RRuleError::InvalidValue {
                    param: "TZID",
                    value: name.to_owned(),
                })
            }
        }
        None => Ok(dtstart
            .map(|d| d.time_zone().clone())
            .unwrap_or(TimeZone::UTC)),
    }
}

fn parse_zoned_token(
    raw: &str,
    param: &'static str,
    tz: &TimeZone,
    force_date: Option<bool>,
) -> Result<jiff::ZonedDateTime, RRuleError> {
    let s = raw.trim();
    if force_date == Some(true) {
        let date = parse_compact_date(s, param, raw)?;
        return crate::resolve_lenient_local_zoned_with_tz(date, Time::MIN, tz)
            .map_err(|_| RRuleError::Overflow("timestamp"));
    }
    if let Ok(ts) = s.parse::<Timestamp>() {
        return Ok(ts.to_zoned_datetime(tz.clone()));
    }
    if let Some(ts) = parse_compact_utc(s, param, raw)? {
        return Ok(ts.to_zoned_datetime(TimeZone::UTC));
    }
    if s.len() == 15 && s.is_ascii() && s.as_bytes()[8] == b'T' {
        let date = parse_compact_date(&s[0..8], param, raw)?;
        let time = parse_compact_time(&s[9..15], param, raw)?;
        return crate::resolve_lenient_local_zoned_with_tz(date, time, tz)
            .map_err(|_| RRuleError::Overflow("timestamp"));
    }
    if force_date != Some(false) && s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        let date = parse_compact_date(s, param, raw)?;
        return crate::resolve_lenient_local_zoned_with_tz(date, Time::MIN, tz)
            .map_err(|_| RRuleError::Overflow("timestamp"));
    }
    Err(RRuleError::InvalidValue {
        param,
        value: raw.to_owned(),
    })
}

pub(crate) fn parse_weekday(code: &str) -> Result<Weekday, RRuleError> {
    let t = code.trim();
    if t.eq_ignore_ascii_case("MO") {
        Ok(Weekday::Monday)
    } else if t.eq_ignore_ascii_case("TU") {
        Ok(Weekday::Tuesday)
    } else if t.eq_ignore_ascii_case("WE") {
        Ok(Weekday::Wednesday)
    } else if t.eq_ignore_ascii_case("TH") {
        Ok(Weekday::Thursday)
    } else if t.eq_ignore_ascii_case("FR") {
        Ok(Weekday::Friday)
    } else if t.eq_ignore_ascii_case("SA") {
        Ok(Weekday::Saturday)
    } else if t.eq_ignore_ascii_case("SU") {
        Ok(Weekday::Sunday)
    } else {
        Err(RRuleError::InvalidValue {
            param: "WEEKDAY",
            value: t.to_owned(),
        })
    }
}

fn parse_int_list<T>(
    raw: &str,
    min: T,
    max: T,
    allow_negative: bool,
    param: &'static str,
) -> Result<Vec<T>, RRuleError>
where
    T: FromStr + PartialOrd + Copy + Default,
{
    let zero = T::default();
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.starts_with('+') {
            return Err(RRuleError::InvalidValue {
                param,
                value: trimmed.to_owned(),
            });
        }
        let v = trimmed.parse::<T>().map_err(|_| RRuleError::InvalidValue {
            param,
            value: trimmed.to_owned(),
        })?;
        if v < min || v > max || (allow_negative && v == zero) {
            return Err(RRuleError::OutOfRange {
                param,
                value: trimmed.to_owned(),
            });
        }
        out.push(v);
    }
    Ok(out)
}

fn parse_compact_date(s: &str, param: &'static str, raw: &str) -> Result<Date, RRuleError> {
    let err = || RRuleError::InvalidValue {
        param,
        value: raw.to_owned(),
    };
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(err());
    }
    Date::new(
        s[0..4].parse::<i16>().map_err(|_| err())?,
        s[4..6].parse::<i8>().map_err(|_| err())?,
        s[6..8].parse::<i8>().map_err(|_| err())?,
    )
    .map_err(|_| err())
}

fn parse_compact_time(s: &str, param: &'static str, raw: &str) -> Result<Time, RRuleError> {
    let err = || RRuleError::InvalidValue {
        param,
        value: raw.to_owned(),
    };
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(err());
    }
    Time::new(
        s[0..2].parse::<i8>().map_err(|_| err())?,
        s[2..4].parse::<i8>().map_err(|_| err())?,
        s[4..6].parse::<i8>().map_err(|_| err())?,
        0,
    )
    .map_err(|_| err())
}

fn parse_compact_utc(s: &str, param: &'static str, raw: &str) -> Result<Option<Timestamp>, RRuleError> {
    if s.len() == 16 && s.is_ascii() && s.as_bytes()[8] == b'T' && s.as_bytes()[15] == b'Z' {
        let date = parse_compact_date(&s[0..8], param, raw)?;
        let time = parse_compact_time(&s[9..15], param, raw)?;
        let ts = date
            .to_datetime(time)
            .to_zoned_datetime(TimeZone::UTC)
            .map(|z| z.timestamp())
            .map_err(|_| RRuleError::InvalidValue {
                param,
                value: raw.to_owned(),
            })?;
        return Ok(Some(ts));
    }
    Ok(None)
}

fn parse_until(raw: &str) -> Result<UntilValue, RRuleError> {
    let s = raw.trim();
    if let Ok(ts) = s.parse::<Timestamp>() {
        return Ok(UntilValue::Utc(ts));
    }
    if let Some(ts) = parse_compact_utc(s, "UNTIL", raw)? {
        return Ok(UntilValue::Utc(ts));
    }
    if s.len() == 15 && s.is_ascii() && s.as_bytes()[8] == b'T' {
        let date = parse_compact_date(&s[0..8], "UNTIL", raw)?;
        let time = parse_compact_time(&s[9..15], "UNTIL", raw)?;
        return Ok(UntilValue::FloatingDateTime(DateTime::from_parts(date, time)));
    }
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        let date = parse_compact_date(s, "UNTIL", raw)?;
        return Ok(UntilValue::Date(date));
    }
    Err(RRuleError::InvalidValue {
        param: "UNTIL",
        value: raw.to_owned(),
    })
}
