//! Shared civil-calendar day selection, week-numbering, and ordinal filtering helpers for RFC 5545.

use jiff::civil::{Date, Weekday};
use jiff::ToSpan;

use crate::add_days;

use super::types::{ByDay, RRuleError};

pub(crate) fn month_day_matches(day: Date, by_month_day: &[i8]) -> bool {
    let dom = day.day();
    let dim = day.days_in_month();
    by_month_day
        .iter()
        .any(|&r| if r > 0 { r == dom } else { dim + 1 + r == dom })
}

pub(crate) fn year_day_matches(day: Date, by_year_day: &[i16]) -> bool {
    let doy = day.day_of_year();
    let diy = if day.in_leap_year() { 366_i16 } else { 365_i16 };
    by_year_day
        .iter()
        .any(|&r| if r > 0 { r == doy } else { diy + 1 + r == doy })
}

#[inline]
fn weekday_mask(by_day: &[ByDay]) -> u8 {
    let mut mask = 0u8;
    for sel in by_day {
        mask |= 1u8 << sel.weekday.to_monday_zero_offset();
    }
    mask
}

/// Shared ordinal-weekday selector used across monthly, weekly, and yearly candidate pools.
pub(crate) fn select_by_day_into(pool: &[Date], by_day: &[ByDay], out: &mut Vec<Date>) {
    let has_ordinals = by_day.iter().any(|s| s.ordinal.is_some());
    if !has_ordinals {
        let mask = weekday_mask(by_day);
        for &d in pool {
            if (mask & (1u8 << d.weekday().to_monday_zero_offset())) != 0 {
                out.push(d);
            }
        }
        return;
    }

    let start_len = out.len();
    let mut matching = Vec::with_capacity(6);
    for sel in by_day {
        match sel.ordinal {
            None => {
                for &d in pool {
                    if d.weekday() == sel.weekday {
                        out.push(d);
                    }
                }
            }
            Some(ord) => {
                matching.clear();
                for &d in pool {
                    if d.weekday() == sel.weekday {
                        matching.push(d);
                    }
                }
                if ord > 0 {
                    if let Some(&date) = matching.get((ord - 1) as usize) {
                        out.push(date);
                    }
                } else {
                    let idx = (matching.len() as isize) + (ord as isize);
                    if idx >= 0
                        && let Some(&date) = matching.get(idx as usize)
                    {
                        out.push(date);
                    }
                }
            }
        }
    }
    let slice = &mut out[start_len..];
    slice.sort_unstable();
    let mut write = start_len;
    for read in (start_len + 1)..out.len() {
        if out[read] != out[write] {
            write += 1;
            out[write] = out[read];
        }
    }
    if start_len < out.len() {
        out.truncate(write + 1);
    }
}

pub(crate) fn month_candidate_days_into(
    year: i16,
    month: i8,
    default_day: i8,
    by_month_day: &[i8],
    by_day: &[ByDay],
    out: &mut Vec<Date>,
) {
    if by_month_day.is_empty() && by_day.is_empty() {
        if let Ok(d) = Date::new(year, month, default_day) {
            out.push(d);
        }
        return;
    }
    let Ok(first) = Date::new(year, month, 1) else {
        return;
    };
    let dim = first.days_in_month();
    if by_day.is_empty() {
        for d in 1..=dim {
            if let Ok(date) = Date::new(year, month, d)
                && (by_month_day.is_empty() || month_day_matches(date, by_month_day))
            {
                out.push(date);
            }
        }
        return;
    }

    // Fast path: non-ordinal BYDAY uses a single bitmask pass with zero inner allocations.
    if !by_day.iter().any(|s| s.ordinal.is_some()) {
        let mask = weekday_mask(by_day);
        let first_wd = first.weekday().to_monday_zero_offset();
        for d in 1..=dim {
            let wd = (first_wd + (d - 1)) % 7;
            if (mask & (1u8 << wd)) != 0
                && let Ok(date) = Date::new(year, month, d)
                && (by_month_day.is_empty() || month_day_matches(date, by_month_day))
            {
                out.push(date);
            }
        }
        return;
    }

    let mut all = [first; 31];
    let mut len = 0usize;
    for d in 1..=dim {
        if let Ok(date) = Date::new(year, month, d) {
            all[len] = date;
            len += 1;
        }
    }
    let start_len = out.len();
    select_by_day_into(&all[..len], by_day, out);
    if !by_month_day.is_empty() {
        let mut write = start_len;
        for read in start_len..out.len() {
            if month_day_matches(out[read], by_month_day) {
                out[write] = out[read];
                write += 1;
            }
        }
        out.truncate(write);
    }
}

