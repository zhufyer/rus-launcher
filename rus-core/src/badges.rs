//! Rus badges: the launcher's own advancement set, the same on every release.
//!
//! Vanilla progress cannot be compared across versions: 1.8.9 has 34
//! achievements, 26.4.1 has 127 advancements, and the two systems do not map
//! one to one. So the card does not show vanilla progress as a score. It
//! shows Rus badges, grouped in topics, and each badge says, per system,
//! which vanilla goals earn it. Where an era has no fitting goal the badge
//! simply is not offered there (it is not faked with something unrelated),
//! and a topic counts as complete when every badge one era offers is earned.
//!
//! Rules, enforced in [`Scanner::scan`]:
//!
//! * only single-player worlds in survival or hardcore with cheats off count,
//!   and a world that was ever seen otherwise is tainted for good;
//! * badges come one at a time, in each topic's order: a badge whose
//!   prerequisite badge is not yet earned waits, and in the advancement era
//!   its vanilla goals must have been reached no earlier than the
//!   prerequisite's;
//! * `/advancement grant` leaves its mark: four or more goals completed in
//!   the same second are refused, all of them;
//! * achievements earned without the prerequisite the game itself enforces,
//!   goals that vanish or change time between scans, and goals dated before a
//!   scan that did not have them are signs of an edited file: the world is
//!   tainted;
//! * the card activates once the [`REQUIRED`] topics are complete.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::advancements::{self, Def, Earn, System, WorldProgress};
use crate::error::Result;
use crate::journal::{Event, Journal};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    Overworld,
    Nether,
    End,
    Adventure,
    Husbandry,
    Veteran,
}

impl Topic {
    pub const ALL: [Topic; 6] =
        [Topic::Overworld, Topic::Nether, Topic::End, Topic::Adventure, Topic::Husbandry, Topic::Veteran];

    pub fn id(self) -> &'static str {
        match self {
            Topic::Overworld => "overworld",
            Topic::Nether => "nether",
            Topic::End => "end",
            Topic::Adventure => "adventure",
            Topic::Husbandry => "husbandry",
            Topic::Veteran => "veteran",
        }
    }

    pub fn title(self, persian: bool) -> &'static str {
        match (self, persian) {
            (Topic::Overworld, false) => "Overworld",
            (Topic::Overworld, true) => "دنیای رو",
            (Topic::Nether, false) => "Nether",
            (Topic::Nether, true) => "ندر",
            (Topic::End, false) => "The End",
            (Topic::End, true) => "اند",
            (Topic::Adventure, false) => "Adventure",
            (Topic::Adventure, true) => "ماجراجویی",
            (Topic::Husbandry, false) => "Husbandry",
            (Topic::Husbandry, true) => "دامپروری",
            (Topic::Veteran, false) => "Veteran",
            (Topic::Veteran, true) => "کهنه‌کار",
        }
    }

    /// The topic's colour on the card, the name tag and the TAB list, as
    /// `#rrggbb`. Picked from the launcher palette (theme.rs) so the card in
    /// the launcher and the tag in the game read as one design; the agent
    /// maps it to the nearest of the 16 chat colours before 1.16.
    pub fn color(self) -> &'static str {
        match self {
            Topic::Overworld => "#3fd68a",
            Topic::Nether => "#ff4655",
            Topic::End => "#b18cff",
            Topic::Adventure => "#f6b445",
            Topic::Husbandry => "#63a8ff",
            Topic::Veteran => "#b3b7c0",
        }
    }

    /// One glyph that reads at name-tag size in the game's font on every
    /// release (all inside the Basic Multilingual Plane the 1.8.9 unicode
    /// font covers).
    pub fn glyph(self) -> &'static str {
        match self {
            Topic::Overworld => "\u{2618}",
            Topic::Nether => "\u{2668}",
            Topic::End => "\u{2726}",
            Topic::Adventure => "\u{2694}",
            Topic::Husbandry => "\u{2740}",
            Topic::Veteran => "\u{2605}",
        }
    }

    pub fn from_id(id: &str) -> Option<Topic> {
        Topic::ALL.into_iter().find(|t| t.id() == id)
    }

    /// The badge for completing the whole topic.
    pub fn badge_id(self) -> String {
        format!("topic.{}", self.id())
    }
}

