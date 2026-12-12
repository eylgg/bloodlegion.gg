//! Who has each watched buff, from whom, and for how much longer, worked out from the log's lines.
//!
//! The log says when a buff lands (`SPELL_AURA_APPLIED`), is cast again (`SPELL_AURA_REFRESH`) or
//! comes off (`SPELL_AURA_REMOVED`), and who cast it, but never how long it lasts: the time left is
//! the buff's duration counted from the last time it landed.
//!
//! Who you are and who is in your group come from the unit flags on each line: the log marks you
//! as `AFFILIATION_MINE`, your party as `AFFILIATION_PARTY` and the rest of your raid as
//! `AFFILIATION_RAID`.

use std::collections::HashMap;

use crate::log::Line;

const AFFILIATION_MINE: u32 = 0x1;
const AFFILIATION_PARTY: u32 = 0x2;
const AFFILIATION_RAID: u32 = 0x4;
const TYPE_PLAYER: u32 = 0x400;

/// How long someone the log has not mentioned stays in your group, in seconds.
const GROUP_TIMEOUT: f64 = 10.0 * 60.0;

/// A buff to watch.
#[derive(Clone, Debug, PartialEq)]
pub struct Spell {
    /// As the log names it, or its spell id.
    pub name: String,
    /// How long it lasts, in seconds.
    pub duration: f64,
}

impl std::str::FromStr for Spell {
    type Err = String;

    /// `Battle Shout=180`: the name or spell id, and the duration in seconds.
    fn from_str(text: &str) -> Result<Self, String> {
        let (name, duration) = text
            .rsplit_once('=')
            .ok_or_else(|| format!("`{text}` needs its duration: `{text}=SECONDS`"))?;
        let duration: f64 = duration
            .trim()
            .parse()
            .map_err(|_| format!("`{duration}` is not a number of seconds"))?;
        if duration <= 0.0 {
            return Err("a duration must be more than 0 seconds".into());
        }
        Ok(Spell {
            name: name.trim().to_string(),
            duration,
        })
    }
}

/// A buff on one player.
struct Buff {
    caster: String,
    caster_name: String,
    /// When it last landed, in log time.
    landed: f64,
}

/// One watched spell and the players it is on, by GUID.
struct Watch {
    spell: Spell,
    buffs: HashMap<String, Buff>,
}

struct Member {
    name: String,
    /// When the log last mentioned them, in log time.
    seen: f64,
}

/// Turns the time the computer keeps into the time the log keeps.
///
/// The game writes lines a little after they happen, and in batches, so a line read now may be a
/// few seconds old. The smallest gap seen between reading a line and its timestamp is the one the
/// least delayed line had, so it is the closest to the true offset.
#[derive(Default)]
struct Clock {
    offset: Option<f64>,
}

impl Clock {
    fn saw(&mut self, log_time: f64, wall: f64) {
        let offset = wall - log_time;
        if self.offset.is_none_or(|known| offset < known) {
            self.offset = Some(offset);
        }
    }

    fn now(&self, wall: f64) -> Option<f64> {
        self.offset.map(|offset| wall - offset)
    }
}

pub struct Tracker {
    watches: Vec<Watch>,
    me: Option<String>,
    /// Players in your group, you too, by GUID.
    group: HashMap<String, Member>,
    clock: Clock,
}

/// What the window shows for one watched spell.
#[derive(Debug, PartialEq)]
pub struct View {
    pub spell: Spell,
    pub you: You,
    /// Everyone whose buff is on someone, by name.
    pub casters: Vec<Caster>,
    /// Who in your group has none, by name.
    pub missing: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum You {
    /// The log has not shown you yet.
    Unknown,
    Missing,
    Buffed {
        caster: String,
        left: f64,
    },
}

#[derive(Debug, PartialEq)]
pub struct Caster {
    pub name: String,
    /// How many players it is on.
    pub players: usize,
    /// The most time left on any of them, in seconds.
    pub left: f64,
}

/// A name without its realm: `Garr-Realm-US` is `Garr`.
fn short(name: &str) -> String {
    name.split('-').next().unwrap_or(name).to_string()
}

fn flags(text: &str) -> u32 {
    u32::from_str_radix(text.trim_start_matches("0x"), 16).unwrap_or(0)
}

impl Tracker {
    pub fn new(spells: Vec<Spell>) -> Self {
        Tracker {
            watches: spells
                .into_iter()
                .map(|spell| Watch {
                    spell,
                    buffs: HashMap::new(),
                })
                .collect(),
            me: None,
            group: HashMap::new(),
            clock: Clock::default(),
        }
    }

