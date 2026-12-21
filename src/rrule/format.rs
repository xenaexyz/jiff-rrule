//! Lossless RFC 5545 `Display` formatting for recurrence rule types.

use std::fmt;

use jiff::civil::Weekday;
use jiff::tz::TimeZone;

use super::types::{ByDay, Frequency, RRule, RRuleSet, UntilValue};

impl fmt::Display for Frequency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Secondly => "SECONDLY",
            Self::Minutely => "MINUTELY",
            Self::Hourly => "HOURLY",
            Self::Daily => "DAILY",
            Self::Weekly => "WEEKLY",
            Self::Monthly => "MONTHLY",
            Self::Yearly => "YEARLY",
        })
    }
}

fn weekday_code(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Monday => "MO",
        Weekday::Tuesday => "TU",
        Weekday::Wednesday => "WE",
        Weekday::Thursday => "TH",
        Weekday::Friday => "FR",
        Weekday::Saturday => "SA",
        Weekday::Sunday => "SU",
    }
}

impl fmt::Display for ByDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(ord) = self.ordinal {
            write!(f, "{ord}")?;
        }
        f.write_str(weekday_code(self.weekday))
    }
}

impl fmt::Display for UntilValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Utc(ts) => {
                let dt = ts.to_zoned_datetime(TimeZone::UTC).datetime();
                write!(
                    f,
                    "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
                    dt.year(),
                    dt.month(),
                    dt.day(),
                    dt.hour(),
                    dt.minute(),
                    dt.second()
                )
            }
            Self::FloatingDateTime(dt) => {
                write!(
                    f,
                    "{:04}{:02}{:02}T{:02}{:02}{:02}",
                    dt.year(),
                    dt.month(),
                    dt.day(),
                    dt.hour(),
                    dt.minute(),
                    dt.second()
                )
            }
            Self::Date(d) => write!(f, "{:04}{:02}{:02}", d.year(), d.month(), d.day()),
        }
    }
}

fn write_list<T: fmt::Display>(f: &mut fmt::Formatter<'_>, key: &str, values: &[T]) -> fmt::Result {
    if values.is_empty() {
        return Ok(());
    }
    write!(f, ";{key}=")?;
    for (idx, v) in values.iter().enumerate() {
        if idx > 0 {
            f.write_str(",")?;
        }
        write!(f, "{v}")?;
    }
    Ok(())
}

impl fmt::Display for RRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FREQ={}", self.freq)?;
        if self.interval != 1 {
            write!(f, ";INTERVAL={}", self.interval)?;
        }
        if let Some(count) = self.count {
            write!(f, ";COUNT={count}")?;
        }
        if let Some(until) = self.until {
            write!(f, ";UNTIL={until}")?;
        }
        write_list(f, "BYMONTH", &self.by_month)?;
        write_list(f, "BYWEEKNO", &self.by_week_no)?;
        write_list(f, "BYYEARDAY", &self.by_year_day)?;
        write_list(f, "BYMONTHDAY", &self.by_month_day)?;
        write_list(f, "BYDAY", &self.by_day)?;
        write_list(f, "BYHOUR", &self.by_hour)?;
        write_list(f, "BYMINUTE", &self.by_minute)?;
        write_list(f, "BYSECOND", &self.by_second)?;
        write_list(f, "BYSETPOS", &self.by_set_pos)?;
        if self.week_start != Weekday::Monday {
            write!(f, ";WKST={}", weekday_code(self.week_start))?;
        }
        Ok(())
    }
}

fn write_compact_utc(f: &mut fmt::Formatter<'_>, ts: jiff::Timestamp) -> fmt::Result {
    let dt = ts.to_zoned_datetime(TimeZone::UTC).datetime();
    write!(
        f,
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    )
}

impl fmt::Display for RRuleSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut wrote_any = false;
        if let Some(dtstart) = &self.dtstart {
            let tz = dtstart.time_zone();
            if let Some(iana) = tz.iana_name()
                && iana != "UTC"
            {
                let dt = dtstart.datetime();
                write!(
                    f,
                    "DTSTART;TZID={iana}:{:04}{:02}{:02}T{:02}{:02}{:02}",
                    dt.year(),
                    dt.month(),
                    dt.day(),
                    dt.hour(),
                    dt.minute(),
                    dt.second()
                )?;
            } else {
                f.write_str("DTSTART:")?;
                write_compact_utc(f, dtstart.timestamp())?;
            }
            wrote_any = true;
        }
        for rule in &self.rrules {
            if wrote_any {
                f.write_str("\n")?;
            }
            write!(f, "RRULE:{rule}")?;
            wrote_any = true;
        }
        if !self.rdates.is_empty() {
            if wrote_any {
                f.write_str("\n")?;
            }
            f.write_str("RDATE:")?;
            for (idx, &ts) in self.rdates.iter().enumerate() {
                if idx > 0 {
                    f.write_str(",")?;
                }
                write_compact_utc(f, ts)?;
            }
            wrote_any = true;
        }
        if !self.exdates.is_empty() {
            if wrote_any {
                f.write_str("\n")?;
            }
            f.write_str("EXDATE:")?;
            for (idx, &ts) in self.exdates.iter().enumerate() {
                if idx > 0 {
                    f.write_str(",")?;
                }
                write_compact_utc(f, ts)?;
            }
            wrote_any = true;
        }
        #[cfg(feature = "exrule")]
        for rule in &self.exrules {
            if wrote_any {
                f.write_str("\n")?;
            }
            write!(f, "EXRULE:{rule}")?;
            wrote_any = true;
        }
        let _ = wrote_any;
        Ok(())
    }
}
