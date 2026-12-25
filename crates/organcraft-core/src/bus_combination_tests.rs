//! Combinations from the organ definition: the real parser, the real engine (headless, no
//! audio device) and the session's real bank code, in a temp folder.

use super::*;
use crate::combinations::{CombinationBank, Registration};
use crate::engine::Console;

const ORGAN: &str = "Combo Test";

/// Pedal with one stop, a manual with three; `Stop103` is drawn by `Switch002`, `Switch001`
/// is a free switch. General 1 draws the pedal stop, `Stop103`, the coupler and the free
/// switch; general 2 draws `Stop101`, takes the pedal stop off and lists nothing else; general
/// 3 is a placeholder with everything off. The manual's divisional draws `Stop102` and the
/// tremulant and takes `Stop101` off.
const ODF: &str = "[Organ]\nChurchName=Combo Test\nNumberOfManuals=1\nHasPedals=Y\n\
NumberOfTremulants=1\nNumberOfSwitches=2\nNumberOfGenerals=3\nDivisionalsStoreTremulants=Y\n\
[Manual000]\nName=Pedal\nNumberOfLogicalKeys=2\nFirstAccessibleKeyMIDINoteNumber=36\n\
NumberOfStops=1\nStop001=001\nNumberOfCouplers=1\nCoupler001=001\n\
[Manual001]\nName=Man\nNumberOfLogicalKeys=2\nFirstAccessibleKeyMIDINoteNumber=36\n\
NumberOfStops=3\nStop001=101\nStop002=102\nStop003=103\nNumberOfTremulants=1\n\
Tremulant001=001\nNumberOfDivisionals=1\nDivisional001=001\n\
[Stop001]\nNumberOfLogicalPipes=1\nPipe001=DUMMY\n\
[Stop101]\nNumberOfLogicalPipes=1\nPipe001=DUMMY\n\
[Stop102]\nNumberOfLogicalPipes=1\nPipe001=DUMMY\n\
[Stop103]\nNumberOfLogicalPipes=1\nPipe001=DUMMY\nFunction=And\nSwitchCount=1\nSwitch001=002\n\
[Switch001]\nName=Free\n[Switch002]\nName=Drawknob\n[Tremulant001]\nName=Trem\n\
[Coupler001]\nName=Man/Ped\nDestinationManual=001\n\
[General001]\nName=Full\nNumberOfStops=2\nStopManual001=000 \nStopNumber001=001\n\
StopManual002=001\nStopNumber002=003\nNumberOfCouplers=1\nCouplerManual001=000\n\
CouplerNumber001=001\nNumberOfSwitches=1\nSwitchNumber001=001\n\
[General002]\nName=Quiet\nNumberOfStops=2\nStopManual001=001\nStopNumber001=001\n\
StopManual002=000\nStopNumber002=-001\n\
[General003]\nName=Blank\nNumberOfStops=2\nStopManual001=000\nStopNumber001=-001\n\
StopManual002=001\nStopNumber002=-001\n\
[Divisional001]\nName=D one\nNumberOfStops=2\nStop001=002\nStop002=-001\n\
NumberOfTremulants=1\nTremulant001=001\n";