    /// Takes in one line of the log, read at `wall` seconds on the computer's clock.
    pub fn line(&mut self, line: &Line, wall: f64) {
        self.clock.saw(line.time, wall);
        // Every unit event starts with its source and destination: GUID, name, flags, raid flags.
        let fields = &line.fields;
        if fields.len() < 8 {
            return;
        }
        self.unit(fields[0], fields[1], fields[2], line.time);
        self.unit(fields[4], fields[5], fields[6], line.time);
        let target = fields[4];
        if !target.starts_with("Player-") {
            return;
        }
        if line.event == "UNIT_DIED" {
            for watch in &mut self.watches {
                watch.buffs.remove(target);
            }
            return;
        }
        // Spell events go on with the spell's id and name.
        let (Some(id), Some(name)) = (fields.get(8), fields.get(9)) else {
            return;
        };
        for watch in &mut self.watches {
            if watch.spell.name != *name && watch.spell.name != *id {
                continue;
            }
            match line.event {
                "SPELL_AURA_APPLIED" | "SPELL_AURA_REFRESH" => {
                    watch.buffs.insert(
                        target.to_string(),
                        Buff {
                            caster: fields[0].to_string(),
                            caster_name: short(fields[1]),
                            landed: line.time,
                        },
                    );
                }
                "SPELL_AURA_REMOVED" => {
                    watch.buffs.remove(target);
                }
                _ => {}
            }
        }
    }

    /// Notes you and the players in your group.
    fn unit(&mut self, guid: &str, name: &str, flags_text: &str, time: f64) {
        if !guid.starts_with("Player-") {
            return;
        }
        let flags = flags(flags_text);
        if flags & (AFFILIATION_MINE | AFFILIATION_PARTY | AFFILIATION_RAID) == 0 {
            return;
        }
        if flags & AFFILIATION_MINE != 0 && flags & TYPE_PLAYER != 0 {
            self.me = Some(guid.to_string());
        }
        self.group.insert(
            guid.to_string(),
            Member {
                name: short(name),
                seen: time,
            },
        );
    }

    /// What there is to show for each watched spell at `wall` seconds on the computer's clock.
    pub fn view(&self, wall: f64) -> Vec<View> {
        let now = self.clock.now(wall);
        self.watches
            .iter()
            .map(|watch| match now {
                Some(now) => self.watch_view(watch, now),
                None => View {
                    spell: watch.spell.clone(),
                    you: You::Unknown,
                    casters: Vec::new(),
                    missing: Vec::new(),
                },
            })
            .collect()
    }

