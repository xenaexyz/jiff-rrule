struct EmitState<'a> {
    start_ts: Timestamp,
    range_start: Timestamp,
    range_end: Timestamp,
    until_ts: Option<Timestamp>,
    max_count: usize,
    limit: usize,
    skip_remaining: usize,
    keep_last_only: bool,
    excluded: Option<&'a BTreeSet<Timestamp>>,
    total_emitted: usize,
    last_emitted_ts: Option<Timestamp>,
    results: Vec<ZonedDateTime>,
}

impl EmitState<'_> {
    #[inline]
    fn is_done(&self) -> bool {
        self.total_emitted >= self.max_count
            || (!self.keep_last_only && self.results.len() >= self.limit)
    }

    #[inline]
    fn record(&mut self, candidate: ZonedDateTime) {
        if self.keep_last_only {
            if self.results.is_empty() {
                self.results.push(candidate);
            } else {
                self.results[0] = candidate;
            }
        } else {
            self.results.push(candidate);
        }
    }

    #[inline]
    fn push(&mut self, candidate: ZonedDateTime) -> bool {
        let ts = candidate.timestamp();
        if ts < self.start_ts {
            return false;
        }
        if self.until_ts.is_some_and(|u| ts > u) || ts >= self.range_end {
            return true;
        }
        // Deduplicate identical UTC instants caused by DST spring-forward shifts.
        if self.last_emitted_ts == Some(ts) {
            return false;
        }
        self.last_emitted_ts = Some(ts);
        self.total_emitted += 1;
        if ts >= self.range_start
            && ts < self.range_end
            && !self.excluded.is_some_and(|ex| ex.contains(&ts))
        {
            if self.skip_remaining > 0 {
                self.skip_remaining -= 1;
            } else {
                self.record(candidate);
            }
        }
        self.is_done()
    }

    #[inline]
    fn push_civil_slice(
        &mut self,
        candidates: &[(Date, Time)],
        tz: &TimeZone,
    ) -> Result<bool, RRuleError> {
        for &(day, time) in candidates {
            let candidate = resolve_lenient_local_zoned_with_tz(day, time, tz)
                .map_err(|_| RRuleError::Overflow("timestamp"))?;
            if self.push(candidate) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl RRule {
    #[inline]
    fn has_no_by_filters(&self) -> bool {
        self.by_month.is_empty()
            && self.by_week_no.is_empty()
            && self.by_year_day.is_empty()
            && self.by_month_day.is_empty()
            && self.by_day.is_empty()
            && self.by_set_pos.is_empty()
            && self.by_hour.is_empty()
            && self.by_minute.is_empty()
            && self.by_second.is_empty()
    }

    pub(crate) fn resolve_until(&self, tz: &TimeZone) -> Result<Option<Timestamp>, RRuleError> {
        match self.until {
            None => Ok(None),
            Some(UntilValue::Utc(ts)) => Ok(Some(ts)),
            Some(UntilValue::FloatingDateTime(dt)) => {
                resolve_lenient_local_zoned_with_tz(dt.date(), dt.time(), tz)
                    .map(|z| Some(z.timestamp()))
                    .map_err(|_| RRuleError::Overflow("timestamp"))
            }
            Some(UntilValue::Date(d)) => {
                let end = Time::constant(23, 59, 59, 999_999_999);
                resolve_lenient_local_zoned_with_tz(d, end, tz)
                    .map(|z| Some(z.timestamp()))
                    .map_err(|_| RRuleError::Overflow("timestamp"))
            }
        }
    }

    fn expand_subdaily(&self, tz: &TimeZone, emit: &mut EmitState<'_>) -> Result<(), RRuleError> {
        let step_seconds = match self.freq {
            Frequency::Secondly => i64::from(self.interval),
            Frequency::Minutely => i64::from(self.interval) * 60,
            Frequency::Hourly => i64::from(self.interval) * 3600,
            _ => return Err(RRuleError::InvalidRange),
        };
        let no_filters = self.has_no_by_filters() && emit.excluded.is_none();
        let is_utc = tz.iana_name() == Some("UTC") || tz == &TimeZone::UTC;

        // Zero-filter fast path: exact O(1) seek over range_start and skip_remaining.
        if no_filters {
            let mut cur = if emit.skip_remaining > 0 && emit.range_start <= emit.start_ts {
                let skip_steps = i64::try_from(emit.skip_remaining)
                    .map_err(|_| RRuleError::Overflow("timestamp"))?;
                let jump = skip_steps
                    .checked_mul(step_seconds)
                    .ok_or(RRuleError::Overflow("timestamp"))?;
                emit.total_emitted = emit.skip_remaining;
                emit.skip_remaining = 0;
                emit.start_ts
                    .checked_add(jump.seconds())
                    .map_err(|_| RRuleError::Overflow("timestamp"))?
            } else if self.count.is_none() && emit.skip_remaining == 0 && emit.range_start > emit.start_ts
            {
                let diff = emit.range_start.as_second() - emit.start_ts.as_second();
                let skip_s = (diff / step_seconds).max(0) * step_seconds;
                emit.start_ts
                    .checked_add(skip_s.seconds())
                    .map_err(|_| RRuleError::Overflow("timestamp"))?
            } else {
                emit.start_ts
            };
            while !emit.is_done() && cur < emit.range_end {
                if emit.until_ts.is_some_and(|u| cur > u) {
                    break;
                }
                if cur >= emit.range_start {
                    if emit.skip_remaining > 0 {
                        emit.skip_remaining -= 1;
                    } else {
                        emit.record(cur.to_zoned_datetime(tz.clone()));
                    }
                    emit.total_emitted += 1;
                } else {
                    emit.total_emitted += 1;
                }
                cur = cur
                    .checked_add(step_seconds.seconds())
                    .map_err(|_| RRuleError::Overflow("timestamp"))?;
            }
            return Ok(());
        }

        let mut cur = if self.count.is_none() && emit.skip_remaining == 0 && emit.range_start > emit.start_ts
        {
            let diff = emit.range_start.as_second() - emit.start_ts.as_second();
            let skip_s = (diff / step_seconds).max(0) * step_seconds;
            emit.start_ts
                .checked_add(skip_s.seconds())
                .map_err(|_| RRuleError::Overflow("timestamp"))?
        } else {
            emit.start_ts
        };
        let weekday_mask = self.by_day_mask();
        let month_mask = self.by_month_mask();
        let hour_mask = self.by_hour_mask();
        let mut last_utc: Option<Timestamp> = None;

        for _ in 0..500_000_usize {
            if emit.is_done() || cur >= emit.range_end {
                break;
            }
            if emit.until_ts.is_some_and(|u| cur > u) {
                break;
            }
            if last_utc == Some(cur) {
                cur = cur
                    .checked_add(step_seconds.seconds())
                    .map_err(|_| RRuleError::Overflow("timestamp"))?;
                continue;
            }

            // UTC fast path for Hourly with BYHOUR: jump directly to next matching hour.
            if is_utc && self.freq == Frequency::Hourly && !self.by_hour.is_empty() {
                let cur_hour = cur.as_second().div_euclid(3600).rem_euclid(24) as u8;
                if (hour_mask & (1u32 << cur_hour)) == 0 {
                    let mut delta_h = 1u8;
                    while delta_h < 24 {
                        let next_h = (cur_hour + delta_h) % 24;
                        if (hour_mask & (1u32 << next_h)) != 0 {
                            break;
                        }
                        delta_h += 1;
                    }
                    let target_jump = i64::from(delta_h) * 3600;
                    let steps = (target_jump + step_seconds - 1) / step_seconds;
                    cur = cur
                        .checked_add((steps * step_seconds).seconds())
                        .map_err(|_| RRuleError::Overflow("timestamp"))?;
                    continue;
                }
            }

            let zoned = cur.to_zoned_datetime(tz.clone());
            if self.day_matches_filters_fast(zoned.date(), weekday_mask, month_mask)
                && (self.by_hour.is_empty() || (hour_mask & (1u32 << (zoned.hour() as u8))) != 0)
                && (self.by_minute.is_empty() || self.by_minute.contains(&zoned.minute()))
                && (self.by_second.is_empty() || self.by_second.contains(&zoned.second()))
            {
                emit.total_emitted += 1;
                last_utc = Some(cur);
                if cur >= emit.range_start
                    && cur < emit.range_end
                    && !emit.excluded.is_some_and(|ex| ex.contains(&cur))
                {
                    if emit.skip_remaining > 0 {
                        emit.skip_remaining -= 1;
                    } else {
                        emit.record(zoned);
                    }
                }
            }
            cur = cur
                .checked_add(step_seconds.seconds())
                .map_err(|_| RRuleError::Overflow("timestamp"))?;
        }
        Ok(())
    }

    #[inline]
    fn by_day_mask(&self) -> u8 {
        if self.by_day.is_empty() {
            return 0x7F;
        }
        let mut mask = 0u8;
        for bd in &self.by_day {
            mask |= 1u8 << bd.weekday.to_monday_zero_offset();
        }
        mask
    }

    #[inline]
    fn by_hour_mask(&self) -> u32 {
        if self.by_hour.is_empty() {
            return 0x00FF_FFFF;
        }
        let mut mask = 0u32;
        for &h in &self.by_hour {
            if (0..24).contains(&h) {
                mask |= 1u32 << (h as u8);
            }
        }
        mask
    }

    #[inline]
    fn by_month_mask(&self) -> u16 {
        if self.by_month.is_empty() {
            return 0x1FFE; // bits 1..=12
        }
        let mut mask = 0u16;
        for &m in &self.by_month {
            if (1..=12).contains(&m) {
                mask |= 1u16 << (m as u8);
            }
        }
        mask
    }

    #[inline]
    fn day_matches_filters_fast(&self, day: Date, weekday_mask: u8, month_mask: u16) -> bool {
        (weekday_mask & (1u8 << day.weekday().to_monday_zero_offset())) != 0
            && (month_mask & (1u16 << (day.month() as u8))) != 0
            && (self.by_month_day.is_empty() || month_day_matches(day, &self.by_month_day))
            && (self.by_year_day.is_empty() || year_day_matches(day, &self.by_year_day))
    }

    fn year_candidate_days_into(
        &self,
        year: i16,
        start_date: Date,
        days: &mut Vec<Date>,
        scratch: &mut Vec<Date>,
    ) {
        if !self.by_year_day.is_empty() {
            if let Ok(jan1) = Date::new(year, 1, 1) {
                let diy = if jan1.in_leap_year() { 366_i16 } else { 365_i16 };
                for &yd in &self.by_year_day {
                    let resolved = if yd > 0 { yd } else { diy + 1 + yd };
                    if resolved >= 1
                        && resolved <= diy
                        && let Ok(d) = add_days_checked(jan1, (resolved - 1) as u64)
                    {
                        days.push(d);
                    }
                }
            }
        } else if !self.by_week_no.is_empty() {
            week_number_days_into(year, &self.by_week_no, self.week_start, days);
        } else if !self.by_month.is_empty() || !self.by_month_day.is_empty() {
            if self.by_month.is_empty() {
                month_candidate_days_into(
                    year,
                    start_date.month(),
                    start_date.day(),
                    &self.by_month_day,
                    &self.by_day,
                    days,
                );
            } else {
                for &m in &self.by_month {
                    month_candidate_days_into(
                        year,
                        m,
                        start_date.day(),
                        &self.by_month_day,
                        &self.by_day,
                        days,
                    );
                }
            }
        } else if !self.by_day.is_empty() {
            let mut year_buf = [start_date; 366];
            let len = fill_year_dates(year, &mut year_buf);
            select_by_day_into(&year_buf[..len], &self.by_day, days);
        } else if let Ok(d) = Date::new(year, start_date.month(), start_date.day()) {
            days.push(d);
        }

        if !self.by_month.is_empty() && (!self.by_year_day.is_empty() || !self.by_week_no.is_empty())
        {
            days.retain(|d| self.by_month.contains(&d.month()));
        }
        if !self.by_month_day.is_empty()
            && (!self.by_year_day.is_empty() || !self.by_week_no.is_empty())
        {
            days.retain(|&d| month_day_matches(d, &self.by_month_day));
        }
        if !self.by_day.is_empty() && (!self.by_year_day.is_empty() || !self.by_week_no.is_empty()) {
            scratch.clear();
            select_by_day_into(days, &self.by_day, scratch);
            std::mem::swap(days, scratch);
        }
        if days.len() > 1 {
            days.sort_unstable();
            days.dedup();
        }
    }

    #[inline]
    fn push_civil_times(&self, day: Date, default_time: Time, out: &mut Vec<(Date, Time)>) {
        if self.by_hour.is_empty() && self.by_minute.is_empty() && self.by_second.is_empty() {
            out.push((day, default_time));
            return;
        }
        let dh = default_time.hour();
        let dm = default_time.minute();
        let ds = default_time.second();
        let hours = if self.by_hour.is_empty() {
            std::slice::from_ref(&dh)
        } else {
            &self.by_hour
        };
        let mins = if self.by_minute.is_empty() {
            std::slice::from_ref(&dm)
        } else {
            &self.by_minute
        };
        let secs = if self.by_second.is_empty() {
            std::slice::from_ref(&ds)
        } else {
            &self.by_second
        };
        for &h in hours {
            for &m in mins {
                for &s in secs {
                    if let Ok(time) = Time::new(h, m, s, default_time.subsec_nanosecond()) {
                        out.push((day, time));
                    }
                }
            }
        }
    }
}

fn apply_by_set_pos_civil(
    candidates: &[(Date, Time)],
    by_set_pos: &[i16],
    selected: &mut Vec<(Date, Time)>,
) {
    if candidates.is_empty() {
        return;
    }
    let len = candidates.len() as isize;
    for &pos in by_set_pos {
        let idx = if pos > 0 {
            (pos as isize) - 1
        } else {
            len + (pos as isize)
        };
        if idx >= 0 && idx < len {
            selected.push(candidates[idx as usize]);
        }
    }
    if selected.len() > 1 {
        selected.sort_unstable();
        selected.dedup();
    }
}
