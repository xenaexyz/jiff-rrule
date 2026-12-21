//! `jiff 1.1.0`-native RFC 5545 recurrence evaluator with civil-first filtering and fast-seek windowing.

use std::collections::BTreeSet;

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

use super::calendar::{
    add_days_checked, advance_year_month, days_between_dates, fill_year_dates,
    month_candidate_days_into, month_day_matches, select_by_day_into, start_of_week,
    week_number_days_into, year_day_matches,
};
use crate::resolve_lenient_local_zoned_with_tz;

use super::types::{Frequency, RRule, RRuleError, UntilValue};

impl RRule {
    /// Returns the 0-based `index`th occurrence starting at `dt_start`, if one exists.
    ///
    /// Uses O(1) closed-form arithmetic for unfiltered `DAILY` and `WEEKLY` rules,
    /// and streaming skip (O(1) retained output memory) for all other rules.
    pub fn nth(
        &self,
        dt_start: &ZonedDateTime,
        index: usize,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        if self.count.is_some_and(|c| index >= c) {
            return Ok(None);
        }
        let tz = dt_start.time_zone();
        let until_ts = self.resolve_until(tz)?;

        // O(1) closed-form fast path for unfiltered Daily / Weekly rules.
        if self.has_no_by_filters() {
            let day_mult = match self.freq {
                Frequency::Daily => Some(u64::from(self.interval)),
                Frequency::Weekly => Some(u64::from(self.interval).saturating_mul(7)),
                _ => None,
            };
            if let Some(mult) = day_mult {
                let offset = u64::try_from(index)
                    .ok()
                    .and_then(|i| i.checked_mul(mult))
                    .ok_or(RRuleError::Overflow("days"))?;
                let target_date = add_days_checked(dt_start.date(), offset)?;
                let zoned = resolve_lenient_local_zoned_with_tz(target_date, dt_start.time(), tz)
                    .map_err(|_| RRuleError::Overflow("timestamp"))?;
                if until_ts.is_some_and(|u| zoned.timestamp() > u) {
                    return Ok(None);
                }
                return Ok(Some(zoned));
            }
        }

        let far_end = Timestamp::MAX;
        let max_end = match until_ts {
            Some(u) if u > far_end => u.checked_add(1.second()).unwrap_or(u),
            _ => far_end,
        };
        let items =
            self.expand_with_skip(dt_start, dt_start.timestamp(), max_end, index, 1, false, None)?;
        Ok(items.into_iter().next())
    }

    /// Returns `true` if `candidate` is an exact occurrence of this rule starting at `dt_start`.
    pub fn matches(
        &self,
        dt_start: &ZonedDateTime,
        candidate: Timestamp,
    ) -> Result<bool, RRuleError> {
        if candidate < dt_start.timestamp() {
            return Ok(false);
        }
        let Some(next_ns) = candidate.checked_add(1.nanosecond()).ok() else {
            return Ok(false);
        };
        let items = self.expand_with_skip(dt_start, candidate, next_ns, 0, 1, false, None)?;
        Ok(items.first().is_some_and(|z| z.timestamp() == candidate))
    }

    /// Returns the first occurrence after (or at, if `inclusive`) `after`.
    pub fn next_after(
        &self,
        dt_start: &ZonedDateTime,
        after: Timestamp,
        inclusive: bool,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        let range_start = if inclusive {
            after
        } else {
            match after.checked_add(1.nanosecond()) {
                Ok(ts) => ts,
                Err(_) => return Ok(None),
            }
        };
        if range_start >= Timestamp::MAX {
            return Ok(None);
        }
        let items =
            self.expand_with_skip(dt_start, range_start, Timestamp::MAX, 0, 1, false, None)?;
        Ok(items.into_iter().next())
    }

