//! Types for the VO2 max history:
//! `GET /metrics-service/metrics/maxmet/daily/{startDate}/{endDate}`.
//!
//! VO2 max is the most oxygen the body can use during hard exercise, in
//! ml per kg of body weight per minute. Garmin estimates it from heart rate
//! and pace (running, walking) or power (cycling), and it is one of the best
//! single markers of aerobic fitness. In the activity list it only appears
//! on the activity that produced it; this endpoint gives the history.
//!
//! Same two-step pattern as the other response types: [`MaxMetDay`]
//! mirrors one entry of Garmin's response, and `into_summary()` turns it
//! into a [`Vo2MaxDay`] for the tool.
//!
//! Found by probing (the spec differs):
//! - Not one entry per day: only days on which an estimate was updated are
//!   listed (e.g. one entry in a month of mostly strength training). A range
//!   without any is `[]`.
//! - Each entry has `generic` (the running/walking estimate the watch shows
//!   as "VO2 max") and `cycling` (cycling with a power meter), each `null`
//!   when that one wasn't updated. The spec also lists `rowing`; it hasn't
//!   been seen in real responses, but is read in case it appears.
//! - `generic` also has `sport` (`RUNNING` or `WALKING`: the kind of
//!   activity behind the update) and `subSport` (`GENERIC` so far), both
//!   missing from the spec.
//! - `vo2MaxValue` is the whole number shown in the app (as `48.0`);
//!   `vo2MaxPreciseValue` has one decimal and shows trends earlier.
//! - The dates may be at most 366 days apart (400 `{}` beyond); a reversed
//!   range returns 500 `{}`, a malformed date 404 `{}`.
//! - The optional `sport` query parameter (repeatable: `sport=RUNNING&
//!   sport=WALKING`) keeps only entries whose `sport` matches. Case doesn't
//!   matter; FIT sport names other than these return `[]`, unknown names
//!   and sub-sports (`TRAIL_RUNNING`) 400 `{}`. A comma-separated list is
//!   rejected too.
//!
//! Left out on purpose: the per-sport `calendarDate` (the same as the
//! entry's date) and a `subSport` of `GENERIC` (says nothing).

// `schemars` must be in scope for the `JsonSchema` derive below.
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

/// Sports accepted by the tool's `sports` filter, sent to Garmin as the
/// `sport` query parameter.
///
/// Only the sports Garmin estimates VO2 max for are listed; other FIT sport
/// names are accepted by Garmin but always return nothing.
///
/// `rename_all = "lowercase"` maps `Running` <-> `"running"` both when
/// reading tool input (`Deserialize`) and when writing the URL
/// (`Serialize`). Garmin's spec uses upper case, but it ignores case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Vo2MaxSport {
    /// Updates of the generic (running/walking) estimate from runs.
    Running,
    /// Updates of the generic (running/walking) estimate from walks.
    Walking,
    /// Updates of the cycling estimate (needs a power meter).
    Cycling,
    /// Updates of the rowing estimate.
    Rowing,
}

/// One entry of Garmin's response: the estimates updated on one day.
///
/// `default` on the struct fills a *missing* field with its default
/// (`None`), e.g. `rowing`, which real responses don't contain.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MaxMetDay {
    /// Running/walking estimate (the watch's main VO2 max).
    generic: Option<RawVo2Max>,
    cycling: Option<RawVo2Max>,
    rowing: Option<RawVo2Max>,
}

/// One estimate, as it arrives.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawVo2Max {
    /// Day of the update, "YYYY-MM-DD".
    calendar_date: Option<String>,
    /// Whole number shown in the app, ml/kg/min (e.g. `48.0`).
    vo2_max_value: Option<f64>,
    /// Same estimate with one decimal, ml/kg/min (e.g. `48.3`).
    vo2_max_precise_value: Option<f64>,
    /// FIT sport of the activity behind the update, e.g. `WALKING`.
    sport: Option<String>,
    /// FIT sub-sport, `GENERIC` so far.
    sub_sport: Option<String>,
}

/// One day with updated VO2 max, as the `get_vo2_max` tool returns it.
///
/// Each sport group is `None` (and left out of the JSON) when it wasn't
/// updated that day.
#[derive(Debug, Serialize)]
pub struct Vo2MaxDay {
    pub date: String,
    /// Running/walking estimate, the one the watch calls "VO2 max".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generic: Option<Vo2MaxValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycling: Option<Vo2MaxValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rowing: Option<Vo2MaxValue>,
}

