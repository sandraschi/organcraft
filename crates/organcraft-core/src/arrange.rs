//! Putting a piece on an organ: what kind of sound each stop makes (read from its name), what
//! role each manual plays, which stops a registration draws, and which manual or pedal each
//! voice of a MIDI file is played on.
//!
//! Everything here works from names, because sample sets do not label stop families. The names
//! of German, French, English, Dutch, Swedish and Italian organs are covered. A stop the rules
//! do not recognise is left alone, never guessed into a loud family.

use crate::midifile::Piece;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Principal,
    Flute,
    String,
    /// Detuned string or flute (Voix celeste, Unda maris): beautiful alone, wrong in a chorus.
    Celeste,
    Mutation,
    Mixture,
    Reed,
    /// Voix humaine, vox humana: a special-effect reed, never in a chorus.
    VoxHumana,
    Unknown,
}

fn has(label: &str, words: &[&str]) -> bool {
    words.iter().any(|w| label.contains(w))
}

/// The family of a stop, from its label.
pub fn family(label: &str) -> Family {
    let l = label.to_lowercase();
    if has(&l, &["humaine", "humana", "vox hum"]) {
        return Family::VoxHumana;
    }
    if has(
        &l,
        &["celeste", "c\u{e9}leste", "unda", "schwebung", "vox angel"],
    ) {
        return Family::Celeste;
    }
    if has(
        &l,
        &[
            "mixtur",
            "mixture",
            "fourniture",
            "cymbale",
            "cimbel",
            "scharf",
            "plein jeu",
            "plein-jeu",
            "ripieno",
            "furniture",
            "sharp",
            "acuta",
            "rauschpfeife",
        ],
    ) {
        return Family::Mixture;
    }
    // Cornet and Sesquialtera are solo colours (flute mutations), not part of the plenum.
    if has(&l, &["cornet", "sesquialt"]) {
        return Family::Mutation;
    }
    if has(
        &l,
        &[
            "trompet",
            "trumpet",
            "bombard",
            "clairon",
            "posaun",
            "basson",
            "fagott",
            "bassoon",
            "hautbois",
            "oboe",
            "hobo",
            "cromorne",
            "krummhorn",
            "kromhoorn",
            "cormorne",
            "clarinet",
            "regal",
            "dulcian",
            "dulzian",
            "schalmei",
            "chalumeau",
            "tuba",
            "cornopean",
            "ophicleide",
            "trombone",
            "contra fagotto",
            "vox",
            "zink",
            "musette",
            "bas\u{fa}n",
        ],
    ) {
        return Family::Reed;
    }
    if has(
        &l,
        &[
            "nazard",
            "nasard",
            "quint",
            "tierce",
            "terz",
            "larigot",
            "twelfth",
            "seventeenth",
            "nineteenth",
        ],
    ) && !has(&l, &["quintat", "quintad"])
    {
        return Family::Mutation;
    }
    if has(
        &l,
        &[
            "gamb",
            "salicional",
            "salicet",
            "viol",
            "dulciana",
            "aeoline",
            "\u{e4}oline",
            "geigen",
            "fugara",
            "keraulophon",
            "string",
        ],
    ) {
        return Family::String;
    }
    if has(
        &l,
        &[
            "fl\u{fb}te",
            "flute",
            "fl\u{f6}te",
            "flojt",
            "fl\u{f6}jt",
            "gedackt",
            "gedeckt",
            "gedakt",
            "bourdon",
            "subbas",
            "soubasse",
            "untersatz",
            "quintat",
            "quintad",
            "holpijp",
            "nachthorn",
            "cor de nuit",
            "tibia",
            "spitz",
            "piccolo",
            "flageolet",
            "pommer",
            "koppel",
            "rohr",
            "waldfl",
            "hohlfl",
            "blockfl",
            "doppelfl",
            "dubbelfl",
            "stopped",
            "flauto",
            "clarabella",
            "lieblich",
            "hohl",
        ],
    ) {
        return Family::Flute;
    }
    if has(
        &l,
        &[
            "principal",
            "prinzipal",
            "prestant",
            "praestant",
            "montre",
            "diapason",
            "octav",
            "oktav",
            "octave",
            "doublette",
            "superoct",
            "fifteenth",
            "principale",
            "ottava",
            "decima",
            "geigenprincipal",
            "kontrabass",
            "contrabass",
        ],
    ) {
        return Family::Principal;
    }
    Family::Unknown
}