/// Topics whose completion activates the profile card.
pub const REQUIRED: [Topic; 3] = [Topic::Overworld, Topic::Nether, Topic::End];

/// What earns a badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// All of these advancements (1.12+) / all of these achievements
    /// (1.8.9–1.11.2). An empty side: not offered in that era.
    Vanilla { advancements: &'static [&'static str], achievements: &'static [&'static str] },
    /// Hours played in fair worlds, all worlds together.
    Hours(u64),
    /// In-game days (20 minutes each) played in one fair hardcore world.
    HardcoreDays(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Badge {
    pub id: &'static str,
    pub topic: Topic,
    pub title: &'static str,
    pub title_fa: &'static str,
    pub need: Need,
}

impl Badge {
    pub fn offered_in(&self, system: System) -> bool {
        match self.need {
            Need::Vanilla { advancements, achievements } => match system {
                System::Advancement => !advancements.is_empty(),
                System::Achievement => !achievements.is_empty(),
            },
            _ => true,
        }
    }

    pub fn goals(&self, system: System) -> &'static [&'static str] {
        match (self.need, system) {
            (Need::Vanilla { advancements, .. }, System::Advancement) => advancements,
            (Need::Vanilla { achievements, .. }, System::Achievement) => achievements,
            _ => &[],
        }
    }
}

const fn v(
    id: &'static str,
    topic: Topic,
    title: &'static str,
    title_fa: &'static str,
    advancements: &'static [&'static str],
    achievements: &'static [&'static str],
) -> Badge {
    Badge { id, topic, title, title_fa, need: Need::Vanilla { advancements, achievements } }
}

