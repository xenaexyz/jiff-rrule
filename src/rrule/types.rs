//! Core types for RFC 5545 recurrence rules and recurrence sets.

use std::fmt;

use jiff::civil::{Date, DateTime, Weekday};
use jiff::{Timestamp, ZonedDateTime};

/// Error returned when parsing or evaluating an RFC 5545 recurrence rule.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RRuleError {
    /// The input `RRULE` string was empty or whitespace-only.
    Empty,
    /// The required `FREQ` parameter was omitted.
    MissingFreq,
    /// `RRuleSet::expand` was called on a set with no parsed `DTSTART`.
    MissingDtStart,
    /// A `;`-delimited token was missing `=` or had an empty key.
    InvalidToken(String),
    /// The `FREQ` value is not one of the seven RFC 5545 frequencies.
    UnsupportedFreq(String),
    /// An unrecognized parameter name was encountered.
    UnsupportedParameter(String),
    /// A parameter value failed to parse.
    InvalidValue {
        /// Parameter name (e.g. `"BYDAY"`, `"UNTIL"`).
        param: &'static str,
        /// Offending raw value.
        value: String,
    },
    /// A parsed parameter value fell outside its RFC 5545 bounds.
    OutOfRange {
        /// Parameter name.
        param: &'static str,
        /// Offending raw value.
        value: String,
    },
    /// Both `COUNT` and `UNTIL` were specified (forbidden by RFC 5545).
    ConflictingCountAndUntil,
    /// `range_end` was not strictly after `range_start`.
    InvalidRange,
    /// Arithmetic overflow occurred while advancing a calendar value.
    Overflow(&'static str),
}

impl fmt::Display for RRuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("RRULE is empty"),
            Self::MissingFreq => f.write_str("RRULE is missing required FREQ parameter"),
            Self::MissingDtStart => f.write_str("RRuleSet is missing DTSTART"),
            Self::InvalidToken(tok) => write!(f, "invalid RRULE token '{tok}'"),
            Self::UnsupportedFreq(val) => write!(f, "unsupported RRULE FREQ '{val}'"),
            Self::UnsupportedParameter(param) => {
                write!(f, "unsupported RRULE parameter '{param}'")
            }
            Self::InvalidValue { param, value } => {
                write!(f, "invalid {param} value '{value}'")
            }
            Self::OutOfRange { param, value } => {
                write!(f, "{param} value out of range: '{value}'")
            }
            Self::ConflictingCountAndUntil => {
                f.write_str("RRULE cannot specify both COUNT and UNTIL")
            }
            Self::InvalidRange => f.write_str("range_end must be after range_start"),
            Self::Overflow(what) => write!(f, "RRULE {what} overflow"),
        }
    }
}

impl std::error::Error for RRuleError {}

/// Supported RFC 5545 recurrence frequencies.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Frequency {
    /// Repeat every `interval` seconds.
    Secondly,
    /// Repeat every `interval` minutes.
    Minutely,
    /// Repeat every `interval` hours.
    Hourly,
    /// Repeat every `interval` days.
    Daily,
    /// Repeat every `interval` weeks.
    Weekly,
    /// Repeat every `interval` months.
    Monthly,
    /// Repeat every `interval` years.
    Yearly,
}

/// An RFC 5545 `BYDAY` selector (e.g., `MO`, `-1FR`, `2TU`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByDay {
    /// Target weekday.
    #[cfg_attr(feature = "serde", serde(with = "serde_weekday"))]
    pub weekday: Weekday,
    /// Optional signed ordinal (`-53..=-1` or `1..=53`).
    pub ordinal: Option<i8>,
}

/// Parsed RFC 5545 `UNTIL` bound preserving its original representation for round-tripping.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UntilValue {
    /// Absolute UTC instant (`YYYYMMDDTHHMMSSZ` or RFC 3339).
    Utc(Timestamp),
    /// Floating local wall-clock datetime (`YYYYMMDDTHHMMSS` without `Z`).
    FloatingDateTime(DateTime),
    /// Date-only bound (`YYYYMMDD`), inclusive through `23:59:59.999999999` in the rule's time zone.
    Date(Date),
}

/// Parsed RFC 5545 recurrence rule evaluated natively with `jiff 1.1.0`.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RRule {
    /// Recurrence frequency (`DAILY`, `WEEKLY`, etc.).
    pub freq: Frequency,
    /// Step interval between recurrence periods (`>= 1`).
    pub interval: u32,
    /// Optional total occurrence cap (`COUNT`).
    pub count: Option<usize>,
    /// Optional inclusive upper bound (`UNTIL`).
    pub until: Option<UntilValue>,
    /// `BYMONTH` filter values (`1..=12`).
    pub by_month: Vec<i8>,
    /// `BYWEEKNO` filter values (`-53..=-1` or `1..=53`).
    pub by_week_no: Vec<i8>,
    /// `BYYEARDAY` filter values (`-366..=-1` or `1..=366`).
    pub by_year_day: Vec<i16>,
    /// `BYMONTHDAY` filter values (`-31..=-1` or `1..=31`).
    pub by_month_day: Vec<i8>,
    /// `BYDAY` weekday and optional ordinal selectors.
    pub by_day: Vec<ByDay>,
    /// `BYSETPOS` 1-based (or negative from end) position selectors.
    pub by_set_pos: Vec<i16>,
    /// `BYHOUR` filter values (`0..=23`).
    pub by_hour: Vec<i8>,
    /// `BYMINUTE` filter values (`0..=59`).
    pub by_minute: Vec<i8>,
    /// `BYSECOND` filter values (`0..=59`; leap second `60` is unsupported).
    pub by_second: Vec<i8>,
    /// Week start weekday (`WKST`, defaults to Monday per RFC 5545).
    #[cfg_attr(feature = "serde", serde(with = "serde_weekday"))]
    pub week_start: Weekday,
}

#[cfg(feature = "serde")]
mod serde_weekday {
    use jiff::civil::Weekday;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(wd: &Weekday, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match wd {
            Weekday::Monday => "MO",
            Weekday::Tuesday => "TU",
            Weekday::Wednesday => "WE",
            Weekday::Thursday => "TH",
            Weekday::Friday => "FR",
            Weekday::Saturday => "SA",
            Weekday::Sunday => "SU",
        })
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Weekday, D::Error> {
        let code = String::deserialize(d)?;
        crate::rrule::parse::parse_weekday(&code).map_err(serde::de::Error::custom)
    }
}

/// Composition of inclusion rules/dates and exclusion dates/rules (RFC 5545 recurrence set).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RRuleSet {
    /// Optional parsed `DTSTART` instant (with timezone when `TZID` is provided).
    pub dtstart: Option<ZonedDateTime>,
    /// Inclusion recurrence rules (`RRULE`).
    pub rrules: Vec<RRule>,
    /// Explicit additional UTC instants (`RDATE`).
    pub rdates: Vec<Timestamp>,
    /// Excluded UTC instants (`EXDATE`).
    pub exdates: Vec<Timestamp>,
    /// Obsolete RFC 2445 exclusion recurrence rules (`EXRULE`, behind the `exrule` feature).
    #[cfg(feature = "exrule")]
    pub exrules: Vec<RRule>,
}