/// Footage in feet from a label ("Principal 8'", "Quinte 2 2/3'", "Mixtur IV" has none).
pub fn footage(label: &str) -> Option<f32> {
    let cleaned = label.replace(['\'', '\u{2019}'], " ").replace(',', ".");
    let mut words = cleaned.split_whitespace().peekable();
    while let Some(w) = words.next() {
        if let Ok(whole) = w.parse::<f32>() {
            // "2 2/3" or "1 3/5"
            let frac = words.peek().and_then(|n| {
                let (a, b) = n.split_once('/')?;
                Some(a.parse::<f32>().ok()? / b.parse::<f32>().ok()?)
            });
            if frac.is_some() {
                words.next();
            }
            if (0.5..=64.0).contains(&whole) {
                return Some(whole + frac.unwrap_or(0.0));
            }
        } else if let Some((a, b)) = w.split_once('/') {
            if let (Ok(a), Ok(b)) = (a.parse::<f32>(), b.parse::<f32>()) {
                if b > 0.0 {
                    return Some(a / b);
                }
            }
        }
    }
    None
}

/// What a manual is used for in a piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The main chorus: Great, Hauptwerk, Grand Orgue, Huvudverk.
    Main,
    /// The secondary manual a solo line or the soft voices go to: Swell, Recit, Positiv.
    Second,
    Pedal,
}

/// Views of the loaded organ the arranger needs, copied out of the engine.
#[derive(Debug, Clone, Default)]
pub struct OrganView {
    /// (name, is_pedal, first MIDI note, key count)
    pub manuals: Vec<(String, bool, u8, u8)>,
    /// (label, manual index, drawn)
    pub stops: Vec<(String, usize, bool)>,
    /// (drawn on manual, adds manual)
    pub couplers: Vec<(usize, Option<usize>)>,
}

impl OrganView {
    fn keyboards(&self) -> impl Iterator<Item = usize> + '_ {
        self.manuals
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.1)
            .map(|(i, _)| i)
    }

    fn stops_on(&self, manual: usize) -> impl Iterator<Item = (usize, &String)> + '_ {
        self.stops
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.1 == manual)
            .map(|(i, s)| (i, &s.0))
    }

    pub fn pedal(&self) -> Option<usize> {
        self.manuals.iter().position(|m| m.1)
    }

    /// The main keyboard: named like a Great, else the keyboard with the most stops.
    pub fn main(&self) -> Option<usize> {
        const NAMES: [&str; 9] = [
            "grand orgue",
            "great",
            "hauptwerk",
            "hoofdwerk",
            "huvudverk",
            "grand-orgue",
            "g.o.",
            "manual i",
            "organo grande",
        ];
        let named = self.keyboards().find(|i| {
            let n = self.manuals[*i].0.to_lowercase();
            NAMES.iter().any(|w| n.contains(w)) || n.trim() == "i" || n.trim() == "hw"
        });
        named.or_else(|| self.keyboards().max_by_key(|i| self.stops_on(*i).count()))
    }

    /// The second keyboard: a Swell or Recit if there is one, else the next biggest keyboard.
    pub fn second(&self) -> Option<usize> {
        let main = self.main();
        const NAMES: [&str; 8] = [
            "r\u{e9}cit",
            "recit",
            "swell",
            "schwell",
            "sv\u{e4}ll",
            "zwelwerk",
            "expressive",
            "positi",
        ];
        let others: Vec<usize> = self.keyboards().filter(|i| Some(*i) != main).collect();
        // Names in order of preference: an expressive Swell beats a Positiv.
        NAMES
            .iter()
            .find_map(|w| {
                others
                    .iter()
                    .copied()
                    .find(|i| self.manuals[*i].0.to_lowercase().contains(w))
            })
            .or_else(|| {
                others
                    .iter()
                    .copied()
                    .max_by_key(|i| self.stops_on(*i).count())
            })
            .or(main)
    }

    fn manual_for(&self, role: Role) -> Option<usize> {
        match role {
            Role::Main => self.main(),
            Role::Second => self.second(),
            Role::Pedal => self.pedal().or_else(|| self.main()),
        }
    }
}