    /// Returns the last occurrence before (or at, if `inclusive`) `before` using O(1) memory.
    pub fn prev_before(
        &self,
        dt_start: &ZonedDateTime,
        before: Timestamp,
        inclusive: bool,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        self.prev_before_excluding(dt_start, before, inclusive, None)
    }

    /// Single-pass O(N) streaming `nth` skipping any timestamps in `excluded`.
    pub(crate) fn nth_excluding(
        &self,
        dt_start: &ZonedDateTime,
        index: usize,
        excluded: &BTreeSet<Timestamp>,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        let tz = dt_start.time_zone();
        let until_ts = self.resolve_until(tz)?;
        let far_end = Timestamp::MAX;
        let max_end = match until_ts {
            Some(u) if u > far_end => u.checked_add(1.second()).unwrap_or(u),
            _ => far_end,
        };
        let items = self.expand_with_skip(
            dt_start,
            dt_start.timestamp(),
            max_end,
            index,
            1,
            false,
            Some(excluded),
        )?;
        Ok(items.into_iter().next())
    }

    /// Single-pass O(1)-memory `prev_before` optionally skipping `excluded` timestamps.
    pub(crate) fn prev_before_excluding(
        &self,
        dt_start: &ZonedDateTime,
        before: Timestamp,
        inclusive: bool,
        excluded: Option<&BTreeSet<Timestamp>>,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        let start_ts = dt_start.timestamp();
        let range_end = if inclusive {
            match before.checked_add(1.nanosecond()) {
                Ok(ts) => ts,
                Err(_) => Timestamp::MAX,
            }
        } else {
            before
        };
        if range_end <= start_ts {
            return Ok(None);
        }
        let items = self.expand_with_skip(
            dt_start,
            start_ts,
            range_end,
            0,
            1,
            true,
            excluded,
        )?;
        Ok(items.into_iter().next())
    }