/// An empty temp folder with the organ in it, and a console that has loaded it.
fn loaded(tag: &str, odf: &str) -> (PathBuf, Console, crate::engine::Renderer) {
    let dir =
        std::env::temp_dir().join(format!("organcraft-odfcombo-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("combo.organ");
    std::fs::write(&path, odf).unwrap();
    let (console, renderer) = Console::headless(48_000);
    console.load(&path).unwrap();
    (dir, console, renderer)
}

fn session(dir: &Path, console: &Console) -> Session {
    let mut s = Session::new().with_combinations_dir(dir.to_path_buf());
    let problems = s.load_combinations(ORGAN, console.odf_bank());
    assert!(problems.is_empty(), "{problems:?}");
    s
}

fn on_disk(dir: &Path) -> CombinationBank {
    CombinationBank::load_or_new(&CombinationBank::path_in(dir, ORGAN), ORGAN)
}

fn drawn(console: &Console) -> Vec<bool> {
    console.stops().into_iter().map(|s| s.2).collect()
}

fn free_switch(console: &Console) -> bool {
    let reg = console.registration();
    reg.switches
        .is_some_and(|l| l.iter().any(|g| g == "Switch001"))
}

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn a_new_bank_is_seeded_from_the_definition_and_later_edits_win() {
    let (dir, console, _r) = loaded("seed", ODF);
    let s = session(&dir, &console);
    let bank = on_disk(&dir);
    assert_eq!(
        bank.recall_general(0).unwrap().stops,
        ["Stop001", "Stop103"]
    );
    assert_eq!(bank.recall_general(1).unwrap().stops, ["Stop101"]);
    assert_eq!(bank.recall_divisional(1, 0).unwrap().stops, ["Stop102"]);
    assert_eq!(bank.recall_general(2), None);
    assert_eq!(s.odf_general_names()[&0], "Full");

    let mut edited = bank;
    let mine = Registration {
        stops: vec!["Stop102".into()],
        ..Registration::default()
    };
    edited.store_general(0, mine.clone()).unwrap();
    let path = CombinationBank::path_in(&dir, ORGAN);
    edited.save(&path).unwrap();
    let before = std::fs::read(&path).unwrap();

    let s = session(&dir, &console);
    assert_eq!(on_disk(&dir).recall_general(0), Some(&mine));
    assert_eq!(std::fs::read(&path).unwrap(), before, "not rewritten");
    let names = s.odf_general_names();
    assert!(!names.contains_key(&0), "the person's own, no ODF name");
    assert_eq!(names[&1], "Quiet");
}

#[test]
fn load_odf_replaces_the_bank_after_a_backup_and_keeps_the_stepper() {
    let (dir, console, _r) = loaded("replace", ODF);
    let mut s = session(&dir, &console);
    let path = CombinationBank::path_in(&dir, ORGAN);
    let mut edited = on_disk(&dir);
    edited.store_general(0, Registration::default()).unwrap();
    edited.store_general(20, Registration::default()).unwrap();
    edited.store_stepper(None, Registration::default());
    edited.save(&path).unwrap();
    let mut s2 = session(&dir, &console);
    let before = std::fs::read(&path).unwrap();

    let out = s2.execute("combo.load_odf", &json!({})).unwrap();
    let backup = PathBuf::from(out["backup"].as_str().unwrap());
    assert!(backup
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("combo_test.json.bak-"));
    assert_eq!(std::fs::read(&backup).unwrap(), before);
    let bank = on_disk(&dir);
    assert_eq!(
        bank.recall_general(0).unwrap().stops,
        ["Stop001", "Stop103"]
    );
    assert_eq!(bank.recall_general(20), None, "generals are replaced");
    assert_eq!(bank.stepper.len(), 1);

    // A second time in the same second must not overwrite the first backup.
    s.execute("combo.load_odf", &json!({})).unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), before);
    assert_eq!(
        files(&dir).iter().filter(|f| f.contains(".bak-")).count(),
        2
    );
}

#[test]
fn an_unreadable_bank_is_left_alone_until_load_odf_backs_it_up() {
    let (dir, console, _r) = loaded("corrupt", ODF);
    let path = CombinationBank::path_in(&dir, ORGAN);
    std::fs::write(&path, "not json").unwrap();
    let mut s = session(&dir, &console);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
    let out = s.execute("combo.load_odf", &json!({})).unwrap();
    assert_eq!(
        std::fs::read_to_string(out["backup"].as_str().unwrap()).unwrap(),
        "not json"
    );
    assert!(on_disk(&dir).recall_general(0).is_some());
}

#[test]
fn an_organ_without_combinations_gets_no_bank_file_and_load_odf_refuses() {
    let odf = ODF
        .replace("NumberOfGenerals=3", "NumberOfGenerals=0")
        .replace("NumberOfDivisionals=1", "NumberOfDivisionals=0");
    let (dir, console, _r) = loaded("none", &odf);
    let mut s = session(&dir, &console);
    assert!(!s.has_odf_combinations());
    let e = s.execute("combo.load_odf", &json!({})).unwrap_err();
    assert!(e.to_string().contains("no generals"), "{e}");
    assert_eq!(files(&dir), ["combo.organ"]);
}

#[test]
fn a_placeholder_that_turns_nothing_on_takes_no_piston() {
    let (dir, console, _r) = loaded("placeholder", ODF);
    let mut s = session(&dir, &console);
    assert_eq!(on_disk(&dir).recall_general(2), None);
    assert!(!s.odf_general_names().contains_key(&2));
    let listed = s.execute("combo.odf_list", &json!({})).unwrap();
    assert_eq!(listed["generals"][2]["name"], "Blank");
    assert_eq!(listed["generals"][2]["empty"], true);
    assert_eq!(listed["generals"][0]["empty"], false);

    let mut mine = on_disk(&dir);
    mine.store_general(2, Registration::default()).unwrap();
    mine.save(&CombinationBank::path_in(&dir, ORGAN)).unwrap();
    let mut s = session(&dir, &console);
    let out = s.execute("combo.load_odf", &json!({})).unwrap();
    assert_eq!(out["generals"], 2);
    assert_eq!(on_disk(&dir).recall_general(2), None);
}

