//! The sample set ledger: what has been recorded, what must be recorded again, and how far each
//! block has come on its way into the organ definition. Making a sample set takes days or weeks
//! and several visits to the church; access to the organ is the scarce resource, so the ledger's
//! main job is to say exactly what the next visit has to record.
//!
//! A block is one rank (stop) over a range of notes, for example "Principal 8', notes 36 to
//! 67". It moves through six stages; [`check_move`] is the one workflow rule, used by the
//! command bus and by the board in the window alike, so neither can move a block where the other
//! would refuse it.
//!
//! The ledger is one JSON file. Take files are named relative to the ledger's folder when they
//! are inside it.

use crate::{CaptureError, CapturePlan};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where a block stands, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// In the plan, nothing recorded yet.
    Planned,
    /// At least one take on disk that nobody has rejected.
    Recorded,
    /// Every take was rejected (a car, the blower, a key off): record again on the next visit.
    /// Only verdicts put a block here, so it never has a usable take.
    NeedsRetake,
    /// Trimmed, looped, release cut.
    Edited,
    /// Listened to in context and accepted.
    Reviewed,
    /// Wired into the organ definition.
    InOdf,
}

impl Stage {
    pub const ALL: [Stage; 6] = [
        Stage::Planned,
        Stage::Recorded,
        Stage::NeedsRetake,
        Stage::Edited,
        Stage::Reviewed,
        Stage::InOdf,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Stage::Planned => "planned",
            Stage::Recorded => "recorded",
            Stage::NeedsRetake => "needs_retake",
            Stage::Edited => "edited",
            Stage::Reviewed => "reviewed",
            Stage::InOdf => "in_odf",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Stage::Planned => "Planned",
            Stage::Recorded => "Recorded",
            Stage::NeedsRetake => "Needs retake",
            Stage::Edited => "Edited",
            Stage::Reviewed => "Reviewed",
            Stage::InOdf => "In the ODF",
        }
    }

    pub fn parse(s: &str) -> Option<Stage> {
        Stage::ALL.into_iter().find(|st| st.id() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Ok,
    Retake,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Take {
    /// The WAV file, relative to the ledger's folder when it lies inside it.
    pub file: String,
    /// None until someone has listened to it.
    #[serde(default)]
    pub verdict: Option<Verdict>,
    /// Why it must be recorded again (a car, the blower, a key off).
    #[serde(default)]
    pub reason: String,
}

impl Take {
    pub fn usable(&self) -> bool {
        self.verdict != Some(Verdict::Retake)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: u32,
    /// The stop as written on the console, e.g. "Principal 8'".
    pub rank: String,
    /// Manual or pedal, e.g. "Hauptwerk". May be empty.
    #[serde(default)]
    pub division: String,
    pub first_note: u8,
    pub last_note: u8,
    pub stage: Stage,
    #[serde(default)]
    pub takes: Vec<Take>,
}

impl Block {
    pub fn usable_takes(&self) -> usize {
        self.takes.iter().filter(|t| t.usable()).count()
    }

    /// The latest reason a take was rejected, if any.
    pub fn retake_reason(&self) -> Option<&str> {
        self.takes
            .iter()
            .rev()
            .find(|t| t.verdict == Some(Verdict::Retake) && !t.reason.is_empty())
            .map(|t| t.reason.as_str())
    }

    fn overlaps(&self, rank: &str, division: &str, first: u8, last: u8) -> bool {
        self.rank.eq_ignore_ascii_case(rank)
            && self.division.eq_ignore_ascii_case(division)
            && first <= self.last_note
            && self.first_note <= last
    }
}

/// May `block` go to stage `to`? `Err(reason)` says why not, in words for the person.
/// Going back is allowed (to re-edit, to review again), except back to Planned once something
/// is recorded; going forward needs the earlier stage done.
pub fn check_move(block: &Block, to: Stage) -> Result<(), String> {
    if block.stage == to {
        return Ok(());
    }
    let usable = block.usable_takes();
    match to {
        Stage::Planned if !block.takes.is_empty() => Err(format!(
            "{} has {} take(s); mark them for a retake instead",
            block.rank,
            block.takes.len()
        )),
        Stage::Planned => Ok(()),
        Stage::Recorded | Stage::Edited if usable == 0 => Err(if block.takes.is_empty() {
            "nothing recorded yet: log a take first".into()
        } else {
            "every take is marked for a retake: record it again first".into()
        }),
        Stage::Recorded => Ok(()),
        Stage::NeedsRetake if block.takes.is_empty() => {
            Err("nothing recorded yet: it is still in the plan".into())
        }
        Stage::NeedsRetake if usable > 0 => Err(format!(
            "{usable} take(s) are still usable: mark the bad take(s) for a retake instead"
        )),
        Stage::NeedsRetake => Ok(()),
        Stage::Edited if block.stage == Stage::Planned || block.stage == Stage::NeedsRetake => {
            Err("record a usable take first".into())
        }
        Stage::Edited => Ok(()),
        Stage::Reviewed if block.stage < Stage::Edited || block.stage == Stage::NeedsRetake => {
            Err("edit it first (trim, loop, release)".into())
        }
        Stage::Reviewed => Ok(()),
        Stage::InOdf if block.stage != Stage::Reviewed => {
            Err("review it first: only reviewed blocks go into the ODF".into())
        }
        Stage::InOdf => Ok(()),
    }
}

/// What the next visit has to record: one capture plan per block that is planned or needs a
/// retake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Todo {
    pub block: u32,
    pub rank: String,
    pub division: String,
    pub stage: Stage,
    pub reason: String,
    pub plan: CapturePlan,
}

pub const LEDGER_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    pub version: u32,
    /// The organ being sampled, e.g. "St. Michael, Vienna".
    pub organ: String,
    pub next_id: u32,
    pub blocks: Vec<Block>,
}

fn err(msg: impl Into<String>) -> CaptureError {
    CaptureError::Ledger(msg.into())
}

impl Ledger {
    pub fn new(organ: &str) -> Self {
        Self {
            version: LEDGER_VERSION,
            organ: organ.trim().to_string(),
            next_id: 1,
            blocks: Vec::new(),
        }
    }

    /// Start a new ledger file. An existing file is never overwritten.
    pub fn create(path: &Path, organ: &str) -> Result<Self, CaptureError> {
        if path.exists() {
            return Err(err(format!(
                "{} already exists; open it instead",
                path.display()
            )));
        }
        let ledger = Self::new(organ);
        ledger.save(path)?;
        Ok(ledger)
    }

    pub fn load(path: &Path) -> Result<Self, CaptureError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| err(format!("cannot read {}: {e}", path.display())))?;
        let ledger: Ledger = serde_json::from_str(&text).map_err(|e| {
            err(format!(
                "{} is not a sample set ledger: {e}",
                path.display()
            ))
        })?;
        if ledger.version > LEDGER_VERSION {
            return Err(err(format!(
                "{} was written by a newer OrganCraft (ledger version {})",
                path.display(),
                ledger.version
            )));
        }
        Ok(ledger)
    }

    /// Write through a temporary file and a rename, so a crash never leaves half a ledger.
    pub fn save(&self, path: &Path) -> Result<(), CaptureError> {
        let text = serde_json::to_string_pretty(self).map_err(|e| err(e.to_string()))?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, text + "\n")
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| err(format!("cannot write {}: {e}", path.display())))
    }

    pub fn block(&self, id: u32) -> Result<&Block, CaptureError> {
        self.blocks
            .iter()
            .find(|b| b.id == id)
            .ok_or_else(|| err(format!("block {id} does not exist")))
    }

    fn block_mut(&mut self, id: u32) -> Result<&mut Block, CaptureError> {
        self.blocks
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or_else(|| err(format!("block {id} does not exist")))
    }

    /// Plan a rank over a note range. Refuses a range that overlaps another block of the same
    /// rank and division.
    pub fn add_block(
        &mut self,
        rank: &str,
        division: &str,
        first_note: u8,
        last_note: u8,
    ) -> Result<u32, CaptureError> {
        let rank = rank.trim();
        let division = division.trim();
        if rank.is_empty() {
            return Err(err("the rank needs a name, e.g. Principal 8'"));
        }
        if first_note > last_note || last_note > 127 {
            return Err(err("first_note must not exceed last_note (0 to 127)"));
        }
        if let Some(b) = self
            .blocks
            .iter()
            .find(|b| b.overlaps(rank, division, first_note, last_note))
        {
            return Err(err(format!(
                "notes {first_note} to {last_note} overlap block {} ({}, notes {} to {})",
                b.id, b.rank, b.first_note, b.last_note
            )));
        }
        let id = self.next_id;
        self.next_id += 1;
        self.blocks.push(Block {
            id,
            rank: rank.to_string(),
            division: division.to_string(),
            first_note,
            last_note,
            stage: Stage::Planned,
            takes: Vec::new(),
        });
        Ok(id)
    }

    /// Forget a block that has nothing recorded (a planning mistake).
    pub fn remove_block(&mut self, id: u32) -> Result<(), CaptureError> {
        let b = self.block(id)?;
        if !b.takes.is_empty() {
            return Err(err(format!(
                "block {id} has {} take(s); the ledger keeps recorded work",
                b.takes.len()
            )));
        }
        self.blocks.retain(|b| b.id != id);
        Ok(())
    }

    /// Record that a take was written. A new take sends the block back to Recorded: whatever was
    /// edited before was edited from an older take.
    pub fn log_take(&mut self, id: u32, file: &str) -> Result<usize, CaptureError> {
        let file = file.trim();
        if file.is_empty() {
            return Err(err("the take needs its file name"));
        }
        let b = self.block_mut(id)?;
        if b.takes.iter().any(|t| same_file(&t.file, file)) {
            return Err(err(format!("{file} is already logged for block {id}")));
        }
        b.takes.push(Take {
            file: file.to_string(),
            verdict: None,
            reason: String::new(),
        });
        b.stage = Stage::Recorded;
        Ok(b.takes.len() - 1)
    }

    /// Judge one take. When no usable take is left the block needs a retake; an accepted take
    /// brings a block that needed one back to Recorded.
    pub fn judge(
        &mut self,
        id: u32,
        take: usize,
        verdict: Verdict,
        reason: &str,
    ) -> Result<Stage, CaptureError> {
        let b = self.block_mut(id)?;
        let count = b.takes.len();
        let t = b.takes.get_mut(take).ok_or_else(|| {
            err(format!(
                "take {take} does not exist; block {id} has {count}"
            ))
        })?;
        t.verdict = Some(verdict);
        t.reason = match verdict {
            Verdict::Retake => reason.trim().to_string(),
            Verdict::Ok => String::new(),
        };
        if b.usable_takes() == 0 {
            b.stage = Stage::NeedsRetake;
        } else if b.stage == Stage::NeedsRetake {
            b.stage = Stage::Recorded;
        }
        Ok(b.stage)
    }

    /// Move a block to a stage, if [`check_move`] allows it.
    pub fn move_to(&mut self, id: u32, to: Stage) -> Result<(), CaptureError> {
        let b = self.block_mut(id)?;
        check_move(b, to).map_err(err)?;
        b.stage = to;
        Ok(())
    }

    /// Blocks per stage, in stage order.
    pub fn counts(&self) -> Vec<(Stage, usize)> {
        Stage::ALL
            .into_iter()
            .map(|s| (s, self.blocks.iter().filter(|b| b.stage == s).count()))
            .collect()
    }

    /// The next visit's work: retakes first (they block everything after them), then planned
    /// blocks, each as a capture plan with the given timing.
    pub fn todo(&self, hold_ms: u64, tail_ms: u64, takes: u8) -> Result<Vec<Todo>, CaptureError> {
        let mut out = Vec::new();
        for stage in [Stage::NeedsRetake, Stage::Planned] {
            for b in self.blocks.iter().filter(|b| b.stage == stage) {
                let plan = CapturePlan {
                    first_note: b.first_note,
                    last_note: b.last_note,
                    hold_ms,
                    tail_ms,
                    takes,
                };
                plan.validate()?;
                out.push(Todo {
                    block: b.id,
                    rank: b.rank.clone(),
                    division: b.division.clone(),
                    stage,
                    reason: b.retake_reason().unwrap_or_default().to_string(),
                    plan,
                });
            }
        }
        Ok(out)
    }

    /// Takes whose file is gone, as (block id, file). `base` is the ledger's folder.
    pub fn missing_files(&self, base: &Path) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        for b in &self.blocks {
            for t in &b.takes {
                let p = Path::new(&t.file);
                let p = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    base.join(p)
                };
                if !p.is_file() {
                    out.push((b.id, t.file.clone()));
                }
            }
        }
        out
    }
}