/// Every badge, each topic in the order its badges must be earned. All
/// advancement ids exist in every release 1.12–26.4.1 and all achievement
/// ids in every release 1.8.9–1.11.2 (a test checks against the catalogue).
pub const BADGES: &[Badge] = &[
    v(
        "overworld.stone",
        Topic::Overworld,
        "Stone Age",
        "عصر سنگ",
        &["minecraft:story/mine_stone", "minecraft:story/upgrade_tools"],
        &["achievement.buildPickaxe", "achievement.buildBetterPickaxe"],
    ),
    v(
        "overworld.iron",
        Topic::Overworld,
        "Ironworks",
        "آهنگری",
        &["minecraft:story/smelt_iron", "minecraft:story/iron_tools"],
        &["achievement.buildFurnace", "achievement.acquireIron"],
    ),
    v(
        "overworld.armor",
        Topic::Overworld,
        "Suited Up",
        "زره‌پوش",
        &["minecraft:story/obtain_armor", "minecraft:story/deflect_arrow"],
        &[],
    ),
    v(
        "overworld.diamond",
        Topic::Overworld,
        "Diamonds",
        "الماس",
        &["minecraft:story/mine_diamond", "minecraft:story/shiny_gear"],
        &["achievement.diamonds", "achievement.diamondsToYou"],
    ),
    v(
        "overworld.enchant",
        Topic::Overworld,
        "Enchanter",
        "افسونگر",
        &["minecraft:story/enchant_item"],
        &["achievement.enchantments", "achievement.bookcase"],
    ),
    v(
        "nether.portal",
        Topic::Nether,
        "Deeper",
        "عمیق‌تر",
        &["minecraft:story/form_obsidian", "minecraft:story/enter_the_nether"],
        &["achievement.portal"],
    ),
    v(
        "nether.ghast",
        Topic::Nether,
        "Return to Sender",
        "بازگشت به فرستنده",
        &["minecraft:nether/return_to_sender"],
        &["achievement.ghast"],
    ),
    v(
        "nether.fortress",
        Topic::Nether,
        "Into Fire",
        "به دل آتش",
        &["minecraft:nether/find_fortress", "minecraft:nether/obtain_blaze_rod"],
        &["achievement.blazeRod"],
    ),
    v("nether.brew", Topic::Nether, "Brewer", "معجون‌ساز", &["minecraft:nether/brew_potion"], &["achievement.potion"]),
    v(
        "nether.wither",
        Topic::Nether,
        "Wither Slayer",
        "شکارچی ویدر",
        &["minecraft:nether/summon_wither", "minecraft:nether/create_beacon"],
        &["achievement.spawnWither", "achievement.killWither"],
    ),
    v(
        "end.enter",
        Topic::End,
        "The End?",
        "پایان؟",
        &["minecraft:story/follow_ender_eye", "minecraft:story/enter_the_end"],
        &["achievement.theEnd"],
    ),
    v("end.dragon", Topic::End, "Free the End", "آزادی اند", &["minecraft:end/kill_dragon"], &["achievement.theEnd2"]),
    v(
        "end.city",
        Topic::End,
        "End City",
        "شهر اند",
        &["minecraft:end/enter_end_gateway", "minecraft:end/find_end_city"],
        &[],
    ),
    v("end.elytra", Topic::End, "Sky's the Limit", "آسمان حد ماست", &["minecraft:end/elytra"], &[]),
    v(
        "adventure.hunter",
        Topic::Adventure,
        "Monster Hunter",
        "شکارچی هیولا",
        &["minecraft:adventure/kill_a_mob"],
        &["achievement.buildSword", "achievement.killEnemy"],
    ),
    v(
        "adventure.archer",
        Topic::Adventure,
        "Sniper",
        "تک‌تیرانداز",
        &["minecraft:adventure/shoot_arrow", "minecraft:adventure/sniper_duel"],
        &["achievement.snipeSkeleton"],
    ),
    v("adventure.trader", Topic::Adventure, "What a Deal", "معامله‌گر", &["minecraft:adventure/trade"], &[]),
    v(
        "adventure.survivor",
        Topic::Adventure,
        "Postmortal",
        "پس از مرگ",
        &["minecraft:adventure/totem_of_undying"],
        &[],
    ),
    v(
        "adventure.explorer",
        Topic::Adventure,
        "Adventuring Time",
        "جهانگرد",
        &["minecraft:adventure/adventuring_time"],
        &["achievement.exploreAllBiomes"],
    ),
    v(
        "husbandry.farmer",
        Topic::Husbandry,
        "Farmer",
        "کشاورز",
        &["minecraft:husbandry/plant_seed"],
        &["achievement.buildHoe", "achievement.makeBread"],
    ),
    v(
        "husbandry.breeder",
        Topic::Husbandry,
        "Breeder",
        "دامدار",
        &["minecraft:husbandry/breed_an_animal"],
        &["achievement.killCow", "achievement.breedCow"],
    ),
    v("husbandry.tamer", Topic::Husbandry, "Best Friends", "دوست وفادار", &["minecraft:husbandry/tame_an_animal"], &[]),
    v(
        "husbandry.chef",
        Topic::Husbandry,
        "Chef",
        "آشپز",
        &["minecraft:husbandry/balanced_diet"],
        &["achievement.bakeCake", "achievement.cookFish"],
    ),
    Badge {
        id: "veteran.regular", topic: Topic::Veteran, title: "Regular", title_fa: "همیشگی", need: Need::Hours(10)
    },
    Badge {
        id: "veteran.veteran",
        topic: Topic::Veteran,
        title: "Veteran",
        title_fa: "کهنه‌کار",
        need: Need::Hours(50),
    },
    Badge {
        id: "veteran.hardcore",
        topic: Topic::Veteran,
        title: "Hardcore Survivor",
        title_fa: "بازمانده هاردکور",
        need: Need::HardcoreDays(10),
    },
];

