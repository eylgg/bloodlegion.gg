-- Blood Legion - GCD: a scrolling timeline of what you pressed on the global cooldown.
--
--   [older GCDs ...........  newest] | now
--
-- Time runs right to left: each spell that started a GCD sits where it was pressed, with a bar
-- under it as long as that GCD lasted, sliding left until it is SECONDS old. A gap between bars is
-- time no GCD was running. A cast that was interrupted or failed after starting its GCD is greyed.
--
-- Only your own presses count: a spell is taken from UNIT_SPELLCAST_SENT, which the game sends for
-- what you cast, never for procs (weapon enchants, trinket procs), and kept only if it started a
-- GCD. Off-GCD ones (Heroic Strike, trinkets, potions) never do, so they never show.
--
-- There is no list of spells or GCD lengths: the game's own "Global Cooldown" spell (61304) has
-- the GCD as its cooldown, so a class's shorter GCD, or anything speeding it up, is already in
-- it. A press started the GCD if, the frame after it was sent, a GCD is running that no earlier
-- press took.
--
-- Forever has Midnight's combat restrictions: in combat a cooldown's start and duration can be
-- secret values, which addon code can't compare or do sums with. Its `isActive` stays a plain
-- boolean. So this uses the numbers when they're plain, and otherwise tells GCDs apart by watching
-- `isActive` go off between them, timing each GCD by the clock. `/bl gcd probe` shows what this
-- client gives.
--
-- `/bl gcd` unlocks it to drag and locks it again; `/bl gcd reset|hide|show|probe`. The position
-- is saved in `BloodLegionGCDDB`.

local GCD_SPELL = 61304
local SECONDS = 8 -- how far back the timeline reaches
local WIDTH, HEIGHT = 320, 40
local ICON = 28
local BAR = 4
local PER_SECOND = WIDTH / SECONDS
local POOL = SECONDS * 2 + 2 -- more GCDs than can fit, at the shortest GCD

-- Repeating attacks are sent too, but are no press.
local AUTO = { [6603] = true, [75] = true, [5019] = true } -- Attack, Auto Shot, Shoot

local function isSecret(value)
	return issecretvalue ~= nil and issecretvalue(value) == true
end

local function spellInfo(id)
	if C_Spell and C_Spell.GetSpellInfo then
		local info = C_Spell.GetSpellInfo(id)
		if info then
			return info.name, info.iconID
		end
	elseif GetSpellInfo then
		local name, _, icon = GetSpellInfo(id)
		return name, icon
	end
end

-- Whether a GCD is running, and its start and duration when they aren't secret.
local function gcd()
	if C_Spell and C_Spell.GetSpellCooldown then
		local cd = C_Spell.GetSpellCooldown(GCD_SPELL)
		if not cd then
			return false
		end
		local start, duration = cd.startTime, cd.duration
		if start and duration and not isSecret(start) and not isSecret(duration) then
			return duration > 0, start, duration
		end
		return not isSecret(cd.isActive) and cd.isActive == true
	elseif GetSpellCooldown then
		local start, duration = GetSpellCooldown(GCD_SPELL)
		return (duration or 0) > 0, start, duration
	end
	return false
end

-- The frame.

local frame = CreateFrame("Frame", "BloodLegionGCDFrame", UIParent)
frame:SetSize(WIDTH, HEIGHT)
frame:SetClipsChildren(true) -- marks slide out past the left edge
frame:SetClampedToScreen(true)
frame:SetMovable(true)
frame:RegisterForDrag("LeftButton")
frame:SetScript("OnDragStart", frame.StartMoving)
frame:SetScript("OnDragStop", function(self)
	self:StopMovingOrSizing()
	local point, _, _, x, y = self:GetPoint()
	BloodLegionGCDDB.point, BloodLegionGCDDB.x, BloodLegionGCDDB.y = point, x, y
end)

local track = frame:CreateTexture(nil, "BACKGROUND")
track:SetAllPoints()
track:SetColorTexture(0, 0, 0, 0.35)

-- Shown only while unlocked, so there is something to grab.
local handle = frame:CreateTexture(nil, "BORDER")
handle:SetAllPoints()
handle:SetColorTexture(0.77, 0.12, 0.23, 0.35)

-- Now: the right edge.
local nowLine = frame:CreateTexture(nil, "OVERLAY")
nowLine:SetPoint("TOPRIGHT")
nowLine:SetPoint("BOTTOMRIGHT")
nowLine:SetWidth(2)
nowLine:SetColorTexture(1, 1, 1, 0.8)

-- A second's tick every second, faint, so gaps can be read.
for s = 1, SECONDS - 1 do
	local tick = frame:CreateTexture(nil, "BORDER")
	tick:SetPoint("BOTTOMRIGHT", frame, "BOTTOMRIGHT", -s * PER_SECOND, 0)
	tick:SetSize(1, 6)
	tick:SetColorTexture(1, 1, 1, 0.25)