/// One estimate in the tool output. Values in ml/kg/min (named like the
/// activity list's `vo2_max`); they arrive clean, so nothing is rounded.
#[derive(Debug, Serialize)]
pub struct Vo2MaxValue {
    /// Whole number, as shown in the Garmin Connect app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vo2_max: Option<f64>,
    /// One decimal: shows small changes the whole number hides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vo2_max_precise: Option<f64>,
    /// Kind of activity behind the update, lower case (`running`,
    /// `walking`), matching the tool's `sports` filter values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sport: Option<String>,
    /// Sub-sport, lower case; left out when it is `generic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_sport: Option<String>,
}

impl MaxMetDay {
    /// Converts one entry. `None` when no sport group has a value (so the
    /// day has nothing to show) or no date can be found.
    pub fn into_summary(self) -> Option<Vo2MaxDay> {
        // The date is repeated inside each sport group; take it from the
        // first group that has one. `.as_ref()` borrows each `Option`'s
        // content (we still need the groups afterwards), and `and_then`
        // reaches into the nested `Option<String>`.
        let date = [&self.generic, &self.cycling, &self.rowing]
            .into_iter()
            .find_map(|group| group.as_ref().and_then(|g| g.calendar_date.clone()))?;

        // `Option::and_then` runs `into_value` only when the group exists,
        // and keeps `None` if `into_value` itself returns `None`.
        let day = Vo2MaxDay {
            date,
            generic: self.generic.and_then(RawVo2Max::into_value),
            cycling: self.cycling.and_then(RawVo2Max::into_value),
            rowing: self.rowing.and_then(RawVo2Max::into_value),
        };
        // `matches!` checks a value against a pattern and gives a `bool`.
        // Here: every group is `None`, so there is nothing to report.
        if matches!(
            (&day.generic, &day.cycling, &day.rowing),
            (None, None, None)
        ) {
            return None;
        }
        Some(day)
    }
}

impl RawVo2Max {
    /// Converts one estimate; `None` if it has no value at all.
    fn into_value(self) -> Option<Vo2MaxValue> {
        if self.vo2_max_value.is_none() && self.vo2_max_precise_value.is_none() {
            return None;
        }
        Some(Vo2MaxValue {
            vo2_max: self.vo2_max_value,
            vo2_max_precise: self.vo2_max_precise_value,
            // `.map(|s| s.to_lowercase())` changes the text only if present.
            sport: self.sport.map(|s| s.to_lowercase()),
            sub_sport: self
                .sub_sport
                .map(|s| s.to_lowercase())
                // `filter` turns `Some("generic")` into `None`.
                .filter(|s| s != "generic"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a JSON list the way the client does and converts it.
    fn convert(json: serde_json::Value) -> serde_json::Value {
        let raw: Vec<MaxMetDay> = serde_json::from_value(json).unwrap();
        let days: Vec<Vo2MaxDay> = raw
            .into_iter()
            .filter_map(MaxMetDay::into_summary)
            .collect();
        serde_json::to_value(days).unwrap()
    }

    #[test]
    fn real_entries_are_converted() {
        // Shape of real entries: `rowing` absent, `cycling` null.
        let out = convert(serde_json::json!([
            {"generic": {"calendarDate": "2026-10-13", "vo2MaxPreciseValue": 48.2,
                         "vo2MaxValue": 48.0, "sport": "RUNNING", "subSport": "GENERIC"},
             "cycling": null},
            {"generic": {"calendarDate": "2026-11-13", "vo2MaxPreciseValue": 48.3,
                         "vo2MaxValue": 48.0, "sport": "WALKING", "subSport": "GENERIC"},
             "cycling": null}
        ]));
        assert_eq!(
            out,
            serde_json::json!([
                {"date": "2026-10-13",
                 "generic": {"vo2_max": 48.0, "vo2_max_precise": 48.2, "sport": "running"}},
                {"date": "2026-11-13",
                 "generic": {"vo2_max": 48.0, "vo2_max_precise": 48.3, "sport": "walking"}}
            ])
        );
    }

    #[test]
    fn spec_shaped_cycling_entry_is_converted() {
        // Shape from the spec (no `sport` fields), values made up.
        let out = convert(serde_json::json!([
            {"generic": null,
             "cycling": {"calendarDate": "2026-10-20", "vo2MaxPreciseValue": 51.6,
                         "vo2MaxValue": 52.0},
             "rowing": null}
        ]));
        assert_eq!(
            out,
            serde_json::json!([
                {"date": "2026-10-20", "cycling": {"vo2_max": 52.0, "vo2_max_precise": 51.6}}
            ])
        );
    }

    #[test]
    fn empty_entries_are_dropped() {
        let out = convert(serde_json::json!([
            {"generic": null, "cycling": null},
            {"generic": {"calendarDate": "2026-10-20", "vo2MaxValue": null}}
        ]));
        assert_eq!(out, serde_json::json!([]));
    }
}