/// The topic a badge id belongs to: `nether.brew` and `topic.nether` alike.
pub fn topic_of(id: &str) -> Option<Topic> {
    let head = id.strip_prefix("topic.").unwrap_or(id);
    Topic::from_id(head.split('.').next().unwrap_or(""))
}

/// Title of a badge or topic badge, in English or Persian.
pub fn title_of(id: &str, persian: bool) -> Option<String> {
    if let Some(topic) = id.strip_prefix("topic.").and_then(Topic::from_id) {
        return Some(topic.title(persian).to_string());
    }
    badge(id).map(|b| if persian { b.title_fa } else { b.title }.to_string())
}

pub fn badge(id: &str) -> Option<&'static Badge> {
    BADGES.iter().find(|b| b.id == id)
}

/// The badge before this one in its topic: it has to come first.
pub fn prerequisite(id: &str) -> Option<&'static Badge> {
    let at = BADGES.iter().position(|b| b.id == id)?;
    let topic = BADGES[at].topic;
    BADGES[..at].iter().rev().find(|b| b.topic == topic)
}

/// Same-second goals at or above this count are an `/advancement grant`.
pub const BULK: usize = 4;
/// Clock slack for comparing a criterion time with a file's mtime.
const SLACK_MS: i64 = 2_000;

/// A world to look at: where it is, which release it is played on, and a
/// stable key for it in the journal (instance id + folder).
pub struct WorldRef<'a> {
    pub key: String,
    pub dir: &'a Path,
    pub version: String,
    pub jar: Option<&'a Path>,
}

/// What one scan did, for the card screen and a toast.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub new_badges: Vec<String>,
    pub tainted: Vec<(String, String)>,
    pub rejected: Vec<(String, Vec<String>, String)>,
}

/// Reads worlds and keeps the journal.
pub struct Scanner<'j> {
    pub journal: &'j mut Journal,
    pub uuid: String,
}

