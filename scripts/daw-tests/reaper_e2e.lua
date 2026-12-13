-- OrganCraft end to end in REAPER, run as a ReaScript at start-up by e2e.py:
-- one track with the OrganCraft CLAP plug-in, the opening of Bach's Toccata and Fugue in
-- D minor (BWV 565) as a MIDI item, the Plenum registration, live playback until the organ
-- has sounded for a few seconds, then an offline render to WAV. A line per step goes to
-- log.txt; REAPER quits at the end.
--
-- Deferred functions do not run while REAPER's evaluation reminder is open (it is modal), so
-- the driver dismisses that first.

local dir = os.getenv("ORGANCRAFT_E2E_DIR") -- ends with a separator
if not dir then return end
local logf = io.open(dir .. "log.txt", "a")
local t0 = reaper.time_precise()
local function L(s)
  logf:write(string.format("%7.2f|%s\n", reaper.time_precise() - t0, s))
  logf:flush()
end
local piece = dofile(dir .. "notes.lua") -- {len = s, notes = {{start, len, chan, pitch, vel}, ...}}
local PLAY_AFTER_SOUND = tonumber(os.getenv("ORGANCRAFT_E2E_PLAY") or "8")
local NAME = "e2e_bwv565"

local function find_param(tr, fx, name)
  for i = 0, reaper.TrackFX_GetNumParams(tr, fx) - 1 do
    local _, pn = reaper.TrackFX_GetParamName(tr, fx, i, "")
    if pn == name then return i end
  end
  return -1
end

local tr, fx
local function finish(ok)
  if tr and fx and fx >= 0 then reaper.TrackFX_Show(tr, fx, 2) end -- close the editor
  L(ok and "DONE" or "DONE|with errors")
  logf:close()
  reaper.Main_SaveProjectEx(0, dir .. NAME .. ".rpp", 0)
  -- Saving a copy leaves the project "unsaved", and quitting would ask. Open the saved file
  -- (no prompt) so the project is clean, then quit.
  reaper.Main_openProject("noprompt:" .. dir .. NAME .. ".rpp")
  reaper.Main_OnCommand(40004, 0) -- quit
end

-- 1. The project: 48 kHz, one track, the plug-in, the music.
local proj = 0
reaper.GetSetProjectInfo(proj, "PROJECT_SRATE", 48000, true)
reaper.GetSetProjectInfo(proj, "PROJECT_SRATE_USE", 1, true)
reaper.InsertTrackAtIndex(0, false)
tr = reaper.GetTrack(proj, 0)
reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "OrganCraft - BWV 565", true)
fx = reaper.TrackFX_AddByName(tr, "CLAPi:OrganCraft", false, -1)
if fx < 0 then
  L("ERROR|OrganCraft not found by REAPER (is OrganCraft.clap installed?)")
  finish(false)
  return
end
local _, fxname = reaper.TrackFX_GetFXName(tr, fx, "")
L("FX|" .. fxname .. "|params " .. reaper.TrackFX_GetNumParams(tr, fx))

local item = reaper.CreateNewMIDIItemInProj(tr, 0, piece.len, false)
local take = reaper.GetActiveTake(item)
reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", "Toccata and Fugue in D minor, BWV 565", true)
for _, n in ipairs(piece.notes) do
  local s = reaper.MIDI_GetPPQPosFromProjTime(take, n[1])
  local e = reaper.MIDI_GetPPQPosFromProjTime(take, n[1] + n[2])
  reaper.MIDI_InsertNote(take, false, false, s, e, n[3], n[4], n[5], true)
end
reaper.MIDI_Sort(take)
local _, notes = reaper.MIDI_CountEvts(take)
L("MIDI|" .. notes .. " notes, " .. piece.len .. " s")

local reg = find_param(tr, fx, "Registration")
if reg >= 0 then
  reaper.TrackFX_SetParam(tr, fx, reg, 1) -- 1 = Plenum
  local _, txt = reaper.TrackFX_GetFormattedParamValue(tr, fx, reg, "")
  L("REGISTRATION|" .. txt)
else
  L("ERROR|no Registration parameter")
end
reaper.Main_SaveProjectEx(0, dir .. NAME .. ".rpp", 0)

-- The plug-in's editor in a floating window, so the person watching sees the organ load
-- ("Loading ...") and then its stops; the driver photographs it.
reaper.TrackFX_Show(tr, fx, 3)
L("GUI|" .. (reaper.TrackFX_GetFloatingWindow(tr, fx) and "open" or "none"))

-- 3. Render the opening offline (the plug-in waits there for its set if it is still loading).
local function render()
  reaper.GetSetProjectInfo_String(proj, "RENDER_FILE", dir, true)
  reaper.GetSetProjectInfo_String(proj, "RENDER_PATTERN", NAME, true)
  reaper.GetSetProjectInfo(proj, "RENDER_SRATE", 48000, true)
  reaper.GetSetProjectInfo(proj, "RENDER_CHANNELS", 2, true)
  reaper.GetSetProjectInfo(proj, "RENDER_SETTINGS", 0, true) -- master mix
  reaper.GetSetProjectInfo(proj, "RENDER_BOUNDSFLAG", 0, true) -- custom time
  reaper.GetSetProjectInfo(proj, "RENDER_STARTPOS", 0, true)
  reaper.GetSetProjectInfo(proj, "RENDER_ENDPOS", piece.len, true)
  reaper.GetSetProjectInfo(proj, "RENDER_TAILFLAG", 0, true)
  reaper.GetSetProjectInfo_String(proj, "RENDER_FORMAT", "evaw", true)
  local r0 = reaper.time_precise()
  L("RENDER|start")
  reaper.Main_OnCommand(42230, 0) -- render with these settings, close the dialog when done
  L(string.format("RENDER|%s.wav|%.1f s", NAME, reaper.time_precise() - r0))
  if reg >= 0 then
    local _, txt = reaper.TrackFX_GetFormattedParamValue(tr, fx, reg, "")
    L("REGISTRATION|after render|" .. txt)
  end
  finish(true)
end

-- 2. Play live through the audio device. A big set may still be decoding (the plug-in loads it
-- on its own thread and is silent until then), so wait for the first sound on the track's meter,
-- let it play a few seconds, then stop.
reaper.SetEditCurPos(0, false, false)
reaper.OnPlayButton()
L("PLAY|started")
local play_t0 = reaper.time_precise()
local first, peak = nil, 0
local function watch()
  local now = reaper.time_precise()
  local p = math.max(reaper.Track_GetPeakInfo(tr, 0), reaper.Track_GetPeakInfo(tr, 1))
  if p > peak then peak = p end
  if not first and p > 0.001 then
    first = now
    L(string.format("FIRST_SOUND|after %.1f s of playback|at %.1f s in the piece",
      now - play_t0, reaper.GetPlayPosition()))
  end
  if first and now - first >= PLAY_AFTER_SOUND then
    reaper.OnStopButton()
    L(string.format("PLAY|stopped after %.1f s of sound|peak %.1f dBFS", now - first,
      20 * math.log(peak, 10)))
    render()
    return
  end
  if not first and now - play_t0 > 120 then
    reaper.OnStopButton()
    L("ERROR|no sound in 120 s of playback")
    render()
    return
  end
  if reaper.GetPlayState() & 1 == 0 then
    -- reached the end of the item without stopping: start again from the top
    reaper.SetEditCurPos(0, false, false)
    reaper.OnPlayButton()
  end
  reaper.defer(watch)
end
reaper.defer(watch)