    fn watch_view(&self, watch: &Watch, now: f64) -> View {
        // The buffs that have not run out, with their time left.
        let active: HashMap<&str, (&Buff, f64)> = watch
            .buffs
            .iter()
            .filter_map(|(target, buff)| {
                let left = buff.landed + watch.spell.duration - now;
                (left > 0.0).then_some((target.as_str(), (buff, left)))
            })
            .collect();

        let you = match &self.me {
            None => You::Unknown,
            Some(me) => match active.get(me.as_str()) {
                Some((buff, left)) => You::Buffed {
                    caster: buff.caster_name.clone(),
                    left: *left,
                },
                None => You::Missing,
            },
        };

        let mut by_caster: HashMap<&str, Caster> = HashMap::new();
        for (buff, left) in active.values() {
            let caster = by_caster.entry(&buff.caster).or_insert_with(|| Caster {
                name: buff.caster_name.clone(),
                players: 0,
                left: 0.0,
            });
            caster.players += 1;
            caster.left = caster.left.max(*left);
        }
        let mut casters: Vec<Caster> = by_caster.into_values().collect();
        casters.sort_by(|a, b| a.name.cmp(&b.name));

        let mut missing: Vec<String> = self
            .group
            .iter()
            .filter(|(guid, member)| {
                Some(*guid) != self.me.as_ref()
                    && now - member.seen < GROUP_TIMEOUT
                    && !active.contains_key(guid.as_str())
            })
            .map(|(_, member)| member.name.clone())
            .collect();
        missing.sort();

        View {
            spell: watch.spell.clone(),
            you,
            casters,
            missing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GARR: &str = "Player-1-0A,\"Garr-Realm-US\",0x514";
    const ME: &str = "Player-1-0B,\"Lira-Realm-US\",0x511";
    const THORN: &str = "Player-1-0C,\"Thorn-Realm-US\",0x512";
    const STRANGER: &str = "Player-1-0D,\"Stranger-Realm-US\",0x548";

    fn feed(tracker: &mut Tracker, time: &str, event: &str, source: &str, dest: &str, wall: f64) {
        feed_spell(
            tracker,
            time,
            event,
            source,
            dest,
            "6673,\"Battle Shout\"",
            wall,
        );
    }

    fn feed_spell(
        tracker: &mut Tracker,
        time: &str,
        event: &str,
        source: &str,
        dest: &str,
        spell: &str,
        wall: f64,
    ) {
        let text =
            format!("12/7/2026 21:{time}.0000-5  {event},{source},0x0,{dest},0x0,{spell},0x1,BUFF");
        tracker.line(&Line::parse(&text).unwrap(), wall);
    }

    fn shout() -> Spell {
        "Battle Shout=180".parse().unwrap()
    }

    #[test]
    fn reads_spells_to_watch() {
        assert_eq!(
            "Mark of the Wild = 1800".parse::<Spell>().unwrap(),
            Spell {
                name: "Mark of the Wild".into(),
                duration: 1800.0
            }
        );
        assert!("Battle Shout".parse::<Spell>().is_err());
        assert!("Battle Shout=soon".parse::<Spell>().is_err());
        assert!("Battle Shout=0".parse::<Spell>().is_err());
    }

    #[test]
    fn follows_who_shouted_on_whom() {
        let mut tracker = Tracker::new(vec![shout()]);
        assert_eq!(tracker.view(0.0)[0].you, You::Unknown);

        feed(&mut tracker, "00:00", "SPELL_AURA_APPLIED", GARR, ME, 100.0);
        feed(
            &mut tracker,
            "00:00",
            "SPELL_AURA_APPLIED",
            GARR,
            THORN,
            100.0,
        );
        // Someone outside the group, buffed by a warrior who is: not counted as missing.
        feed(
            &mut tracker,
            "00:30",
            "SPELL_CAST_SUCCESS",
            STRANGER,
            GARR,
            130.0,
        );

        let view = &tracker.view(160.0)[0];
        assert_eq!(
            view.you,
            You::Buffed {
                caster: "Garr".into(),
                left: 120.0
            }
        );
        assert_eq!(
            view.casters,
            [Caster {
                name: "Garr".into(),
                players: 2,
                left: 120.0
            }]
        );
        // Garr is in the raid and has no shout.
        assert_eq!(view.missing, ["Garr"]);

        // Thorn loses it; a minute later Garr shouts again on you only.
        feed(
            &mut tracker,
            "01:00",
            "SPELL_AURA_REMOVED",
            GARR,
            THORN,
            160.0,
        );
        feed(&mut tracker, "02:00", "SPELL_AURA_REFRESH", GARR, ME, 220.0);
        let view = &tracker.view(220.0)[0];
        assert_eq!(
            view.you,
            You::Buffed {
                caster: "Garr".into(),
                left: 180.0
            }
        );
        assert_eq!(view.missing, ["Garr", "Thorn"]);

        // Three minutes after that it has run out.
        let view = &tracker.view(401.0)[0];
        assert_eq!(view.you, You::Missing);
        assert!(view.casters.is_empty());
    }

    #[test]
    fn watches_several_spells_apart() {
        let mark = Spell {
            name: "Mark of the Wild".into(),
            duration: 1800.0,
        };
        // Watched by spell id.
        let intellect = Spell {
            name: "1459".into(),
            duration: 1800.0,
        };
        let mut tracker = Tracker::new(vec![shout(), mark, intellect]);
        feed(&mut tracker, "00:00", "SPELL_AURA_APPLIED", GARR, ME, 0.0);
        let mark = "1126,\"Mark of the Wild\"";
        feed_spell(
            &mut tracker,
            "00:00",
            "SPELL_AURA_APPLIED",
            THORN,
            ME,
            mark,
            0.0,
        );
        let intellect = "1459,\"Arcane Intellect\"";
        feed_spell(
            &mut tracker,
            "00:00",
            "SPELL_AURA_APPLIED",
            THORN,
            GARR,
            intellect,
            0.0,
        );

        let views = tracker.view(300.0);
        assert_eq!(views[0].you, You::Missing);
        assert_eq!(
            views[1].you,
            You::Buffed {
                caster: "Thorn".into(),
                left: 1500.0
            }
        );
        assert_eq!(views[2].you, You::Missing);
        assert_eq!(views[2].casters[0].name, "Thorn");
        assert_eq!(views[2].missing, ["Thorn"]);
    }

    #[test]
    fn keeps_the_least_delayed_clock() {
        let mut clock = Clock::default();
        // Read 5 s late, then 1 s late: the second is the better guess.
        clock.saw(10.0, 15.0);
        clock.saw(20.0, 21.0);
        clock.saw(30.0, 34.0);
        assert_eq!(clock.now(50.0), Some(49.0));
    }
}