impl Scanner<'_> {
    /// Scans worlds (after the game closed) and awards what they earned.
    pub fn scan(&mut self, worlds: &[WorldRef<'_>]) -> Result<ScanReport> {
        let mut report = ScanReport::default();
        for world in worlds {
            if !advancements::is_supported(&world.version) {
                continue;
            }
            let system = System::of(&world.version);
            let Ok(defs) = advancements::definitions(&world.version, world.jar) else { continue };
            let Ok(progress) = advancements::read_world(world.dir, &self.uuid, system, &defs) else { continue };
            self.scan_one(world, system, &defs, progress, &mut report)?;
        }
        self.award(&mut report)?;
        Ok(report)
    }

    fn scan_one(
        &mut self,
        world: &WorldRef<'_>,
        system: System,
        defs: &[Def],
        progress: WorldProgress,
        report: &mut ScanReport,
    ) -> Result<()> {
        if self.journal.tainted(&world.key).is_some() {
            return Ok(());
        }
        if let Some(reason) = progress.flags.reason() {
            self.taint(world, reason, report)?;
            return Ok(());
        }
        // achievements: the game enforces the parent, so a child without it
        // means the stats file was written by hand
        if system == System::Achievement {
            let have: BTreeSet<&str> = progress.earned.iter().map(|e| e.id.as_str()).collect();
            let orphan = defs
                .iter()
                .any(|d| have.contains(d.id.as_str()) && d.parent.as_deref().is_some_and(|p| !have.contains(p)));
            if orphan {
                self.taint(world, "an achievement without its prerequisite (edited stats file)", report)?;
                return Ok(());
            }
        }
        let previous = self.journal.last_scan(&world.key).cloned();
        if let Some(Event::Scan { earned: before, mtime: before_mtime, sha256, .. }) = &previous {
            if *sha256 == progress.source_sha256 {
                return Ok(());
            }
            let now: BTreeMap<&str, Option<i64>> = progress.earned.iter().map(|e| (e.id.as_str(), e.at)).collect();
            let changed = before.iter().any(|e| now.get(e.id.as_str()) != Some(&e.at));
            if changed {
                self.taint(world, "progress disappeared or changed time (edited or restored file)", report)?;
                return Ok(());
            }
            let old: BTreeSet<&str> = before.iter().map(|e| e.id.as_str()).collect();
            let backdated: Vec<String> = progress
                .earned
                .iter()
                .filter(|e| !old.contains(e.id.as_str()))
                .filter(|e| e.at.is_some_and(|at| at + SLACK_MS < *before_mtime))
                .map(|e| e.id.clone())
                .collect();
            if !backdated.is_empty() {
                self.taint(world, "goals dated before an earlier scan that did not have them", report)?;
                return Ok(());
            }
        }
        // same-second groups and the future: refused, the world stays
        let roots: BTreeSet<&str> = defs.iter().filter(|d| d.is_root()).map(|d| d.id.as_str()).collect();
        let mut seconds: BTreeMap<i64, Vec<&Earn>> = BTreeMap::new();
        for earn in progress.earned.iter().filter(|e| !roots.contains(e.id.as_str())) {
            if let Some(at) = earn.at {
                seconds.entry(at / 1000).or_default().push(earn);
            }
        }
        let mut refused: Vec<String> =
            seconds.values().filter(|group| group.len() >= BULK).flatten().map(|e| e.id.clone()).collect();
        let future = (crate::now() + 86_400) * 1000;
        refused.extend(progress.earned.iter().filter(|e| e.at.is_some_and(|at| at > future)).map(|e| e.id.clone()));
        refused.sort();
        refused.dedup();
        if !refused.is_empty() {
            let reason = "granted all at once (/advancement) or dated in the future".to_string();
            self.journal.append(Event::Reject {
                world: world.key.clone(),
                ids: refused.clone(),
                reason: reason.clone(),
            })?;
            report.rejected.push((world.key.clone(), refused, reason));
        }
        self.journal.append(Event::Scan {
            world: world.key.clone(),
            version: world.version.clone(),
            sha256: progress.source_sha256,
            mtime: progress.source_mtime,
            earned: progress.earned,
            play_ticks: progress.play_ticks,
            hardcore: progress.flags.hardcore,
        })?;
        Ok(())
    }

    fn taint(&mut self, world: &WorldRef<'_>, reason: &str, report: &mut ScanReport) -> Result<()> {
        self.journal.append(Event::Taint { world: world.key.clone(), reason: reason.into() })?;
        report.tainted.push((world.key.clone(), reason.into()));
        Ok(())
    }

    /// Awards every badge the journal now supports, one at a time, in order.
    fn award(&mut self, report: &mut ScanReport) -> Result<()> {
        loop {
            let facts = Facts::from(&*self.journal);
            let Some((badge, world, version)) = BADGES.iter().find_map(|b| {
                if facts.badges.contains(b.id) {
                    return None;
                }
                if let Some(pre) = prerequisite(b.id) {
                    if !facts.badges.contains(pre.id) {
                        return None;
                    }
                }
                facts.earns(b).map(|(world, version)| (b, world, version))
            }) else {
                break;
            };
            self.journal.append(Event::Badge { id: badge.id.into(), world, version })?;
            report.new_badges.push(badge.id.into());
        }
        // topic badges
        let facts = Facts::from(&*self.journal);
        for topic in Topic::ALL {
            let id = topic.badge_id();
            if !facts.badges.contains(id.as_str()) && topic_complete(topic, &facts.badges) {
                self.journal.append(Event::Badge { id: id.clone(), world: String::new(), version: String::new() })?;
                report.new_badges.push(id);
            }
        }
        Ok(())
    }
}

/// `true` when every badge one era offers in `topic` is earned.
pub fn topic_complete(topic: Topic, earned: &BTreeSet<String>) -> bool {
    [System::Achievement, System::Advancement].iter().any(|system| {
        let offered: Vec<&Badge> = BADGES.iter().filter(|b| b.topic == topic && b.offered_in(*system)).collect();
        !offered.is_empty() && offered.iter().all(|b| earned.contains(b.id))
    })
}

