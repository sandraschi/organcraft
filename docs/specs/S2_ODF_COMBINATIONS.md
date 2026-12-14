# S2 Combinations from the ODF

Gap rows in `docs/gaps.md`: "Combinations defined in the ODF | Planned" and, in the GrandOrgue
table, "Combinations stored in the organ definition". Sample-set producers ship ready
registrations as Generals and Divisionals in the `.organ` file. OrganCraft ignores them today.

## What exists

- `crates/organcraft-odf/src/odf.rs`:
  - `Ini` (case-insensitive sections and keys; `ini.get`, `ini.int`).
  - `OrganDef` with `manuals`, `stops`, `couplers`, `tremulants`, `switches`.
  - Helpers `numbered()` and `refs()` for `NumberOfX` / `X001` lists.
  - A manual's stops are read from `[ManualNNN] NumberOfStops / StopNNN` (around line 549).
- `crates/organcraft-core/src/combinations.rs`:
  - `Registration { stops, couplers, tremulants }` holds **section names**: a stop is its
    ODF group, such as `Stop003`. See `Console::registration` and
    `Console::apply_registration` in `engine.rs` around line 1923.
  - `CombinationBank { generals: Vec<Option<Registration>>, divisionals, stepper }` is saved
    per organ at `CombinationBank::default_path(organ_id)`.
  - It is loaded with `load_or_new` in `bus.rs` around lines 910 and 1009.

## Format (verify it, do not trust this summary)

Read the authoritative loader in GrandOrgue's source before coding. On GitHub
(GrandOrgue/grandorgue), look at `src/grandorgue/combinations/model/` and
`src/grandorgue/model/GOOrganModel.cpp`. Search there for `NumberOfGenerals`, `StopManual`
and `NumberOfDivisionals`. Their help file (`help/grandorgue.xml`, "ODF format") describes
the keys too. Summarise the rules you find in a doc comment, with the file and function you
took them from.

As far as is known:
- `[Organ] NumberOfGenerals=N`. Each `[GeneralNNN]` has `Name` and the following:
  - `NumberOfStops`, then for k = 1..n a pair `StopManualKKK` (000 is the pedal, as in
    `[ManualNNN]` numbering) and `StopNumberKKK`. The stop number is the 1-based position in
    that manual's `StopNNN` list. A negative number means "off", a positive one "on".
  - The same pattern for couplers (`NumberOfCouplers`, `CouplerManual`, `CouplerNumber`).
  - Tremulants: `NumberOfTremulants`, `TremulantNumber`, organ-level numbering.
  - Switches: `NumberOfSwitches`, `SwitchNumber`.
- Divisionals: `[ManualNNN] NumberOfDivisionals=N` with `DivisionalKKK=MMM` referencing
  `[DivisionalMMM]` sections. Those use `NumberOfStops` and `StopKKK=+/-n`, manual-local
  numbering, plus couplers and tremulants.
- Values can carry trailing spaces (`StopManual001=000 ` in Burea's file). Trim them.
- Organ-level flags such as `GeneralsStoreDivisionalCouplers`, `DivisionalsStoreTremulants` and
  `CombinationsStoreNonDisplayedDrawstops` exist. Find out what they change for recall and
  write that down. A real example with 10 generals is
  `C:\Users\sandr\GrandOrgue\organs\Burea_Funeral_Chapel\burea_gravkapell_ext.organ`. Read
  it, but do not use the user's file in a test: copy the relevant sections into a test string.

The open question to settle from the source: when a General is recalled, are stops not
listed in it switched off, or left as they are? OrganCraft's own `Registration` is "the drawn
set", so unlisted means off. If GrandOrgue differs, convert so the recalled state equals what
GrandOrgue would show, and write the rule into the doc comment.

## Work

1. **odf crate.** Add `pub struct OdfCombination { name: String, stops: Vec<(String, bool)>,
   couplers: Vec<(String, bool)>, tremulants: Vec<(String, bool)>, switches: Vec<(String,
   bool)> }`. The strings are resolved section names (`Stop003`), so core can use them
   directly. Add `OrganDef.odf_generals: Vec<OdfCombination>` and
   `OrganDef.odf_divisionals: BTreeMap<usize, Vec<OdfCombination>>` (manual index as
   `OrganDef.manuals` orders them). Resolution errors (a manual or stop number that does not
   exist) skip that entry and push a warning into the existing warnings list, if `OrganDef`
   has one; look first. Never panic on a bad ODF.
2. **core.** When an organ loads and its bank file does **not exist yet**, seed
   `bank.generals[i]` from the ODF generals (first 64 slots, which is the bank's size) and the
   divisionals likewise. Save the bank. An existing bank file is never touched: the user's
   own settings win, as a fleet rule. Add catalog command `combo.load_odf` (destructive: it
   replaces the generals and divisionals of the bank with the ODF's after a fresh backup,
   `<bank>.json.bak-<timestamp>`). Also add `combo.odf_list` (READ_ONLY) that lists the
   ODF's combinations by name.
3. **app.** On the Console's piston rail, a General button's hover text shows its name when it
   came from the ODF (Burea's are named "1" to "10"). In the Registration menu, add an item
   "Restore the Organ's Own Combinations..." that asks for confirmation (the existing dialog
   pattern in `shell.rs` `dialogs`) and runs `combo.load_odf`. Disable it when the ODF has
   none.
4. **Tests.**
   - odf: a two-manual test ODF string with two generals and one divisional. It must cover
     negative and positive numbers, pedal manual 000, trailing spaces and a bad stop number
     that becomes a warning.
   - core: a temp config folder. Loading the organ seeds the bank; loading again with an edited
     bank keeps the edit; `combo.load_odf` replaces it and leaves a `.bak-` file. Find out how
     existing core tests redirect `default_path` (search for an env var or a path parameter
     in `combinations.rs` and its tests). If there is none, add a path parameter, not a global.

## Done means

- The tests pass and `cargo xtask ci` is green.
- `gaps.md`: both rows rewritten.
- FEATURES, HELP (Combinations), CLI_AND_MCP (two new commands and the count) and CHANGELOG
  are updated.
- Your report says how unlisted stops behave and quotes the GrandOrgue file you based it on.