/// File names compare the way the file system does: on Windows without regard to case, and `\`
/// and `/` are the same separator everywhere in the ledger.
fn same_part(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

fn same_file(a: &str, b: &str) -> bool {
    same_part(&a.replace('\\', "/"), &b.replace('\\', "/"))
}

/// How a take file is written into the ledger: relative to the ledger's folder when it lies
/// inside it (so the whole folder can move), absolute otherwise. Separators are written as `/`.
pub fn take_name(ledger_path: &Path, take: &Path) -> String {
    let base: Vec<String> = ledger_path
        .parent()
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let parts: Vec<String> = take
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let inside = !base.is_empty()
        && parts.len() > base.len()
        && base.iter().zip(&parts).all(|(a, b)| same_part(a, b));
    if inside {
        parts[base.len()..].join("/")
    } else {
        take.to_string_lossy().replace('\\', "/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger() -> Ledger {
        let mut l = Ledger::new("Test church");
        l.add_block("Principal 8'", "Hauptwerk", 36, 67).unwrap();
        l.add_block("Gedackt 8'", "Positiv", 36, 59).unwrap();
        l
    }

    #[test]
    fn blocks_get_ids_and_overlaps_are_refused() {
        let mut l = ledger();
        assert_eq!(l.blocks.iter().map(|b| b.id).collect::<Vec<_>>(), [1, 2]);
        let e = l
            .add_block("principal 8'", "hauptwerk", 60, 72)
            .unwrap_err();
        assert!(e.to_string().contains("overlap block 1"), "{e}");
        // Same rank on another division, or the rest of the compass, is fine.
        assert_eq!(l.add_block("Principal 8'", "Positiv", 36, 67).unwrap(), 3);
        assert_eq!(l.add_block("Principal 8'", "Hauptwerk", 68, 91).unwrap(), 4);
        assert!(l.add_block(" ", "", 36, 40).is_err());
        assert!(l.add_block("Flute 4'", "", 50, 40).is_err());
        l.remove_block(4).unwrap();
        assert!(l.block(4).is_err());
    }

    #[test]
    fn takes_and_verdicts_drive_the_stage() {
        let mut l = ledger();
        assert_eq!(l.log_take(1, "takes/p8_a.wav").unwrap(), 0);
        assert_eq!(l.block(1).unwrap().stage, Stage::Recorded);
        assert!(l.log_take(1, "takes/p8_a.wav").is_err());
        assert_eq!(
            l.judge(1, 0, Verdict::Retake, "tram at note 48").unwrap(),
            Stage::NeedsRetake
        );
        assert_eq!(l.block(1).unwrap().retake_reason(), Some("tram at note 48"));
        assert!(l.remove_block(1).is_err());
        l.log_take(1, "takes/p8_b.wav").unwrap();
        assert_eq!(l.block(1).unwrap().stage, Stage::Recorded);
        l.move_to(1, Stage::Edited).unwrap();
        l.move_to(1, Stage::Reviewed).unwrap();
        // A new take after editing sends it back: the edit was made from an older take.
        l.log_take(1, "takes/p8_c.wav").unwrap();
        assert_eq!(l.block(1).unwrap().stage, Stage::Recorded);
        assert!(l.judge(1, 9, Verdict::Ok, "").is_err());
        // Accepting a rejected take brings a block back from Needs retake.
        l.judge(1, 1, Verdict::Retake, "blower").unwrap();
        l.judge(1, 2, Verdict::Retake, "").unwrap();
        assert_eq!(l.block(1).unwrap().stage, Stage::NeedsRetake);
        assert_eq!(l.judge(1, 2, Verdict::Ok, "").unwrap(), Stage::Recorded);
    }

    #[test]
    fn the_workflow_rule_refuses_skips_with_a_reason() {
        let mut l = ledger();
        let b = l.block(2).unwrap().clone();
        assert!(check_move(&b, Stage::Recorded)
            .unwrap_err()
            .contains("log a take"));
        assert!(check_move(&b, Stage::NeedsRetake).is_err());
        assert!(check_move(&b, Stage::Reviewed).is_err());
        assert!(check_move(&b, Stage::InOdf).is_err());
        l.log_take(2, "g8.wav").unwrap();
        assert!(l.move_to(2, Stage::Planned).is_err());
        assert!(l.move_to(2, Stage::Reviewed).is_err());
        assert!(l.move_to(2, Stage::InOdf).is_err());
        l.move_to(2, Stage::Edited).unwrap();
        assert!(l.move_to(2, Stage::InOdf).is_err());
        l.move_to(2, Stage::Reviewed).unwrap();
        l.move_to(2, Stage::InOdf).unwrap();
        // Back is allowed (found a click while listening in context).
        l.move_to(2, Stage::Edited).unwrap();
        // Needs retake comes from verdicts, never from a move while a take is usable.
        let e = l.move_to(2, Stage::NeedsRetake).unwrap_err();
        assert!(e.to_string().contains("still usable"), "{e}");
        l.judge(2, 0, Verdict::Retake, "click on 44").unwrap();
        assert_eq!(l.block(2).unwrap().stage, Stage::NeedsRetake);
        assert!(l.move_to(2, Stage::Edited).is_err());
        assert!(l.move_to(2, Stage::Reviewed).is_err());
        assert_eq!(
            l.counts(),
            vec![
                (Stage::Planned, 1),
                (Stage::Recorded, 0),
                (Stage::NeedsRetake, 1),
                (Stage::Edited, 0),
                (Stage::Reviewed, 0),
                (Stage::InOdf, 0),
            ]
        );
    }

    #[test]
    fn the_todo_list_puts_retakes_first_as_capture_plans() {
        let mut l = ledger();
        l.log_take(2, "g8.wav").unwrap();
        l.judge(2, 0, Verdict::Retake, "cipher on 50").unwrap();
        let todo = l.todo(6_000, 8_000, 1).unwrap();
        assert_eq!(todo.len(), 2);
        assert_eq!((todo[0].block, todo[0].stage), (2, Stage::NeedsRetake));
        assert_eq!(todo[0].reason, "cipher on 50");
        assert_eq!((todo[0].plan.first_note, todo[0].plan.last_note), (36, 59));
        assert_eq!((todo[1].block, todo[1].stage), (1, Stage::Planned));
        assert!(l.todo(0, 8_000, 1).is_err());
    }

    #[test]
    fn the_file_round_trips_and_is_never_overwritten_by_create() {
        let dir = std::env::temp_dir().join(format!("oc_ledger_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("takes")).unwrap();
        let path = dir.join("set.json");
        let _ = std::fs::remove_file(&path);
        let mut l = Ledger::create(&path, "Test church").unwrap();
        assert!(Ledger::create(&path, "Other").is_err());
        l.add_block("Principal 8'", "", 36, 67).unwrap();
        let take = dir.join("takes").join("p8.wav");
        std::fs::write(&take, b"RIFF").unwrap();
        let name = take_name(&path, &take);
        assert_eq!(name, "takes/p8.wav");
        l.log_take(1, &name).unwrap();
        l.log_take(1, "takes/gone.wav").unwrap();
        l.save(&path).unwrap();
        let back = Ledger::load(&path).unwrap();
        assert_eq!(back, l);
        assert_eq!(
            back.missing_files(&dir),
            vec![(1, "takes/gone.wav".to_string())]
        );
        assert_eq!(
            take_name(&path, Path::new("/elsewhere/x.wav")),
            "/elsewhere/x.wav"
        );
        if cfg!(windows) {
            // Windows folder names ignore case: still inside the ledger's folder.
            let upper = PathBuf::from(take.to_string_lossy().to_uppercase());
            assert_eq!(take_name(&path, &upper), "TAKES/P8.WAV");
            assert!(l.log_take(1, "TAKES/P8.WAV").is_err());
        }
        // The same file twice is refused even when spelled with the other separator.
        assert!(l.log_take(1, "takes\\p8.wav").is_err());
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Ledger::load(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_ids_round_trip() {
        for s in Stage::ALL {
            assert_eq!(Stage::parse(s.id()), Some(s));
            assert_eq!(
                serde_json::to_value(s).unwrap(),
                serde_json::Value::String(s.id().into())
            );
        }
        assert_eq!(Stage::parse("done"), None);
    }
}