/// What the journal says, gathered once per decision.
struct Facts {
    badges: BTreeSet<String>,
    /// fair worlds' latest scans: key, version, accepted earns
    worlds: Vec<(String, String, Vec<Earn>, u64, bool)>,
    /// when each badge was awarded (journal order)
    order: Vec<String>,
}

impl Facts {
    fn from(journal: &Journal) -> Facts {
        let badges: BTreeSet<String> = journal.badges().into_iter().collect();
        let mut worlds = Vec::new();
        for event in journal.latest_scans() {
            if let Event::Scan { world, version, earned, play_ticks, hardcore, .. } = event {
                if journal.tainted(world).is_some() {
                    continue;
                }
                let refused = journal.rejected(world);
                let ok: Vec<Earn> = earned.iter().filter(|e| !refused.contains(&e.id)).cloned().collect();
                worlds.push((world.clone(), version.clone(), ok, *play_ticks, *hardcore));
            }
        }
        Facts { badges, worlds, order: journal.badges() }
    }

    /// The world that earns `badge`, if any, with its release.
    fn earns(&self, badge: &Badge) -> Option<(String, String)> {
        match badge.need {
            Need::Hours(hours) => {
                let ticks: u64 = self.worlds.iter().map(|w| w.3).sum();
                (ticks >= hours * 3600 * 20).then(|| (String::new(), String::new()))
            }
            Need::HardcoreDays(days) => {
                self.worlds.iter().find(|w| w.4 && w.3 >= days * 24_000).map(|w| (w.0.clone(), w.1.clone()))
            }
            Need::Vanilla { .. } => self.worlds.iter().find_map(|(key, version, earned, _, _)| {
                let system = System::of(version);
                let goals = badge.goals(system);
                if goals.is_empty() {
                    return None;
                }
                let times: Vec<Option<i64>> = goals
                    .iter()
                    .map(|g| earned.iter().find(|e| e.id == *g).map(|e| e.at))
                    .collect::<Option<Vec<_>>>()?;
                // advancement era: not earlier than the prerequisite's goals
                // in the same world
                if let (Some(pre), System::Advancement) = (prerequisite(badge.id), system) {
                    let latest = times.iter().flatten().max().copied();
                    let pre_latest = pre
                        .goals(system)
                        .iter()
                        .filter_map(|g| earned.iter().find(|e| e.id == *g).and_then(|e| e.at))
                        .max();
                    if let (Some(mine), Some(theirs)) = (latest, pre_latest) {
                        if mine + SLACK_MS < theirs {
                            return None;
                        }
                    }
                }
                Some((key.clone(), version.clone()))
            }),
        }
    }
}

/// The card's progress, for the editor and the activation bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub earned: Vec<String>,
    pub topics: Vec<TopicProgress>,
    pub active: bool,
    pub required_done: usize,
    pub required_total: usize,
    pub play_hours: u64,
    pub best_hardcore_days: u64,
    pub journal_ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopicProgress {
    pub topic: Topic,
    pub done: usize,
    /// Badges of the era closest to completion.
    pub total: usize,
    pub complete: bool,
    pub required: bool,
}