/// A named way of registering a piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// North German and Bach plenum: principals 16 to 2, mixtures; pedal with reed.
    Plenum,
    /// French symphonic tutti: everything except celestes and vox humana, manuals coupled.
    GrandChoeur,
    /// Festive: plenum with trumpets, for marches and fanfares.
    Festive,
    /// Romantic foundations: all 8' and 4' flue stops, no mixtures, no reeds.
    Foundations,
    /// Soft strings and celeste on the second manual, a flute, quiet pedal.
    Soft,
    /// Chorale with a solo line: the top voice on a reed on the second manual, the others on
    /// soft flutes on the main manual.
    SoloReed,
}

impl Preset {
    pub const ALL: [Preset; 6] = [
        Preset::Plenum,
        Preset::GrandChoeur,
        Preset::Festive,
        Preset::Foundations,
        Preset::Soft,
        Preset::SoloReed,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Preset::Plenum => "plenum",
            Preset::GrandChoeur => "grand_choeur",
            Preset::Festive => "festive",
            Preset::Foundations => "foundations",
            Preset::Soft => "soft",
            Preset::SoloReed => "solo_reed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::Plenum => "Plenum (Bach, North German)",
            Preset::GrandChoeur => "Grand choeur (French symphonic tutti)",
            Preset::Festive => "Festive (marches, fanfares)",
            Preset::Foundations => "Foundations 8' and 4' (romantic)",
            Preset::Soft => "Soft strings and celeste",
            Preset::SoloReed => "Chorale with solo reed",
        }
    }

    pub fn from_id(id: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Which manual the non-pedal voices go to (the top voice, for SoloReed, goes to Second).
    pub fn manual_role(self) -> Role {
        match self {
            Preset::Soft => Role::Second,
            _ => Role::Main,
        }
    }
}

/// What a registration sets: stops to draw (all others retired) and couplers to switch on.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Registration {
    pub stops: Vec<usize>,
    pub couplers: Vec<usize>,
    /// Swell position for every enclosure, 0.0 to 1.0.
    pub enclosure: f32,
}

fn chorus(fam: Family, feet: Option<f32>, lowest: f32, highest: f32) -> bool {
    match fam {
        Family::Principal => feet.is_none_or(|f| (lowest..=highest).contains(&f)),
        Family::Mixture => true,
        _ => false,
    }
}