pub(crate) fn fill_year_dates(year: i16, buf: &mut [Date; 366]) -> usize {
    let mut len = 0usize;
    for m in 1..=12_i8 {
        if let Ok(first) = Date::new(year, m, 1) {
            for d in 1..=first.days_in_month() {
                if let Ok(date) = Date::new(year, m, d) {
                    buf[len] = date;
                    len += 1;
                }
            }
        }
    }
    len
}

/// Writes dates matching RFC 5545 `BYWEEKNO` (week 1 = first week with >= 4 days in `year`) into `out`.
pub(crate) fn week_number_days_into(
    year: i16,
    by_week_no: &[i8],
    week_start: Weekday,
    out: &mut Vec<Date>,
) {
    let Ok(jan1) = Date::new(year, 1, 1) else {
        return;
    };
    let jan1_ws = start_of_week(jan1, week_start);
    let days_in_jan1_week = (7 - days_between_dates(jan1_ws, jan1)).clamp(0, 7);
    let week1_start = if days_in_jan1_week >= 4 {
        jan1_ws
    } else {
        add_days_checked(jan1_ws, 7).unwrap_or(jan1_ws)
    };
    let Some(next_year) = year.checked_add(1) else {
        return;
    };
    let Ok(next_jan1) = Date::new(next_year, 1, 1) else {
        return;
    };
    let next_jan1_ws = start_of_week(next_jan1, week_start);
    let next_days_in_week = (7 - days_between_dates(next_jan1_ws, next_jan1)).clamp(0, 7);
    let next_week1_start = if next_days_in_week >= 4 {
        next_jan1_ws
    } else {
        add_days_checked(next_jan1_ws, 7).unwrap_or(next_jan1_ws)
    };
    let total_weeks = (days_between_dates(week1_start, next_week1_start) / 7) as i8;

    let start_len = out.len();
    for &wn in by_week_no {
        let resolved = if wn > 0 { wn } else { total_weeks + 1 + wn };
        if resolved < 1 || resolved > total_weeks {
            continue;
        }
        let offset = u64::from((resolved - 1) as u32) * 7;
        if let Ok(ws) = add_days_checked(week1_start, offset) {
            for d in 0..7_u64 {
                if let Ok(date) = add_days_checked(ws, d) {
                    out.push(date);
                }
            }
        }
    }
    if out.len() - start_len > 1 {
        out[start_len..].sort_unstable();
        let mut write = start_len;
        for read in (start_len + 1)..out.len() {
            if out[read] != out[write] {
                write += 1;
                out[write] = out[read];
            }
        }
        out.truncate(write + 1);
    }
}

pub(crate) fn start_of_week(date: Date, week_start: Weekday) -> Date {
    let cur = i32::from(date.weekday().to_monday_zero_offset());
    let target = i32::from(week_start.to_monday_zero_offset());
    let diff = (cur - target + 7) % 7;
    date.checked_sub(i64::from(diff).days()).unwrap_or(date)
}

pub(crate) fn add_days_checked(date: Date, days: u64) -> Result<Date, RRuleError> {
    let d_i32 = i32::try_from(days).map_err(|_| RRuleError::Overflow("days"))?;
    add_days(date, d_i32).map_err(|_| RRuleError::Overflow("days"))
}

pub(crate) fn days_between_dates(a: Date, b: Date) -> i64 {
    a.until(b).map(|s| i64::from(s.get_days())).unwrap_or(0)
}

pub(crate) fn advance_year_month(
    year: i16,
    month: i8,
    delta_months: u32,
) -> Result<(i16, i8), RRuleError> {
    let total = i64::from(year)
        .checked_mul(12)
        .and_then(|v| v.checked_add(i64::from(month - 1)))
        .and_then(|v| v.checked_add(i64::from(delta_months)))
        .ok_or(RRuleError::Overflow("year"))?;
    let ny = i16::try_from(total.div_euclid(12)).map_err(|_| RRuleError::Overflow("year"))?;
    Ok((ny, (total.rem_euclid(12) + 1) as i8))
}
