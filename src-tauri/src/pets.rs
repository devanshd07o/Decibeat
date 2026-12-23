use crate::controller::unix_timestamp_ms;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

// Keep the render thread independent of workspace locks and disk access.
static EQUIPPED: AtomicU64 = AtomicU64::new(0);
pub const RANKS: [u32; 5] = [0, 30, 90, 180, 300];
pub const ZENITH_NORMAL_DAYS: usize = 8;
pub const ZENITH_HEAVY_DAYS: usize = 5;
pub const ZENITH_HEAVY_XP: u32 = 500;
const MONTH: u64 = 30 * 86_400_000;

pub(crate) fn local_day(ms: u64) -> i32 {
    let date = time::OffsetDateTime::from_unix_timestamp((ms / 1000) as i64)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let offset = time::UtcOffset::local_offset_at(date).unwrap_or(time::UtcOffset::UTC);
    date.to_offset(offset).date().to_julian_day() - 2440588
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub xp: u32,
    pub days: Vec<i32>,
    pub selected: usize,
    pub until: [u64; 5],
    #[serde(skip)]
    last_hit: u64,
}

impl Progress {
    pub fn sync(&self) {
        let id = self.selected;
        let until = self.until.get(id).copied().unwrap_or(0);
        EQUIPPED.store((until << 3) | (id.min(4) as u64), Ordering::Relaxed);
    }

    pub fn import_days(
        &mut self,
        history: &std::collections::VecDeque<crate::storage::HistoryEntry>,
    ) {
        if !self.days.is_empty() {
            return;
        }
        let now = unix_timestamp_ms();
        let today = local_day(now);
        self.days = history
            .iter()
            .filter(|h| !h.dismissed && h.timestamp_ms <= now)
            .map(|h| local_day(h.timestamp_ms))
            .filter(|&d| d > today - 30)
            .collect();
        self.days.sort_unstable();
        self.days.dedup();
        let old = self.xp;
        self.xp = self.xp.max(self.days.len() as u32 * 20);
        self.unlock(now, today, old, false);
    }

    pub fn earn(&mut self, now: u64, win: bool) {
        let today = local_day(now);
        self.days.retain(|&d| d > today - 30 && d <= today);
        let first = !self.days.contains(&today);
        if first {
            self.days.push(today);
        }
        let old = self.xp;
        let points = if win { 10 } else { 5 };
        self.xp = old.saturating_add(points + if first { 15 } else { 0 });
        self.unlock(now, today, old, win);
    }

    fn unlock(&mut self, now: u64, today: i32, old: u32, win: bool) {
        for (i, &goal) in RANKS.iter().enumerate().take(4).skip(1) {
            if self.xp >= goal && (old < goal || (win && now >= self.until[i])) {
                self.until[i] = now + MONTH;
            }
        }
        let end = self.until[4];
        if end == 0 {
            let normal_ok = self.days.len() >= ZENITH_NORMAL_DAYS && self.xp >= RANKS[4];
            let heavy_ok = self.days.len() >= ZENITH_HEAVY_DAYS && self.xp >= ZENITH_HEAVY_XP;
            if normal_ok || heavy_ok {
                self.until[4] = now + MONTH;
            }
        } else {
            // Count fresh days only. Prepay at most the next 30-day term.
            let start = local_day(end.saturating_sub(MONTH)).max(today - 30);
            if self.days.iter().filter(|&&d| d > start).count() >= 7 {
                self.until[4] = end.max(now) + MONTH;
            }
        }
    }

    pub fn play(&mut self, choice: Option<usize>, now: u64) -> Result<(), String> {
        if let Some(i) = choice {
            if i != 0 && self.until.get(i).copied().unwrap_or(0) <= now {
                return Err("Unlock this pet first.".into());
            }
            self.selected = i;
        } else {
            if now.saturating_sub(self.last_hit) < 750 {
                return Err("Wait for the next beat.".into());
            }
            self.last_hit = now;
            self.earn(now, true);
        }
        Ok(())
    }
}

pub fn active() -> usize {
    let value = EQUIPPED.load(Ordering::Relaxed);
    if value >> 3 > unix_timestamp_ms() {
        (value & 7) as usize
    } else {
        0
    }
}

#[test]
fn unlock_expire_renew() {
    let mut p = Progress::default();
    let start = 1_800_000_000_000;
    let day = 86_400_000;
    assert!(p.play(Some(1), start).is_err());
    for i in 0..40 {
        p.play(None, start + i * 1000).unwrap();
    }
    assert_eq!(p.xp, 415);
    assert_eq!(p.days.len(), 1);
    assert!(p.play(None, start + 39001).is_err());
    assert!(p.play(Some(4), start + 40000).is_err());
    for i in 1..4 {
        p.earn(start + i * day, false);
    }
    assert_eq!(p.until[4], 0);
    // Day 5 pushes XP from 475 -> 495 (still < 500), next activity unlocks heavy-use Zenith.
    p.earn(start + 4 * day, false);
    assert_eq!(p.until[4], 0);
    p.earn(start + 4 * day + 1000, false);
    let end = start + 34 * day + 1000;
    assert_eq!(p.until[4], end);
    p.play(Some(4), start + 4 * day + 2000).unwrap();
    for i in 5..=11 {
        p.earn(start + i * day, false);
    }
    assert_eq!(p.until[4], end + MONTH);
    p.earn(start + 12 * day, false);
    assert_eq!(p.until[4], end + MONTH);
    assert!(p.play(Some(4), end + MONTH).is_err());
    for i in 0..7 {
        p.earn(end + MONTH + i * day, true);
    }
    assert!(p.play(Some(4), end + MONTH + 7 * day).is_ok());
    assert_eq!(p.days.len(), 7);
    let saved = serde_json::to_string(&p).unwrap();
    assert_eq!(
        serde_json::from_str::<Progress>(&saved).unwrap().days,
        p.days
    );
}

#[test]
fn heavy_use_unlocks_zenith_in_five_days_and_normal_in_eight() {
    let start = 1_800_000_000_000;
    let day = 86_400_000;

    let mut heavy = Progress::default();
    for d in 0..5 {
        heavy.earn(start + d * day, false);
        for hit in 1..=8 {
            heavy.earn(start + d * day + hit * 1000, true);
        }
    }
    assert_eq!(heavy.days.len(), 5);
    assert_eq!(heavy.xp, 500);
    assert!(heavy.until[4] > 0);

    let mut almost = Progress::default();
    for d in 0..4 {
        almost.earn(start + d * day, true);
    }
    almost.xp = 600;
    almost.earn(start + 3 * day + 2000, true);
    assert_eq!(almost.days.len(), 4);
    assert_eq!(almost.until[4], 0);

    let mut normal = Progress::default();
    for d in 0..8 {
        normal.earn(start + d * 2 * day, false);
        normal.earn(start + d * 2 * day + 1000, true);
        normal.earn(start + d * 2 * day + 2000, true);
    }
    assert_eq!(normal.days.len(), 8);
    assert_eq!(normal.xp, 320);
    assert!(normal.until[4] > 0);
}