/// The stops and couplers a preset draws on this organ.
pub fn registration(view: &OrganView, preset: Preset) -> Registration {
    let main = view.main();
    let second = view.second();
    let pedal = view.pedal();
    let mut out = Registration {
        enclosure: if preset == Preset::Soft { 0.55 } else { 1.0 },
        ..Registration::default()
    };
    let mut pick = |manual: Option<usize>, test: &dyn Fn(Family, Option<f32>) -> bool| {
        let Some(m) = manual else { return };
        for (i, label) in view.stops_on(m) {
            if test(family(label), footage(label)) {
                out.stops.push(i);
            }
        }
    };
    // Pedal: a 16' flue bass in everything, plus 8' and a reed when loud.
    // Pedal: 16' and 8' flues everywhere; 32' flue, 4' principal, mixture and every reed only
    // in the French tutti; a 16' reed in the plenum, 16' and 8' reeds when festive.
    let tutti = preset == Preset::GrandChoeur;
    let loud = matches!(
        preset,
        Preset::Plenum | Preset::GrandChoeur | Preset::Festive
    );
    let soft = matches!(preset, Preset::Soft | Preset::SoloReed);
    if Some(pedal) != Some(main) {
        pick(pedal, &|f, ft| match f {
            Family::Flute => match ft {
                Some(x) if x > 16.0 => tutti,
                Some(x) if x < 8.0 => tutti,
                Some(x) if x < 16.0 => !soft || preset == Preset::SoloReed,
                _ => true,
            },
            Family::Principal => match ft {
                Some(x) if x > 16.0 || x < 8.0 => tutti,
                _ => loud || preset == Preset::Foundations,
            },
            Family::Mixture => tutti,
            Family::Reed => match ft {
                Some(16.0) => loud,
                Some(8.0) => tutti || preset == Preset::Festive,
                _ => tutti,
            },
            _ => false,
        });
    }
    match preset {
        Preset::Plenum => pick(main, &|f, ft| chorus(f, ft, 1.0, 16.0)),
        Preset::Festive => pick(main, &|f, ft| {
            chorus(f, ft, 1.0, 8.0) || (f == Family::Reed && ft.is_none_or(|x| x == 8.0))
        }),
        Preset::GrandChoeur => {
            for m in view.keyboards() {
                pick(Some(m), &|f, _| {
                    !matches!(f, Family::Celeste | Family::VoxHumana | Family::Unknown)
                });
            }
            // Couple every other keyboard into the main one, and the main one to the pedal.
            for (ci, (from, to)) in view.couplers.iter().enumerate() {
                let into_main =
                    Some(*from) == main && to.is_some_and(|t| Some(t) != main && Some(t) != pedal);
                let pedal_to_main = Some(*from) == pedal && *to == main;
                if into_main || pedal_to_main {
                    out.couplers.push(ci);
                }
            }
        }
        Preset::Foundations => {
            for m in [main, second] {
                pick(m, &|f, ft| {
                    matches!(f, Family::Principal | Family::Flute | Family::String)
                        && ft.is_some_and(|x| x == 8.0 || x == 4.0)
                });
            }
            for (ci, (from, to)) in view.couplers.iter().enumerate() {
                if Some(*from) == main && *to == second && second != main {
                    out.couplers.push(ci);
                }
            }
        }
        Preset::Soft => pick(second, &|f, ft| {
            (matches!(f, Family::String | Family::Celeste) && ft.is_none_or(|x| x == 8.0))
                || (f == Family::Flute && ft == Some(8.0))
        }),
        Preset::SoloReed => {
            // One 8' reed (the first) on the second manual, else its 8' principal.
            let solo: Option<usize> = second.and_then(|m| {
                let reeds: Vec<usize> = view
                    .stops_on(m)
                    .filter(|(_, l)| {
                        family(l) == Family::Reed && footage(l).is_none_or(|x| x == 8.0)
                    })
                    .map(|(i, _)| i)
                    .collect();
                reeds.first().copied().or_else(|| {
                    view.stops_on(m)
                        .find(|(_, l)| family(l) == Family::Principal && footage(l) == Some(8.0))
                        .map(|(i, _)| i)
                })
            });
            pick(main, &|f, ft| {
                f == Family::Flute && ft.is_some_and(|x| x == 8.0 || x == 4.0)
            });
            out.stops.extend(solo);
        }
    }
    out.stops.sort_unstable();
    out.stops.dedup();
    out
}

/// Which manual each voice of a piece is played on.
pub fn assign_voices(piece: &Piece, view: &OrganView, preset: Preset) -> Vec<usize> {
    let pedal = view.pedal();
    let target = view.manual_for(preset.manual_role()).unwrap_or(0);
    let second = view.manual_for(Role::Second).unwrap_or(target);
    let sounding: Vec<usize> = (0..piece.voices.len())
        .filter(|v| piece.voices[*v].notes > 0)
        .collect();
    let named_pedal = |v: usize| {
        let n = piece.voices[v].name.to_lowercase();
        n.contains("ped") || (n.contains("bass") && !n.contains("contra"))
    };
    let mut is_pedal: Vec<bool> = vec![false; piece.voices.len()];
    if pedal.is_some() {
        let by_name: Vec<usize> = sounding
            .iter()
            .copied()
            .filter(|v| named_pedal(*v))
            .collect();
        if !by_name.is_empty() {
            for v in by_name {
                is_pedal[v] = true;
            }
        } else if sounding.len() >= 3 {
            // Three or more lines with no names: the lowest one is the pedal if it sits low.
            if let Some(low) = sounding
                .iter()
                .copied()
                .min_by(|a, b| piece.voices[*a].mean.total_cmp(&piece.voices[*b].mean))
            {
                if piece.voices[low].mean < 52.0 {
                    is_pedal[low] = true;
                }
            }
        }
    }
    let top = sounding
        .iter()
        .copied()
        .filter(|v| !is_pedal[*v])
        .max_by(|a, b| piece.voices[*a].mean.total_cmp(&piece.voices[*b].mean));
    (0..piece.voices.len())
        .map(|v| {
            if is_pedal[v] {
                pedal.unwrap_or(target)
            } else if preset == Preset::SoloReed && Some(v) == top && sounding.len() > 1 {
                second
            } else {
                target
            }
        })
        .collect()
}