end

-- The pool of marks: an icon where the GCD began, and a bar as long as it ran.
local marks = {}
for i = 1, POOL do
	local mark = CreateFrame("Frame", nil, frame)
	mark:SetSize(ICON, HEIGHT)
	mark.bar = mark:CreateTexture(nil, "ARTWORK")
	mark.bar:SetPoint("BOTTOMLEFT", frame, "BOTTOMLEFT", 0, 0)
	mark.bar:SetHeight(BAR)
	mark.bar:SetColorTexture(0.77, 0.12, 0.23, 0.9)
	mark.border = mark:CreateTexture(nil, "BACKGROUND")
	mark.border:SetSize(ICON + 2, ICON + 2)
	mark.border:SetColorTexture(0, 0, 0, 1)
	mark.icon = mark:CreateTexture(nil, "ARTWORK")
	mark.icon:SetSize(ICON, ICON)
	mark.icon:SetTexCoord(0.07, 0.93, 0.07, 0.93) -- trims the stock icon border
	mark.border:SetPoint("CENTER", mark.icon, "CENTER")
	mark:Hide()
	marks[i] = mark
end

-- The GCDs, newest first: { icon, start, ends (nil while running), cast, failed }.

local gcds = {}
local byCast = {} -- castGUID -> GCD, to grey it if it fails
local current -- the GCD running now
local claimedStart -- its start, when it isn't secret
local active = false -- whether a GCD was running when last looked

local function forget(entry)
	if entry.cast then
		byCast[entry.cast] = nil
	end
end

local function draw(time)
	local left = time - SECONDS
	local shown = 0
	for i = #gcds, 1, -1 do
		local entry = gcds[i]
		if (entry.ends or time) < left then
			forget(entry)
			table.remove(gcds, i)
		end
	end
	for _, entry in ipairs(gcds) do
		shown = shown + 1
		local mark = marks[shown]
		if not mark then
			break
		end
		local x = WIDTH - (time - entry.start) * PER_SECOND
		-- A running GCD's bar reaches now (with plain numbers its end is known, but still ahead).
		local barEnd = WIDTH - (time - math.min(entry.ends or time, time)) * PER_SECOND
		local barStart = math.max(x, 0)
		mark.icon:ClearAllPoints()
		mark.icon:SetPoint("BOTTOMLEFT", frame, "BOTTOMLEFT", x, BAR + 2)
		mark.icon:SetTexture(entry.icon)
		mark.icon:SetDesaturated(entry.failed or false)
		mark.bar:ClearAllPoints()
		mark.bar:SetPoint("BOTTOMLEFT", frame, "BOTTOMLEFT", barStart, 0)
		mark.bar:SetWidth(math.max(barEnd - barStart, 1))
		mark.bar:SetDesaturated(entry.failed or false)
		-- Icons fade as they near the left edge, where they slide out.
		mark.icon:SetAlpha(math.min(1, math.max(0, (x + ICON) / ICON)))
		mark:Show()
	end
	for i = shown + 1, POOL do
		marks[i]:Hide()
	end
end

-- Each frame: close the running GCD when it ends, and scroll.
frame:SetScript("OnUpdate", function()
	local time = GetTime()
	local running = gcd()
	if not running and active and current then
		current.ends = current.ends or time
		current, claimedStart = nil, nil
	end
	active = running
	draw(time)
end)

-- Whether the spell's own cooldown is the GCD right now: true for a GCD spell just cast, false
-- for an off-GCD one (and for one with a longer cooldown of its own); nil when secret.
local function onGcd(spellID)
	if not (C_Spell and C_Spell.GetSpellCooldown) then
		return nil
	end
	local cd = C_Spell.GetSpellCooldown(spellID)
	if cd and cd.isOnGCD ~= nil and not isSecret(cd.isOnGCD) then
		return cd.isOnGCD == true
	end
end

-- The shortest GCD there is (energy classes, haste), less a little: a GCD can't follow one that
-- started more recently.
local SHORTEST = 0.9

local function decide(entry)
	local running, start, duration = gcd()
	if not running then
		return
	end
	-- With plain numbers a new start is a new GCD, even back to back. With secret ones, a GCD is
	-- free if none was claimed since `isActive` last went off; or, back to back (the spell queue
	-- can start the next in the frame the last ends, so `isActive` never shows off), if the last
	-- began long enough ago and this spell's cooldown is the GCD.
	local free
	if start then
		free = start ~= claimedStart
	else
		free = current == nil
			or (GetTime() - current.start >= SHORTEST and onGcd(entry.spell) == true)
	end
	if not free then
		return
	end
	local time = GetTime()
	if current then
		-- Back to back: the one before ended as this began.
		current.ends = current.ends or (start or time)
	end
	entry.start = start or time
	entry.ends = start and (start + duration) or nil
	current, claimedStart, active = entry, start, true
	table.insert(gcds, 1, entry)
	if entry.cast then
		byCast[entry.cast] = entry
	end
	while #gcds > POOL do
		forget(table.remove(gcds))
	end
