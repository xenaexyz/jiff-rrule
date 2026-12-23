//! RFC 5545 recurrence set (`RRULE` + `RDATE` - `EXDATE` - optional `EXRULE`).

use std::collections::BTreeSet;

use jiff::{Timestamp, ToSpan, ZonedDateTime};

use super::types::{RRuleError, RRuleSet};

impl RRuleSet {
    /// Expands the recurrence set using its parsed `DTSTART` in `[range_start, range_end)`.
    pub fn expand(
        &self,
        range_start: Timestamp,
        range_end: Timestamp,
        limit: usize,
    ) -> Result<Vec<ZonedDateTime>, RRuleError> {
        let dt_start = self.dtstart.as_ref().ok_or(RRuleError::MissingDtStart)?;
        self.expand_in_range(dt_start, range_start, range_end, limit)
    }

    /// Expands the recurrence set in `[range_start, range_end)` up to `limit` sorted unique instants.
    pub fn expand_in_range(
        &self,
        dt_start: &ZonedDateTime,
        range_start: Timestamp,
        range_end: Timestamp,
        limit: usize,
    ) -> Result<Vec<ZonedDateTime>, RRuleError> {
        if range_end <= range_start {
            return Err(RRuleError::InvalidRange);
        }
        if limit == 0 {
            return Ok(Vec::new());
        }
        let tz = dt_start.time_zone();
        // Only materialize EXDATEs inside the queried window so historical exclusions
        // do not inflate memory or force every rule to over-expand.
        #[cfg_attr(
            not(feature = "exrule"),
            expect(
                unused_mut,
                reason = "exrule feature inserts expanded exclusion timestamps into this set."
            )
        )]
        let mut excluded: BTreeSet<Timestamp> = self
            .exdates
            .iter()
            .copied()
            .filter(|&ts| ts >= range_start && ts < range_end)
            .collect();

        #[cfg(feature = "exrule")]
        for rule in &self.exrules {
            let ex = rule.expand_in_range(dt_start, range_start, range_end, usize::MAX)?;
            for item in ex {
                excluded.insert(item.timestamp());
            }
        }

        let per_rule_limit = limit.saturating_add(excluded.len());
        let mut included: Vec<ZonedDateTime> = Vec::new();
        for rule in &self.rrules {
            let occs = rule.expand_in_range(dt_start, range_start, range_end, per_rule_limit)?;
            included.extend(occs);
        }
        for &rdate in &self.rdates {
            if rdate >= range_start && rdate < range_end && !excluded.contains(&rdate) {
                included.push(rdate.to_zoned_datetime(tz.clone()));
            }
        }

        if included.len() > 1 && !included.is_sorted_by_key(ZonedDateTime::timestamp) {
            included.sort_by_key(ZonedDateTime::timestamp);
        }
        if included.len() > 1 {
            included.dedup_by_key(|z| z.timestamp());
        }
        if !excluded.is_empty() {
            included.retain(|z| !excluded.contains(&z.timestamp()));
        }
        included.truncate(limit);
        Ok(included)
    }

    /// Returns the 0-based `index`th occurrence of the recurrence set starting at `dt_start`.
    pub fn nth(
        &self,
        dt_start: &ZonedDateTime,
        index: usize,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        #[cfg(feature = "exrule")]
        let no_exrules = self.exrules.is_empty();
        #[cfg(not(feature = "exrule"))]
        let no_exrules = true;

        // Streaming fast path: single rule with no extra dates or exclusions.
        if self.rrules.len() == 1 && self.rdates.is_empty() && self.exdates.is_empty() && no_exrules
        {
            return self.rrules[0].nth(dt_start, index);
        }

        // Single-pass O(N) streaming path for single rule with EXDATEs (no RDATEs / EXRULEs).
        if self.rrules.len() == 1 && self.rdates.is_empty() && no_exrules {
            let ex_set: BTreeSet<Timestamp> = self.exdates.iter().copied().collect();
            return self.rrules[0].nth_excluding(dt_start, index, &ex_set);
        }

        let far_end = Timestamp::MAX;
        let target = index.checked_add(1).ok_or(RRuleError::Overflow("count"))?;
        let items = self.expand_in_range(dt_start, dt_start.timestamp(), far_end, target)?;
        Ok(items.into_iter().nth(index))
    }

    /// Returns `true` if `candidate` is an active (non-excluded) occurrence of this set.
    pub fn matches(
        &self,
        dt_start: &ZonedDateTime,
        candidate: Timestamp,
    ) -> Result<bool, RRuleError> {
        if self.exdates.contains(&candidate) {
            return Ok(false);
        }
        #[cfg(feature = "exrule")]
        for rule in &self.exrules {
            if rule.matches(dt_start, candidate)? {
                return Ok(false);
            }
        }
        if self.rdates.contains(&candidate) {
            return Ok(true);
        }
        for rule in &self.rrules {
            if rule.matches(dt_start, candidate)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Returns the first active occurrence after (or at, if `inclusive`) `after`.
    ///
    /// Streams candidates in O(1) memory without materializing unbounded `EXRULE` sets.
    pub fn next_after(
        &self,
        dt_start: &ZonedDateTime,
        after: Timestamp,
        inclusive: bool,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        let tz = dt_start.time_zone();
        let mut cursor = if inclusive {
            after
        } else {
            match after.checked_add(1.nanosecond()) {
                Ok(ts) => ts,
                Err(_) => return Ok(None),
            }
        };

        loop {
            if cursor >= Timestamp::MAX {
                return Ok(None);
            }
            let mut best: Option<ZonedDateTime> = None;
            for rule in &self.rrules {
                if let Some(occ) = rule.next_after(dt_start, cursor, true)?
                    && best
                        .as_ref()
                        .is_none_or(|b| occ.timestamp() < b.timestamp())
                {
                    best = Some(occ);
                }
            }
            for &rdate in &self.rdates {
                if rdate >= cursor && best.as_ref().is_none_or(|b| rdate < b.timestamp()) {
                    best = Some(rdate.to_zoned_datetime(tz.clone()));
                }
            }

            let Some(candidate) = best else {
                return Ok(None);
            };
            let ts = candidate.timestamp();
            #[cfg_attr(
                not(feature = "exrule"),
                expect(
                    unused_mut,
                    reason = "exrule feature updates is_excluded when matching exclusion rules."
                )
            )]
            let mut is_excluded = self.exdates.contains(&ts);
            #[cfg(feature = "exrule")]
            if !is_excluded {
                for exrule in &self.exrules {
                    if exrule.matches(dt_start, ts)? {
                        is_excluded = true;
                        break;
                    }
                }
            }
            if !is_excluded {
                return Ok(Some(candidate));
            }
            cursor = match ts.checked_add(1.nanosecond()) {
                Ok(next) => next,
                Err(_) => return Ok(None),
            };
        }
    }

    /// Returns the last active occurrence before (or at, if `inclusive`) `before`.
    ///
    /// Streams candidates in O(1) memory without materializing unbounded `EXRULE` sets.
    pub fn prev_before(
        &self,
        dt_start: &ZonedDateTime,
        before: Timestamp,
        inclusive: bool,
    ) -> Result<Option<ZonedDateTime>, RRuleError> {
        let tz = dt_start.time_zone();
        #[cfg_attr(
            not(feature = "exrule"),
            expect(
                unused_mut,
                reason = "exrule feature steps cursor_before backward when an exrule matches."
            )
        )]
        let mut cursor_before = before;
        #[cfg_attr(
            not(feature = "exrule"),
            expect(
                unused_mut,
                reason = "exrule feature switches cursor_inclusive to false when stepping backward."
            )
        )]
        let mut cursor_inclusive = inclusive;
        let exdates: BTreeSet<Timestamp> = self.exdates.iter().copied().collect();
        let ex_ref = (!exdates.is_empty()).then_some(&exdates);

        #[cfg_attr(
            not(feature = "exrule"),
            expect(
                clippy::never_loop,
                reason = "Loop repeats only when the exrule feature skips an excluded candidate."
            )
        )]
        loop {
            let range_end = if cursor_inclusive {
                match cursor_before.checked_add(1.nanosecond()) {
                    Ok(ts) => ts,
                    Err(_) => Timestamp::MAX,
                }
            } else {
                cursor_before
            };

            let mut best: Option<ZonedDateTime> = None;
            for rule in &self.rrules {
                if let Some(occ) =
                    rule.prev_before_excluding(dt_start, cursor_before, cursor_inclusive, ex_ref)?
                    && best
                        .as_ref()
                        .is_none_or(|b| occ.timestamp() > b.timestamp())
                {
                    best = Some(occ);
                }
            }
            for &rdate in &self.rdates {
                if rdate < range_end
                    && !exdates.contains(&rdate)
                    && best.as_ref().is_none_or(|b| rdate > b.timestamp())
                {
                    best = Some(rdate.to_zoned_datetime(tz.clone()));
                }
            }

            let Some(candidate) = best else {
                return Ok(None);
            };
            #[cfg(feature = "exrule")]
            {
                let ts = candidate.timestamp();
                let mut excluded_by_rule = false;
                for exrule in &self.exrules {
                    if exrule.matches(dt_start, ts)? {
                        excluded_by_rule = true;
                        break;
                    }
                }
                if excluded_by_rule {
                    cursor_before = ts;
                    cursor_inclusive = false;
                    continue;
                }
            }
            return Ok(Some(candidate));
        }
    }
}
