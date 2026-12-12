//! The combat log the game writes with `/combatlog`: finding it, following it as it grows, and
//! splitting its lines.
//!
//! A line is a timestamp, two spaces, the event, then the event's fields, comma separated:
//!
//! ```text
//! 12/7/2026 21:03:04.1234-5  SPELL_AURA_APPLIED,Player-1-0A,"Garr-Realm",0x512,0x0,Player-1-0B,"Lira-Realm",0x511,0x0,6673,"Battle Shout",0x1,BUFF
//! ```
//!
//! Older clients leave the year and the time zone out of the timestamp (`12/7 21:03:04.123`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One line of the log.
#[derive(Debug, PartialEq)]
pub struct Line<'a> {
    /// When, in seconds from an arbitrary start: only differences between lines mean anything.
    pub time: f64,
    pub event: &'a str,
    /// The fields after the event, with the quotes around names taken off.
    pub fields: Vec<&'a str>,
}

impl<'a> Line<'a> {
    pub fn parse(line: &'a str) -> Option<Self> {
        let (stamp, rest) = line.trim_end_matches(['\r', '\n']).split_once("  ")?;
        let mut fields = split_fields(rest);
        if fields.is_empty() {
            return None;
        }
        let event = fields.remove(0);
        Some(Line {
            time: parse_time(stamp)?,
            event,
            fields,
        })
    }
}

/// Splits on commas outside quotes, and takes the quotes off.
fn split_fields(text: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (index, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                fields.push(unquote(&text[start..index]));
                start = index + 1;
            }
            _ => {}
        }
    }
    fields.push(unquote(&text[start..]));
    fields
}

fn unquote(field: &str) -> &str {
    field
        .strip_prefix('"')
        .and_then(|f| f.strip_suffix('"'))
        .unwrap_or(field)
}

/// `12/7/2026 21:03:04.1234-5` or `12/7 21:03:04.123`, in seconds. Without a year it counts from
/// 2000's, which only goes wrong across New Year's Eve; the time zone is left out, since the
/// lines of one log share it.
fn parse_time(stamp: &str) -> Option<f64> {
    let (date, clock) = stamp.split_once(' ')?;
    let mut date = date.split('/');
    let month: i64 = date.next()?.parse().ok()?;
    let day: i64 = date.next()?.parse().ok()?;
    let year: i64 = match date.next() {
        Some(year) => year.parse().ok()?,
        None => 2000,
    };
    let clock = clock.split(['-', '+']).next()?;
    let mut clock = clock.split(':');
    let hours: f64 = clock.next()?.parse().ok()?;
    let minutes: f64 = clock.next()?.parse().ok()?;
    let seconds: f64 = clock.next()?.parse().ok()?;
    let days = days_from_civil(year, month, day) as f64;
    Some(days * 86400.0 + hours * 3600.0 + minutes * 60.0 + seconds)
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468
}

/// The newest combat log in a `Logs` folder: `WoWCombatLog.txt`, or one of the
/// `WoWCombatLog-<date>_<time>.txt` a newer client starts for each `/combatlog`.
pub fn newest(folder: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("WoWCombatLog") && name.ends_with(".txt")) {
            continue;
        }
        let modified = entry.metadata()?.modified()?;
        if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
            newest = Some((modified, entry.path()));
        }
    }
    Ok(newest.map(|(_, path)| path))
}

/// How much of a log already there to read on starting: enough for the last few minutes of a raid,
/// so buffs cast before the app started show.
const BACKLOG: u64 = 64 * 1024 * 1024;
/// How much to read at once.
const CHUNK: usize = 4 * 1024 * 1024;

/// A log file being followed: where it has been read to, and the start of a line the game has not
/// finished writing.
pub struct Follow {
    path: PathBuf,
    position: u64,
    partial: Vec<u8>,
    /// Starting partway in lands inside a line, whose rest is skipped.
    skip_partial: bool,
}

impl Follow {
    /// Follows a log from its start, for one the game began after the app did.
    pub fn from_start(path: PathBuf) -> Self {
        Follow {
            path,
            position: 0,
            partial: Vec::new(),
            skip_partial: false,
        }
    }