end

local function sent(castGUID, spellID)
	if spellID == nil or isSecret(spellID) or AUTO[spellID] then
		return
	end
	if isSecret(castGUID) then
		castGUID = nil
	end
	local _, icon = spellInfo(spellID)
	if not icon then
		return
	end
	local entry = { spell = spellID, icon = icon, cast = castGUID }
	-- A frame later, once the client has started the GCD the press set off.
	if C_Timer and C_Timer.After then
		C_Timer.After(0, function()
			decide(entry)
		end)
	else
		decide(entry)
	end
end

local function failed(castGUID)
	local entry = castGUID and not isSecret(castGUID) and byCast[castGUID]
	if entry then
		entry.failed = true
	end
end

-- `/bl gcd probe`: what this client gives for the things above. Bind it to a macro and run it in
-- combat too, since that's when values turn secret.

local function describe(value)
	if isSecret(value) then
		return "secret"
	end
	return tostring(value)
end

local function probe(say)
	local function has(path)
		local value = _G
		for part in path:gmatch("[^.]+") do
			value = type(value) == "table" and value[part] or nil
		end
		return path .. ": " .. (value ~= nil and type(value) or "missing")
	end
	say(("Probe (%s combat, build %s):"):format(
		InCombatLockdown() and "in" or "out of",
		tostring((GetBuildInfo()))
	))
	local lines = {}
	if C_Spell and C_Spell.GetSpellCooldown then
		local cd = C_Spell.GetSpellCooldown(GCD_SPELL)
		if cd then
			lines[#lines + 1] = ("61304 cooldown: start %s, duration %s, isActive %s, isOnGCD %s"):format(
				describe(cd.startTime),
				describe(cd.duration),
				describe(cd.isActive),
				describe(cd.isOnGCD)
			)
		else
			lines[#lines + 1] = "61304 cooldown: nil"
		end
	end
	for _, path in ipairs({
		"issecretvalue",
		"C_Spell.GetSpellCooldown",
		"C_Secrets.GetSpellCooldownSecrecy",
	}) do
		lines[#lines + 1] = has(path)
	end
	lines[#lines + 1] = ("GCDs on the timeline: %d"):format(#gcds)
	for _, line in ipairs(lines) do
		DEFAULT_CHAT_FRAME:AddMessage("  " .. line)
	end
	BloodLegionGCDDB.probe = { at = time(), combat = InCombatLockdown(), lines = lines }
end

-- Lock, position, slash command.

local function place()
	frame:ClearAllPoints()
	local db = BloodLegionGCDDB
	frame:SetPoint(db.point or "CENTER", UIParent, db.point or "CENTER", db.x or 0, db.y or -180)
end

local function lock(locked)
	BloodLegionGCDDB.locked = locked
	frame:EnableMouse(not locked)
	if locked then
		handle:Hide()
	else
		handle:Show()
	end
end

local say = BloodLegion and BloodLegion.say or print

local function command(rest)
	local db = BloodLegionGCDDB
	rest = (rest or ""):lower()
	if rest == "reset" then
		db.point, db.x, db.y = nil, nil, nil
		place()
		say("GCD timeline moved back to the middle.")
	elseif rest == "hide" then
		db.hidden = true
		frame:Hide()
		say("GCD timeline hidden: /bl gcd show brings it back.")
	elseif rest == "show" then
		db.hidden = false
		frame:Show()
	elseif rest == "probe" then
		probe(say)
	else
		lock(not db.locked)
		say(db.locked and "GCD timeline locked." or "GCD timeline unlocked: drag it, then /bl gcd to lock it.")
	end
end

if BloodLegion and BloodLegion.commands then
	BloodLegion.commands.gcd = command
end

-- Events.

local events = {
	ADDON_LOADED = function(name)
		if name ~= "BloodLegion_GCD" then
			return
		end
		BloodLegionGCDDB = BloodLegionGCDDB or { locked = true }
		place()
		lock(BloodLegionGCDDB.locked ~= false)
		if BloodLegionGCDDB.hidden then
			frame:Hide()
		end
	end,
	-- Sent is the moment of the press, and only for what you cast yourself.
	UNIT_SPELLCAST_SENT = function(unit, target, castGUID, spellID)
		sent(castGUID, spellID)
	end,
	UNIT_SPELLCAST_INTERRUPTED = function(unit, castGUID)
		failed(castGUID)
	end,
	UNIT_SPELLCAST_FAILED = function(unit, castGUID)
		failed(castGUID)
	end,
}

frame:SetScript("OnEvent", function(_, event, ...)
	events[event](...)
end)
for event in pairs(events) do
	if event:sub(1, 15) == "UNIT_SPELLCAST_" then
		frame:RegisterUnitEvent(event, "player")
	else
		frame:RegisterEvent(event)
	end
end