/// Copy what the arranger needs out of the running engine.
pub fn view(engine: &crate::engine::Console) -> OrganView {
    OrganView {
        manuals: engine.manuals(),
        stops: engine.stops(),
        couplers: engine.coupler_routes(),
    }
}

/// Set the organ to a registration: every stop retired, couplers and tremulants off, swell
/// boxes set, then the registration's stops and couplers drawn.
pub fn apply(engine: &crate::engine::Console, reg: &Registration) {
    engine.set_all_stops(false);
    for i in 0..engine.couplers().len() {
        engine.set_coupler(i, false);
    }
    for i in 0..engine.tremulants().len() {
        engine.set_tremulant(i, false);
    }
    for i in 0..engine.enclosures().len() {
        engine.set_enclosure(i, reg.enclosure);
    }
    for s in &reg.stops {
        engine.set_stop(*s, true);
    }
    for c in &reg.couplers {
        engine.set_coupler(*c, true);
    }
}

/// Move a key into a manual's compass by whole octaves. `None` if the manual has no keys.
pub fn fit(key: u8, first: u8, count: u8) -> Option<u8> {
    if count == 0 {
        return None;
    }
    let last = first.saturating_add(count - 1);
    let mut k = i16::from(key);
    while k < i16::from(first) {
        k += 12;
    }
    while k > i16::from(last) {
        k -= 12;
    }
    (k >= i16::from(first) && k <= i16::from(last)).then_some(k as u8)
}