pub fn progress(journal: &Journal) -> Progress {
    let facts = Facts::from(journal);
    let topics: Vec<TopicProgress> = Topic::ALL
        .iter()
        .map(|&topic| {
            let best = [System::Achievement, System::Advancement]
                .iter()
                .map(|system| {
                    let offered: Vec<&Badge> =
                        BADGES.iter().filter(|b| b.topic == topic && b.offered_in(*system)).collect();
                    let done = offered.iter().filter(|b| facts.badges.contains(b.id)).count();
                    (done, offered.len())
                })
                .max_by(|a, b| (a.0 * b.1).cmp(&(b.0 * a.1)).then(a.0.cmp(&b.0)))
                .unwrap_or((0, 0));
            TopicProgress {
                topic,
                done: best.0,
                total: best.1,
                complete: facts.badges.contains(&topic.badge_id()),
                required: REQUIRED.contains(&topic),
            }
        })
        .collect();
    let required_done = topics.iter().filter(|t| t.required && t.complete).count();
    let ticks: u64 = facts.worlds.iter().map(|w| w.3).sum();
    Progress {
        earned: facts.order.clone(),
        active: required_done == REQUIRED.len(),
        required_done,
        required_total: REQUIRED.len(),
        play_hours: ticks / (3600 * 20),
        best_hardcore_days: facts.worlds.iter().filter(|w| w.4).map(|w| w.3 / 24_000).max().unwrap_or(0),
        journal_ok: journal.broken.is_none(),
        topics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advancements::Catalogue;
    use crate::identity::Identity;
    use crate::nbt::{self, Tag};

    #[test]
    fn every_goal_exists_in_every_release_of_its_era() {
        let catalogue = Catalogue::bundled();
        let adv: BTreeSet<String> = catalogue.everywhere(System::Advancement).into_iter().collect();
        let ach: BTreeSet<String> = catalogue.everywhere(System::Achievement).into_iter().collect();
        for badge in BADGES {
            for goal in badge.goals(System::Advancement) {
                assert!(adv.contains(*goal), "{} needs {goal}", badge.id);
            }
            for goal in badge.goals(System::Achievement) {
                assert!(ach.contains(*goal), "{} needs {goal}", badge.id);
            }
        }
        // every topic is earnable in both eras
        for topic in Topic::ALL {
            for system in [System::Achievement, System::Advancement] {
                assert!(BADGES.iter().any(|b| b.topic == topic && b.offered_in(system)), "{topic:?} {system:?}");
            }
        }
        assert_eq!(prerequisite("overworld.iron").unwrap().id, "overworld.stone");
        assert!(prerequisite("nether.portal").is_none());
    }

    struct World {
        dir: std::path::PathBuf,
    }

    const UUID: &str = "b50ad385-829d-3141-a216-7e7d7539ba7f";

    impl World {
        fn new(name: &str, cheats: bool) -> World {
            let dir = std::env::temp_dir().join(format!("rus-badges-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("advancements")).unwrap();
            std::fs::create_dir_all(dir.join("stats")).unwrap();
            let root = Tag::Compound(vec![(
                "Data".into(),
                Tag::Compound(vec![
                    ("allowCommands".into(), Tag::Byte(cheats as i8)),
                    ("GameType".into(), Tag::Int(0)),
                ]),
            )]);
            std::fs::write(dir.join("level.dat"), nbt::write(&root)).unwrap();
            World { dir }
        }
        fn advancements(&self, list: &[(&str, &str)]) {
            let map: serde_json::Map<String, serde_json::Value> = list
                .iter()
                .map(|(id, at)| ((*id).to_string(), serde_json::json!({"criteria": {"c": at}, "done": true})))
                .collect();
            std::fs::write(
                self.dir.join(format!("advancements/{UUID}.json")),
                serde_json::Value::Object(map).to_string(),
            )
            .unwrap();
        }
        fn stats(&self, text: &str) {
            std::fs::write(self.dir.join(format!("stats/{UUID}.json")), text).unwrap();
        }
        fn r(&self, version: &str) -> WorldRef<'_> {
            WorldRef { key: format!("i/{}", self.dir.display()), dir: &self.dir, version: version.into(), jar: None }
        }
    }

    fn journal(name: &str) -> Journal {
        let dir = std::env::temp_dir().join(format!("rus-badges-j-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Journal::open(&dir, Identity::from_seed([3; 32])).unwrap()
    }

    #[test]
    fn badges_come_in_order_and_cheats_do_not_count() {
        let mut j = journal("order");
        let w = World::new("order", false);
        // iron before stone in the file: the stone badge comes first anyway,
        // and iron only because its goals are not older than stone's
        w.advancements(&[
            ("minecraft:story/mine_stone", "2024-01-01 10:00:00 +0000"),
            ("minecraft:story/upgrade_tools", "2024-01-01 10:05:00 +0000"),
            ("minecraft:story/smelt_iron", "2024-01-01 10:20:00 +0000"),
            ("minecraft:story/iron_tools", "2024-01-01 10:30:00 +0000"),
        ]);
        let mut s = Scanner { journal: &mut j, uuid: UUID.into() };
        let report = s.scan(&[w.r("1.20.1")]).unwrap();
        assert_eq!(report.new_badges, ["overworld.stone", "overworld.iron"]);

        let cheat = World::new("cheat", true);
        cheat.advancements(&[("minecraft:story/mine_diamond", "2024-01-01 10:00:00 +0000")]);
        let report = s.scan(&[cheat.r("1.20.1")]).unwrap();
        assert_eq!(report.tainted.len(), 1);
        assert!(report.new_badges.is_empty());
        let p = progress(&j);
        assert!(!p.active);
        assert_eq!(p.topics[0].done, 2);
    }

    #[test]
    fn grants_and_backdating_are_refused() {
        let mut j = journal("grant");
        let w = World::new("grant", false);
        let same = "2024-02-02 12:00:00 +0000";
        w.advancements(&[
            ("minecraft:story/mine_stone", same),
            ("minecraft:story/upgrade_tools", same),
            ("minecraft:story/smelt_iron", same),
            ("minecraft:story/iron_tools", same),
        ]);
        let mut s = Scanner { journal: &mut j, uuid: UUID.into() };
        let report = s.scan(&[w.r("1.21.4")]).unwrap();
        assert_eq!(report.rejected.len(), 1);
        assert!(report.new_badges.is_empty());

        let late = World::new("late", false);
        late.advancements(&[("minecraft:story/mine_stone", "2024-01-01 10:00:00 +0000")]);
        s.scan(&[late.r("1.21.4")]).unwrap();
        // later someone adds an earn dated long before that scan
        late.advancements(&[
            ("minecraft:story/mine_stone", "2024-01-01 10:00:00 +0000"),
            ("minecraft:story/upgrade_tools", "2024-01-01 10:01:00 +0000"),
        ]);
        let report = s.scan(&[late.r("1.21.4")]).unwrap();
        assert_eq!(report.tainted.len(), 1);
    }

    #[test]
    fn old_achievements_need_their_parents() {
        let mut j = journal("ach");
        let w = World::new("ach", false);
        w.stats(r#"{"achievement.openInventory":1,"achievement.mineWood":1,"achievement.buildWorkBench":1,"achievement.buildPickaxe":1,"achievement.buildBetterPickaxe":1}"#);
        let mut s = Scanner { journal: &mut j, uuid: UUID.into() };
        assert_eq!(s.scan(&[w.r("1.8.9")]).unwrap().new_badges, ["overworld.stone"]);
        let bad = World::new("ach-bad", false);
        bad.stats(r#"{"achievement.diamonds":1}"#);
        assert_eq!(s.scan(&[bad.r("1.11.2")]).unwrap().tainted.len(), 1);
    }

    #[test]
    fn topic_needs_one_eras_whole_set() {
        let mut earned: BTreeSet<String> =
            ["nether.portal", "nether.ghast", "nether.fortress", "nether.brew"].iter().map(|s| s.to_string()).collect();
        assert!(!topic_complete(Topic::Nether, &earned));
        earned.insert("nether.wither".into());
        assert!(topic_complete(Topic::Nether, &earned));
        // the End in the achievement era is two badges
        let end: BTreeSet<String> = ["end.enter", "end.dragon"].iter().map(|s| s.to_string()).collect();
        assert!(topic_complete(Topic::End, &end));
    }
}
