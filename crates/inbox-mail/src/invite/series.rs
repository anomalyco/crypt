//! Expand common daily and weekly rules in the meeting's own time zone.
//! Jump straight to the requested week, even for a series that began years ago.
use super::*;

#[derive(Serialize, Deserialize)]
pub struct Series {
    wall: i64,
    zone: Option<String>,
    step: i64,
    offsets: Vec<i64>,
    count: Option<u32>,
    until_ms: Option<i64>,
    excluded: Vec<i64>,
}

impl Invitation {
    /// Leave rules we can't reproduce exactly as a single, labelled invitation.
    pub fn series(&self) -> Option<Series> {
        let start = self.start.as_ref()?;
        let r = self.recurrence.as_ref()?;
        if self.recurrence_id.is_some() || r.exceptions != r.excluded_ms.len() || r.words.is_none() {
            return None;
        }
        let mut interval = 1;
        let mut count = None;
        let mut until_ms = None;
        let mut days = None;
        let mut weekly = false;
        let mut week_start = 0;
        for p in r.rule.split(';').filter(|s| !s.is_empty()) {
            let (name, value) = p.split_once('=')?;
            let v = value.trim();
            match name.trim().to_ascii_uppercase().as_str() {
                "FREQ" if v.eq_ignore_ascii_case("WEEKLY") => weekly = true,
                "FREQ" if v.eq_ignore_ascii_case("DAILY") => {}
                "INTERVAL" => interval = i64::from(digits(v).filter(|&n| n > 0)?),
                "BYDAY" => days = Some(plain_days(v)?),
                "WKST" => week_start = weekday_code(v)?,
                "COUNT" => count = Some(digits(v).filter(|&n| n > 0)?),
                "UNTIL" => {
                    let (civil, date) = parse_civil(v.trim_end_matches(['Z', 'z']))?;
                    if date != start.date_only || v.ends_with(['Z', 'z']) != start.zone.is_some() {
                        return None;
                    }
                    until_ms = Some(civil.secs() * 1000);
                }
                _ => return None,
            }
        }
        let civil = parse_wall(&start.wall)?;
        let zone = start.zone.clone().filter(|z| z != "UTC");
        if let Some(z) = &zone {
            // Don't replace a private VTIMEZONE with a guessed offset.
            if !iana_name(z) || jiff::tz::TimeZone::get(z).is_err()
                || Zones::new(Vec::new()).utc_of(&Frame::Zone(z.clone()), civil.secs())? * 1000 != start.utc_ms
            {
                return None;
            }
        }
        let (step, offsets) = if weekly || days.is_some() {
            if !weekly && interval != 1 { return None; }
            let day = civil.weekday();
            let mut offsets = Vec::new();
            for wd in days.unwrap_or_else(|| vec![day]) {
                let distance = i64::from((wd + 7 - week_start) % 7) - i64::from((day + 7 - week_start) % 7);
                offsets.push(distance.rem_euclid(7 * interval));
            }
            offsets.sort_unstable();
            if offsets.first() != Some(&0) { return None; }
            (interval * 7, offsets)
        } else {
            (interval, vec![0])
        };
        Some(Series { wall: civil.secs(), zone, step, offsets, count, until_ms, excluded: r.excluded_ms.clone() })
    }
}

impl Series {
    /// UTC milliseconds (nominal milliseconds for floating times and dates).
    /// Excluded instances still count toward COUNT, as RFC 5545 requires.
    pub fn starts(&self, from_ms: i64, to_ms: i64) -> Vec<i64> {
        let mut starts = Vec::new();
        if self.step <= 0 || self.step > 7 * i64::from(u32::MAX) || self.offsets.len() > 7
            || !(1..=72 * 86_400_000).contains(&to_ms.saturating_sub(from_ms))
        {
            return starts;
        }
        let frame = self.zone.as_ref().map_or(Frame::Utc, |zone| Frame::Zone(zone.clone()));
        let mut zones = Zones::new(Vec::new());
        let distance = |ms: i64| (ms.div_euclid(1000).saturating_sub(self.wall)).div_euclid(86_400);
        let first = ((distance(from_ms) - 1).div_euclid(self.step)).max(0);
        let last = (distance(to_ms) + 1).div_euclid(self.step);
        for period in first..=last {
            for (n, &offset) in self.offsets.iter().enumerate() {
                let index = period * self.offsets.len() as i64 + n as i64;
                if self.count.is_some_and(|cap| index >= i64::from(cap)) { return starts; }
                let day = period.saturating_mul(self.step).saturating_add(offset);
                let wall = self.wall.saturating_add(day.saturating_mul(86_400));
                if !(MIN_SECS..=MAX_SECS).contains(&wall) { continue; }
                let Some(utc) = zones.utc_of(&frame, wall) else { continue };
                let ms = utc * 1000;
                if self.until_ms.is_some_and(|end| ms > end) { return starts; }
                if (from_ms..to_ms).contains(&ms) && !self.excluded.contains(&ms) {
                    starts.push(ms);
                }
            }
        }
        starts
    }
}