/// The piece as (time, manual, key, on) ready for the player.
pub fn schedule(
    piece: &Piece,
    view: &OrganView,
    assignment: &[usize],
) -> Vec<(u64, usize, u8, bool)> {
    piece
        .events
        .iter()
        .filter_map(|e| {
            let m = *assignment.get(e.voice)?;
            let (_, _, first, count) = view.manuals.get(m)?;
            Some((e.at_us, m, fit(e.key, *first, *count)?, e.on))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midifile;

    /// Pite\u{e5} Extended-like: pedal, Grand Orgue, Positif, Recit with typical French names.
    fn pitea() -> OrganView {
        let s = |l: &str, m: usize| (l.to_owned(), m, false);
        OrganView {
            manuals: vec![
                ("P\u{e9}dale".into(), true, 36, 32),
                ("Grand Orgue".into(), false, 36, 61),
                ("Positif".into(), false, 36, 61),
                ("R\u{e9}cit".into(), false, 36, 61),
            ],
            stops: vec![
                s("Soubasse 16'", 0),
                s("Principal 8'", 0),
                s("Bombarde 16'", 0),
                s("Bourdon 32'", 0),
                s("Octave 4'", 0),
                s("Trompette 8'", 0),
                s("Clairon 4'", 0),
                s("Cornet V", 1),
                s("Principal 16'", 1),
                s("Principal 8'", 1),
                s("Gedacktpommer 16'", 1),
                s("Octave 4'", 1),
                s("Quinte 2 2/3'", 1),
                s("Doublette 2'", 1),
                s("Mixtur IV", 1),
                s("Trompette 8'", 1),
                s("Bourdon 8'", 1),
                s("Gambe 8'", 3),
                s("Voix c\u{e9}leste", 3),
                s("Fl\u{fb}te harmonique 8'", 3),
                s("Hautbois 8'", 3),
                s("Voix humaine 8'", 3),
                s("Cromorne 8'", 2),
            ],
            couplers: vec![(1, Some(3)), (1, Some(2)), (0, Some(1)), (0, Some(3))],
        }
    }

    fn labels(view: &OrganView, r: &Registration) -> Vec<String> {
        r.stops.iter().map(|i| view.stops[*i].0.clone()).collect()
    }

    #[test]
    fn families_and_footages_are_read_from_names() {
        assert_eq!(family("Principal 8'"), Family::Principal);
        assert_eq!(family("Fl\u{fb}te harmonique 8'"), Family::Flute);
        assert_eq!(family("Quintaton 16'"), Family::Flute);
        assert_eq!(family("Quinte 2 2/3'"), Family::Mutation);
        assert_eq!(family("Voix c\u{e9}leste"), Family::Celeste);
        assert_eq!(family("Voix humaine 8'"), Family::VoxHumana);
        assert_eq!(family("Scharf III"), Family::Mixture);
        assert_eq!(family("Bombarde 16'"), Family::Reed);
        assert_eq!(family("Unda-maris"), Family::Celeste);
        assert_eq!(family("Tremulant"), Family::Unknown);
        assert_eq!(footage("Quinte 2 2/3'"), Some(2.0 + 2.0 / 3.0));
        assert_eq!(footage("Principal 16'"), Some(16.0));
        assert_eq!(footage("Mixtur IV"), None);
    }

    #[test]
    fn manual_roles_follow_the_names() {
        let v = pitea();
        assert_eq!(
            (v.pedal(), v.main(), v.second()),
            (Some(0), Some(1), Some(3))
        );
    }

    #[test]
    fn plenum_draws_the_principal_chorus_and_a_pedal_reed() {
        let v = pitea();
        let got = labels(&v, &registration(&v, Preset::Plenum));
        for want in [
            "Principal 16'",
            "Octave 4'",
            "Doublette 2'",
            "Mixtur IV",
            "Soubasse 16'",
            "Bombarde 16'",
        ] {
            assert!(got.iter().any(|g| g == want), "{want} missing from {got:?}");
        }
        for not in [
            "Trompette 8'",
            "Quinte 2 2/3'",
            "Gambe 8'",
            "Voix humaine 8'",
            "Cornet V",
            "Bourdon 32'",
            "Clairon 4'",
        ] {
            assert!(
                !got.iter().any(|g| g == not),
                "{not} should not be in a plenum"
            );
        }
        // On the pedal: 16' and 8' flues and principals plus the 16' reed, nothing else.
        let r = registration(&v, Preset::Plenum);
        let pedal_labels: Vec<&str> = r
            .stops
            .iter()
            .filter(|i| v.stops[**i].1 == 0)
            .map(|i| v.stops[*i].0.as_str())
            .collect();
        assert_eq!(
            pedal_labels,
            vec!["Soubasse 16'", "Principal 8'", "Bombarde 16'"]
        );
        let tutti = registration(&v, Preset::GrandChoeur);
        assert!(tutti.stops.iter().any(|i| v.stops[*i].0 == "Bourdon 32'"));
    }

    #[test]
    fn grand_choeur_couples_manuals_and_leaves_out_celestes() {
        let v = pitea();
        let r = registration(&v, Preset::GrandChoeur);
        let got = labels(&v, &r);
        assert!(got.iter().any(|g| g == "Hautbois 8'"));
        assert!(!got
            .iter()
            .any(|g| g == "Voix c\u{e9}leste" || g == "Voix humaine 8'"));
        assert_eq!(r.couplers, vec![0, 1, 2]);
    }

    #[test]
    fn soft_uses_the_swell_and_solo_reed_puts_the_melody_there() {
        let v = pitea();
        let soft = labels(&v, &registration(&v, Preset::Soft));
        assert!(soft.contains(&"Voix c\u{e9}leste".to_owned()));
        assert!(soft.contains(&"Gambe 8'".to_owned()));
        let solo = labels(&v, &registration(&v, Preset::SoloReed));
        assert!(solo.contains(&"Hautbois 8'".to_owned()), "{solo:?}");
        let piece = midifile::parse(&midifile::tests::organ_trio()).unwrap();
        let a = assign_voices(&piece, &v, Preset::SoloReed);
        assert_eq!(
            a,
            vec![3, 1, 0],
            "top voice to Recit, middle to Grand Orgue, pedal to Pedale"
        );
        assert_eq!(assign_voices(&piece, &v, Preset::Plenum), vec![1, 1, 0]);
    }

    #[test]
    fn notes_are_folded_into_the_compass() {
        assert_eq!(fit(24, 36, 32), Some(36));
        assert_eq!(fit(80, 36, 32), Some(56));
        assert_eq!(fit(60, 36, 61), Some(60));
        assert_eq!(fit(60, 36, 0), None);
    }
}
