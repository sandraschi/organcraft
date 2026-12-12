-- Systematic OrganCraft.clap tests in REAPER, run as a ReaScript at start-up.
-- Each case builds a project with one track, OrganCraft on it, one MIDI item, renders the
-- project to WAV and saves the .rpp. A log line per case goes to log.txt. REAPER quits at the
-- end. The case list comes from cases.lua (written by the Python driver).

local dir = os.getenv("ORGANCRAFT_DAW_RP") -- set by rp_tests.py, ends with a separator
if not dir then return end
local log = io.open(dir .. "log.txt", "a")
local function L(s) log:write(s .. "\n") log:flush() end

local cases = dofile(dir .. "cases.lua")

local function find_param(track, fx, name)
  local n = reaper.TrackFX_GetNumParams(track, fx)
  for i = 0, n - 1 do
    local _, pn = reaper.TrackFX_GetParamName(track, fx, i, "")
    if pn == name then return i end
  end
  return -1
end

local function clear()
  -- one project for every case: no tabs to close, so no save prompts
  for i = reaper.CountTracks(0) - 1, 0, -1 do
    reaper.DeleteTrack(reaper.GetTrack(0, i))
  end
end

local function build(c)
  clear()
  local proj = 0
  local sr = c.sr or 48000
  reaper.GetSetProjectInfo(proj, "PROJECT_SRATE", sr, true)
  reaper.GetSetProjectInfo(proj, "PROJECT_SRATE_USE", 1, true)
  reaper.SetCurrentBPM(proj, 120, false)
  reaper.InsertTrackAtIndex(0, false)
  local tr = reaper.GetTrack(proj, 0)
  local fx = reaper.TrackFX_AddByName(tr, "CLAPi:OrganCraft", false, -1)
  if fx < 0 then L(c.name .. "|ERROR|OrganCraft not found by REAPER") return nil end
  local _, fxname = reaper.TrackFX_GetFXName(tr, fx, "")
  local len = c.len or 6
  local item = reaper.CreateNewMIDIItemInProj(tr, 0, len, false)
  local take = reaper.GetActiveTake(item)
  for _, n in ipairs(c.notes or {}) do
    -- n = {start_s, len_s, chan(0-15), pitch, vel}
    local s = reaper.MIDI_GetPPQPosFromProjTime(take, n[1])
    local e = reaper.MIDI_GetPPQPosFromProjTime(take, n[1] + n[2])
    reaper.MIDI_InsertNote(take, false, false, s, e, n[3], n[4], n[5] or 100, true)
  end
  for _, pc in ipairs(c.pcs or {}) do
    -- pc = {time_s, chan, program}
    local p = reaper.MIDI_GetPPQPosFromProjTime(take, pc[1])
    reaper.MIDI_InsertCC(take, false, false, p, 0xC0, pc[2], pc[3], 0, true)
  end
  for _, cc in ipairs(c.ccs or {}) do
    -- cc = {time_s, chan, cc number, value}
    local p = reaper.MIDI_GetPPQPosFromProjTime(take, cc[1])
    reaper.MIDI_InsertCC(take, false, false, p, 0xB0, cc[2], cc[3], cc[4], true)
  end
  reaper.MIDI_Sort(take)
  for _, pv in ipairs(c.params or {}) do
    local idx = find_param(tr, fx, pv[1])
    if idx < 0 then L(c.name .. "|ERROR|no parameter " .. pv[1]) else
      reaper.TrackFX_SetParam(tr, fx, idx, pv[2])
    end
  end
  for _, en in ipairs(c.envelopes or {}) do
    -- en = {param name, {{time, value}, ...}}
    local idx = find_param(tr, fx, en[1])
    local env = reaper.GetFXEnvelope(tr, fx, idx, true)
    for _, pt in ipairs(en[2]) do
      reaper.InsertEnvelopePoint(env, pt[1], pt[2], 1, 0, false, true)
    end
    reaper.Envelope_SortPoints(env)
  end
  return tr, fx, fxname
end

local function render(c)
  local proj = 0
  local sr = c.sr or 48000
  reaper.GetSetProjectInfo_String(proj, "RENDER_FILE", dir, true)
  reaper.GetSetProjectInfo_String(proj, "RENDER_PATTERN", c.name, true)
  reaper.GetSetProjectInfo(proj, "RENDER_SRATE", sr, true)
  reaper.GetSetProjectInfo(proj, "RENDER_CHANNELS", 2, true)
  reaper.GetSetProjectInfo(proj, "RENDER_SETTINGS", 0, true) -- master mix
  reaper.GetSetProjectInfo(proj, "RENDER_BOUNDSFLAG", 0, true) -- custom time
  reaper.GetSetProjectInfo(proj, "RENDER_STARTPOS", 0, true)
  reaper.GetSetProjectInfo(proj, "RENDER_ENDPOS", c.len or 6, true)
  reaper.GetSetProjectInfo(proj, "RENDER_TAILFLAG", 0, true)
  reaper.GetSetProjectInfo_String(proj, "RENDER_FORMAT", "evaw", true)
  reaper.Main_OnCommand(42230, 0) -- render, most recent settings, auto-close
end

for _, c in ipairs(cases) do
  if c.reopen then
    -- open a project saved by an earlier case and render it again under a new name
    reaper.Main_openProject("noprompt:" .. dir .. c.reopen .. ".rpp")
    render(c)
    reaper.Main_SaveProjectEx(0, dir .. c.name .. ".rpp", 0)
    local tr = reaper.GetTrack(0, 0)
    local idx = find_param(tr, 0, "Master Volume")
    local v = reaper.TrackFX_GetParam(tr, 0, idx)
    L(c.name .. "|OK|reopened " .. c.reopen .. "|Master Volume=" .. string.format("%.4f", v))
  else
    local tr, fx, fxname = build(c)
    if tr then
      render(c)
      reaper.Main_SaveProjectEx(0, dir .. c.name .. ".rpp", 0)
      L(c.name .. "|OK|" .. fxname .. "|params " .. reaper.TrackFX_GetNumParams(tr, fx))
    end
  end
end
local function finish()
  L("DONE")
  log:close()
  -- leave nothing unsaved, then quit (the driver ends REAPER if a prompt still appears)
  reaper.Main_SaveProjectEx(0, dir .. "last.rpp", 0)
  reaper.Main_OnCommand(40004, 0)
end

-- A case with `shot` is built again at the end with its editor open in a floating window. The
-- script then ends without quitting, so REAPER's message loop paints the editor; the driver
-- photographs it and ends REAPER. (A deferred wait does not work here: the evaluation-licence
-- dialog is modal and stops deferred scripts.)
local shot
for _, c in ipairs(cases) do
  if c.shot then shot = c end
end
if not shot then
  finish()
else
  local tr, fx = build(shot)
  if tr then
    reaper.TrackFX_Show(tr, fx, 3)
    local hwnd = reaper.TrackFX_GetFloatingWindow(tr, fx)
    L("GUI|" .. (hwnd and "open" or "none"))
  end
  L("DONE")
  log:close()
  reaper.Main_SaveProjectEx(0, dir .. "last.rpp", 0)
end