    /// Expands occurrences in `[range_start, range_end)` up to `limit` items.
    ///
    /// Preserves local wall-clock time across DST transitions for daily and coarser rules.
    /// Deduplicates UTC instants for sub-daily rules crossing spring-forward gaps.
    /// Uses period-skip fast-seeking when `COUNT` is unset and `range_start > dt_start`.
    /// Applies `BYSETPOS` on civil `(Date, Time)` pairs before time-zone resolution.
    pub fn expand_in_range(
        &self,
        dt_start: &ZonedDateTime,
        range_start: Timestamp,
        range_end: Timestamp,
        limit: usize,
    ) -> Result<Vec<ZonedDateTime>, RRuleError> {
        self.expand_with_skip(dt_start, range_start, range_end, 0, limit, false, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_with_skip(
        &self,
        dt_start: &ZonedDateTime,
        range_start: Timestamp,
        range_end: Timestamp,
        skip: usize,
        limit: usize,
        keep_last_only: bool,
        excluded: Option<&BTreeSet<Timestamp>>,
    ) -> Result<Vec<ZonedDateTime>, RRuleError> {
        if range_end <= range_start {
            return Err(RRuleError::InvalidRange);
        }
        let tz = dt_start.time_zone();
        let start_date = dt_start.date();
        let start_time = dt_start.time();
        let start_ts = dt_start.timestamp();
        let until_ts = self.resolve_until(tz)?;
        let max_count = self.count.unwrap_or(usize::MAX);
        // Precompute a conservative civil upper-bound date (+1 day buffer for DST/offset shifts)
        // only for non-subdaily rules so loops can stop without doing a TZDB lookup every period.
        let end_limit_date = if matches!(
            self.freq,
            Frequency::Secondly | Frequency::Minutely | Frequency::Hourly
        ) {
            None
        } else {
            let end_ts_for_date = match until_ts {
                Some(u) if u < range_end => u,
                _ => range_end,
            };
            add_days_checked(end_ts_for_date.to_zoned_datetime(tz.clone()).date(), 1).ok()
        };

        let has_multi_time =
            !self.by_hour.is_empty() || !self.by_minute.is_empty() || !self.by_second.is_empty();
        let has_set_pos = !self.by_set_pos.is_empty();
        let mut emit = EmitState {
            start_ts,
            range_start,
            range_end,
            until_ts,
            max_count,
            limit,
            skip_remaining: skip,
            keep_last_only,
            excluded,
            total_emitted: 0,
            last_emitted_ts: None,
            results: Vec::with_capacity(limit.min(64)),
        };
        let month_mask = self.by_month_mask();

        match self.freq {
            Frequency::Secondly | Frequency::Minutely | Frequency::Hourly => {
                self.expand_subdaily(tz, &mut emit)?;
            }
            Frequency::Daily => {
                let skip_days = if self.count.is_none() && skip == 0 && range_start > start_ts {
                    let rs_date = range_start.to_zoned_datetime(tz.clone()).date();
                    let delta = days_between_dates(start_date, rs_date).max(0) as u64;
                    let step = u64::from(self.interval);
                    (delta / step).saturating_sub(1) * step
                } else {
                    0
                };
                let mut day = add_days_checked(start_date, skip_days)?;
                let mut empty_streak = 0_usize;
                let mut civil_times = Vec::new();
                let mut selected_times = Vec::new();
                let weekday_mask = self.by_day_mask();
                for _ in 0..150_000_usize {
                    if emit.is_done() || empty_streak > 4_000 {
                        break;
                    }
                    if self.day_matches_filters_fast(day, weekday_mask, month_mask) {
                        if !has_multi_time && !has_set_pos {
                            empty_streak = 0;
                            let zoned = resolve_lenient_local_zoned_with_tz(day, start_time, tz)
                                .map_err(|_| RRuleError::Overflow("timestamp"))?;
                            if emit.push(zoned) {
                                break;
                            }
                        } else {
                            civil_times.clear();
                            self.push_civil_times(day, start_time, &mut civil_times);
                            if has_multi_time && civil_times.len() > 1 {
                                civil_times.sort_unstable();
                                civil_times.dedup();
                            }
                            let slice = if has_set_pos {
                                selected_times.clear();
                                apply_by_set_pos_civil(
                                    &civil_times,
                                    &self.by_set_pos,
                                    &mut selected_times,
                                );
                                &selected_times[..]
                            } else {
                                &civil_times[..]
                            };
                            if slice.is_empty() {
                                empty_streak += 1;
                            } else {
                                empty_streak = 0;
                                if emit.push_civil_slice(slice, tz)? {
                                    break;
                                }
                            }
                        }
                    } else {
                        empty_streak += 1;
                    }
                    if end_limit_date.is_some_and(|lim| day > lim) {
                        break;
                    }
                    day = add_days_checked(day, u64::from(self.interval))?;
                }
            }
            Frequency::Weekly => {
                let mut week_start = start_of_week(start_date, self.week_start);
                if self.count.is_none() && skip == 0 && range_start > start_ts {
                    let rs_date = range_start.to_zoned_datetime(tz.clone()).date();
                    let delta_days = days_between_dates(week_start, rs_date).max(0) as u64;
                    let step_days = u64::from(self.interval) * 7;
                    let skip_weeks = (delta_days / step_days).saturating_sub(1);
                    week_start = add_days_checked(week_start, skip_weeks * step_days)?;
                }
                let weekday_mask = if self.by_day.is_empty() {
                    1u8 << start_date.weekday().to_monday_zero_offset()
                } else {
                    self.by_day_mask()
                };
                // Precompute matching offsets (0..7) relative to week_start so we skip non-matching days in O(1).
                let ws_wd = week_start.weekday().to_monday_zero_offset();
                let mut week_offsets = [0u64; 7];
                let mut offset_count = 0usize;
                for offset in 0..7_i8 {
                    let wd = (ws_wd + offset) % 7;
                    if (weekday_mask & (1u8 << wd)) != 0 {
                        week_offsets[offset_count] = offset as u64;
                        offset_count += 1;
                    }
                }
                let offsets = &week_offsets[..offset_count];
                let step_days = u64::from(self.interval) * 7;
                let mut empty_streak = 0_usize;
                let mut civil_buf = Vec::new();
                let mut selected_buf = Vec::new();
                'weekly: for _ in 0..25_000_usize {
                    if emit.is_done() || empty_streak > 1_000 {
                        break;
                    }
                    if !has_multi_time && !has_set_pos {
                        let mut emitted_any = false;
                        for &offset in offsets {
                            let day = add_days_checked(week_start, offset)?;
                            if (month_mask & (1u16 << (day.month() as u8))) == 0 {
                                continue;
                            }
                            if !self.by_month_day.is_empty()
                                && !month_day_matches(day, &self.by_month_day)
                            {
                                continue;
                            }
                            if !self.by_year_day.is_empty()
                                && !year_day_matches(day, &self.by_year_day)
                            {
                                continue;
                            }
                            emitted_any = true;
                            let zoned = resolve_lenient_local_zoned_with_tz(day, start_time, tz)
                                .map_err(|_| RRuleError::Overflow("timestamp"))?;
                            if emit.push(zoned) {
                                break 'weekly;
                            }
                        }
                        if emitted_any {
                            empty_streak = 0;
                        } else {
                            empty_streak += 1;
                        }
                    } else {
                        civil_buf.clear();
                        for &offset in offsets {
                            let day = add_days_checked(week_start, offset)?;
                            if (month_mask & (1u16 << (day.month() as u8))) == 0 {
                                continue;
                            }
                            if !self.by_month_day.is_empty()
                                && !month_day_matches(day, &self.by_month_day)
                            {
                                continue;
                            }
                            if !self.by_year_day.is_empty()
                                && !year_day_matches(day, &self.by_year_day)
                            {
                                continue;
                            }
                            self.push_civil_times(day, start_time, &mut civil_buf);
                        }
                        if has_multi_time {
                            civil_buf.sort_unstable();
                            civil_buf.dedup();
                        }
                        let slice = if has_set_pos {
                            selected_buf.clear();
                            apply_by_set_pos_civil(
                                &civil_buf,
                                &self.by_set_pos,
                                &mut selected_buf,
                            );
                            &selected_buf[..]
                        } else {
                            &civil_buf[..]
                        };
                        if slice.is_empty() {
                            empty_streak += 1;
                        } else {
                            empty_streak = 0;
                            if emit.push_civil_slice(slice, tz)? {
                                break;
                            }
                        }
                    }
                    if end_limit_date.is_some_and(|lim| week_start > lim) {
                        break;
                    }
                    week_start = add_days_checked(week_start, step_days)?;
                }
            }
            Frequency::Monthly => {
                let mut year = start_date.year();
                let mut month = start_date.month();
                if self.count.is_none() && skip == 0 && range_start > start_ts {
                    let rs_date = range_start.to_zoned_datetime(tz.clone()).date();
                    let delta_months = (i64::from(rs_date.year()) * 12
                        + i64::from(rs_date.month() - 1))
                        - (i64::from(year) * 12 + i64::from(month - 1));
                    if delta_months > 0 {
                        let step = i64::from(self.interval);
                        let skip_m = ((delta_months / step) - 1).max(0) * step;
                        let skip_u32 =
                            u32::try_from(skip_m).map_err(|_| RRuleError::Overflow("year"))?;
                        let (ny, nm) = advance_year_month(year, month, skip_u32)?;
                        year = ny;
                        month = nm;
                    }
                }
                let mut empty_streak = 0_usize;
                let mut day_buf = Vec::with_capacity(31);
                let mut civil_buf = Vec::with_capacity(31);
                let mut selected_buf = Vec::new();
                for _ in 0..6_000_usize {
                    if emit.is_done() || empty_streak > 480 {
                        break;
                    }
                    if (month_mask & (1u16 << (month as u8))) != 0 {
                        day_buf.clear();
                        month_candidate_days_into(
                            year,
                            month,
                            start_date.day(),
                            &self.by_month_day,
                            &self.by_day,
                            &mut day_buf,
                        );
                        if !self.by_year_day.is_empty() {
                            day_buf.retain(|&d| year_day_matches(d, &self.by_year_day));
                        }
                        civil_buf.clear();
                        for &day in &day_buf {
                            self.push_civil_times(day, start_time, &mut civil_buf);
                        }
                        if has_multi_time {
                            civil_buf.sort_unstable();
                            civil_buf.dedup();
                        }
                        let slice = if has_set_pos {
                            selected_buf.clear();
                            apply_by_set_pos_civil(
                                &civil_buf,
                                &self.by_set_pos,
                                &mut selected_buf,
                            );
                            &selected_buf[..]
                        } else {
                            &civil_buf[..]
                        };
                        if slice.is_empty() {
                            empty_streak += 1;
                        } else {
                            empty_streak = 0;
                            if emit.push_civil_slice(slice, tz)? {
                                break;
                            }
                        }
                    } else {
                        empty_streak += 1;
                    }
                    if let Some(lim) = end_limit_date
                        && let Ok(first) = Date::new(year, month, 1)
                        && first > lim
                    {
                        break;
                    }
                    let (ny, nm) = advance_year_month(year, month, self.interval)?;
                    year = ny;
                    month = nm;
                }
            }
            Frequency::Yearly => {
                let mut year = start_date.year();
                if self.count.is_none() && skip == 0 && range_start > start_ts {
                    let rs_year = range_start.to_zoned_datetime(tz.clone()).year();
                    let delta = i64::from(rs_year) - i64::from(year);
                    if delta > 0 {
                        let step = i64::from(self.interval);
                        let skip_y = ((delta / step) - 1).max(0) * step;
                        let skip_i16 =
                            i16::try_from(skip_y).map_err(|_| RRuleError::Overflow("year"))?;
                        year = year
                            .checked_add(skip_i16)
                            .ok_or(RRuleError::Overflow("year"))?;
                    }
                }
                let mut empty_streak = 0_usize;
                let mut day_buf = Vec::with_capacity(32);
                let mut scratch_buf = Vec::new();
                let mut civil_buf = Vec::with_capacity(32);
                let mut selected_buf = Vec::new();
                for _ in 0..500_usize {
                    if emit.is_done() || empty_streak > 40 {
                        break;
                    }
                    day_buf.clear();
                    self.year_candidate_days_into(year, start_date, &mut day_buf, &mut scratch_buf);
                    civil_buf.clear();
                    for &day in &day_buf {
                        self.push_civil_times(day, start_time, &mut civil_buf);
                    }
                    if has_multi_time {
                        civil_buf.sort_unstable();
                        civil_buf.dedup();
                    }
                    let slice = if has_set_pos {
                        selected_buf.clear();
                        apply_by_set_pos_civil(
                            &civil_buf,
                            &self.by_set_pos,
                            &mut selected_buf,
                        );
                        &selected_buf[..]
                    } else {
                        &civil_buf[..]
                    };
                    if slice.is_empty() {
                        empty_streak += 1;
                    } else {
                        empty_streak = 0;
                        if emit.push_civil_slice(slice, tz)? {
                            break;
                        }
                    }
                    if let Some(lim) = end_limit_date
                        && let Ok(first) = Date::new(year, 1, 1)
                        && first > lim
                    {
                        break;
                    }
                    let year_step = i16::try_from(self.interval)
                        .map_err(|_| RRuleError::Overflow("year"))?;
                    year = year
                        .checked_add(year_step)
                        .ok_or(RRuleError::Overflow("year"))?;
                }
            }
        }

        Ok(emit.results)
    }
}

include!("expand_candidates.rs");