    /// Follows a log from its last [`BACKLOG`] bytes.
    pub fn from_backlog(path: PathBuf) -> std::io::Result<Self> {
        let length = std::fs::metadata(&path)?.len();
        let position = length.saturating_sub(BACKLOG);
        Ok(Follow {
            path,
            position,
            partial: Vec::new(),
            skip_partial: position > 0,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads what the game has added since the last call, a chunk at a time, and hands each whole
    /// line to `line`. Returns how many lines there were.
    pub fn read(&mut self, mut line: impl FnMut(&str)) -> std::io::Result<usize> {
        let mut file = File::open(&self.path)?;
        let length = file.metadata()?.len();
        if length < self.position {
            // Shorter than before: the game started it over.
            self.position = 0;
            self.partial.clear();
            self.skip_partial = false;
        }
        file.seek(SeekFrom::Start(self.position))?;
        let mut count = 0;
        let mut buffer = vec![0; CHUNK];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            self.position += read as u64;
            self.partial.extend_from_slice(&buffer[..read]);
            let Some(end) = self.partial.iter().rposition(|&b| b == b'\n') else {
                continue;
            };
            let whole: Vec<u8> = self.partial.drain(..=end).collect();
            let mut lines = whole.split(|&b| b == b'\n');
            if std::mem::take(&mut self.skip_partial) {
                lines.next();
            }
            for bytes in lines.filter(|bytes| !bytes.is_empty()) {
                line(&String::from_utf8_lossy(bytes));
                count += 1;
            }
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_newer_clients_line() {
        let line = Line::parse(
            "12/7/2026 21:03:04.1234-5  SPELL_AURA_APPLIED,Player-1-0A,\"Garr-Realm-US\",0x512,0x0,Player-1-0B,\"Lira-Realm-US\",0x511,0x0,6673,\"Battle Shout\",0x1,BUFF\r\n",
        )
        .unwrap();
        assert_eq!(line.event, "SPELL_AURA_APPLIED");
        assert_eq!(
            line.fields,
            [
                "Player-1-0A",
                "Garr-Realm-US",
                "0x512",
                "0x0",
                "Player-1-0B",
                "Lira-Realm-US",
                "0x511",
                "0x0",
                "6673",
                "Battle Shout",
                "0x1",
                "BUFF"
            ]
        );
        let later = Line::parse("12/8/2026 00:00:01.0000-5  UNIT_DIED").unwrap();
        let gap = later.time - line.time;
        assert!((gap - (2.0 * 3600.0 + 56.0 * 60.0 + 56.8766)).abs() < 1e-6);
    }

    #[test]
    fn parses_an_older_clients_line() {
        let line = Line::parse("12/7 21:03:04.123  SPELL_AURA_REMOVED,a,\"b, c\",d").unwrap();
        assert_eq!(line.event, "SPELL_AURA_REMOVED");
        assert_eq!(line.fields, ["a", "b, c", "d"]);
        assert!(Line::parse("not a log line").is_none());
    }

    #[test]
    fn counts_days_across_months_and_years() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            days_from_civil(2000, 3, 1) - days_from_civil(2000, 2, 28),
            2
        );
        assert_eq!(
            days_from_civil(2027, 1, 1) - days_from_civil(2026, 12, 31),
            1
        );
    }

    #[test]
    fn follows_a_growing_file() {
        let dir = std::env::temp_dir().join(format!("bloodlegion-watcher-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("WoWCombatLog-120726_210000.txt");
        std::fs::write(&path, "one\ntw").unwrap();
        assert_eq!(newest(&dir).unwrap().as_deref(), Some(path.as_path()));

        let mut follow = Follow::from_start(path.clone());
        let mut lines = Vec::new();
        follow.read(|line| lines.push(line.to_string())).unwrap();
        assert_eq!(lines, ["one"]);

        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, b"o\nthree\n"))
            .unwrap();
        follow.read(|line| lines.push(line.to_string())).unwrap();
        assert_eq!(lines, ["one", "two", "three"]);

        // Started over by the game.
        std::fs::write(&path, "four\n").unwrap();
        follow.read(|line| lines.push(line.to_string())).unwrap();
        assert_eq!(lines.last().map(String::as_str), Some("four"));

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