#[test]
fn an_organ_with_only_placeholders_has_no_combinations_of_its_own() {
    // Everything the generals and the divisional list is turned off.
    let at = ODF.find("[General001]").unwrap();
    let (head, tail) = ODF.split_at(at);
    let off: String = tail
        .lines()
        .map(|line| match line.split_once('=') {
            Some((k, v))
                if !k.starts_with("NumberOf")
                    && !k.contains("Manual")
                    && k != "Name"
                    && !v.starts_with('-') =>
            {
                format!("{k}=-{v}\n")
            }
            _ => format!("{line}\n"),
        })
        .collect();
    let (dir, console, _r) = loaded("allblank", &format!("{head}{off}"));
    let mut s = session(&dir, &console);
    assert!(!s.has_odf_combinations());
    assert!(s.execute("combo.load_odf", &json!({})).is_err());
    assert_eq!(files(&dir), ["combo.organ"]);
}

#[test]
fn odf_list_names_the_combinations() {
    let (dir, console, _r) = loaded("list", ODF);
    let mut s = session(&dir, &console);
    let out = s.execute("combo.odf_list", &json!({})).unwrap();
    assert_eq!(out["generals"][0]["name"], "Full");
    assert_eq!(out["generals"][1]["name"], "Quiet");
    assert_eq!(out["divisionals"][0]["name"], "D one");
    assert_eq!(out["divisionals"][0]["manual"], 1);
}

#[test]
fn a_general_sets_what_it_lists_and_leaves_the_rest() {
    let (_dir, console, _r) = loaded("general", ODF);
    let odf = console.odf_bank();
    console.set_stop(2, true);
    console.set_tremulant(0, true);
    console.apply_registration(&odf.generals[0].registration);
    // Pedal stop and the switch-drawn stop on; `Stop102`, drawn and not listed, stays.
    assert_eq!(drawn(&console), [true, false, true, true]);
    assert!(console.couplers()[0].1);
    assert!(console.tremulants()[0].1, "not listed: stays");
    assert!(free_switch(&console));

    // One stop on, one off; a third, drawn and unlisted, stays drawn.
    console.apply_registration(&odf.generals[1].registration);
    assert_eq!(drawn(&console), [false, true, true, true]);
    assert!(console.couplers()[0].1);
    assert!(free_switch(&console));
}

#[test]
fn a_listed_off_switch_goes_off_and_a_drawknob_switch_is_its_stop() {
    let odf = ODF
        .replace("SwitchNumber001=001", "SwitchNumber001=-001")
        .replace("StopNumber002=003", "StopNumber002=-003");
    let (_dir, console, _r) = loaded("switches", &odf);
    console.set_switch(0, true);
    console.set_stop(3, true);
    console.apply_registration(&console.odf_bank().generals[0].registration);
    assert!(!free_switch(&console));
    assert_eq!(drawn(&console), [true, false, false, false]);

    // Listing only the drawknob switch draws its stop.
    let knob = Registration {
        switches: Some(vec!["Switch002".into()]),
        governs: vec!["Switch002".into()],
        ..Registration::default()
    };
    console.apply_registration(&knob);
    assert_eq!(drawn(&console), [true, false, false, true]);
}

#[test]
fn the_persons_own_general_still_states_the_whole_registration() {
    let (_dir, console, _r) = loaded("own", ODF);
    console.set_stop(1, true);
    let mine = console.registration();
    assert!(mine.governs.is_empty());
    console.apply_registration(&console.odf_bank().generals[0].registration);
    console.set_tremulant(0, true);
    console.apply_registration(&mine);
    assert_eq!(drawn(&console), [false, true, false, false]);
    assert!(!console.couplers()[0].1 && !console.tremulants()[0].1);
    assert!(!free_switch(&console));
}

#[test]
fn a_recalled_divisional_sets_what_it_lists_and_leaves_the_rest() {
    let (_dir, console, _r) = loaded("divisional", ODF);
    let odf = console.odf_bank();
    console.set_stop(0, true);
    console.set_stop(1, true);
    console.set_stop(3, true);
    console.apply_manual_registration(1, &odf.divisionals[&1][0].registration);
    // `Stop101` off and `Stop102` on; the pedal and the unlisted `Stop103` stay.
    assert_eq!(drawn(&console), [true, false, true, true]);
    assert!(console.tremulants()[0].1);

    // A divisional the person stored states the manual's stops and nothing else.
    console.apply_manual_registration(1, &Registration::default());
    assert_eq!(drawn(&console), [true, false, false, false]);
    assert!(console.tremulants()[0].1);
}

#[test]
fn a_bank_written_before_switches_loads_and_leaves_them_alone() {
    let old = r#"{"organ_id":"x","generals":[{"stops":["Stop101"],"couplers":[],
        "tremulants":[]}],"divisionals":{},"stepper":[],"stepper_index":0}"#;
    let bank: CombinationBank = serde_json::from_str(old).unwrap();
    let (_dir, console, _r) = loaded("oldbank", ODF);
    console.apply_registration(&console.odf_bank().generals[0].registration);
    console.apply_registration(bank.recall_general(0).unwrap());
    assert_eq!(drawn(&console), [false, true, false, false]);
    assert!(free_switch(&console));
}
