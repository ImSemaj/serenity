-- Shows Serenity's button inside mpv: Skip intro, Skip recap or Next episode.
-- Serenity says when to show it, and hears back when it's clicked or Enter is pressed.

local SHOW_FOR = 10 -- Seconds, so it doesn't sit on the picture through a long intro.
local SHOW_AGAIN_FOR = 3 -- After the mouse moves.

local label = nil
local visible_until = 0
local overlay = mp.create_osd_overlay('ass-events')
local timer = nil

local function press()
  if label then mp.commandv('script-message', 'serenity-press') end
end

local function pill(x0, y0, x1, y1)
  local r = (y1 - y0) / 2
  local k = r * 0.4477 -- Where the curve's handles sit, measured from the corner.
  return string.format(
    'm %f %f l %f %f b %f %f %f %f %f %f b %f %f %f %f %f %f l %f %f b %f %f %f %f %f %f b %f %f %f %f %f %f',
    x0 + r, y0, x1 - r, y0,
    x1 - k, y0, x1, y0 + k, x1, y0 + r, x1, y1 - k, x1 - k, y1, x1 - r, y1,
    x0 + r, y1,
    x0 + k, y1, x0, y1 - k, x0, y0 + r, x0, y0 + k, x0 + k, y0, x0 + r, y0
  )
end

local function draw()
  local w, h = mp.get_osd_size()
  if not label or not w or w == 0 or mp.get_time() > visible_until then
    overlay:remove()
    mp.set_mouse_area(0, 0, 0, 0, 'serenity-button')
    return
  end
  local size = math.max(20, h * 0.03)
  local height = size * 1.9
  local width = size * (#label * 0.5 + 5.6)
  -- Above mpv's own controls.
  local x1, y1 = w - h * 0.05, h - h * 0.15
  local x0, y0 = x1 - width, y1 - height
  overlay.res_x, overlay.res_y = w, h
  overlay.data = string.format('{\\pos(0,0)\\an7\\bord0\\shad0\\1c&HFFFFFF&\\p1}%s{\\p0}', pill(x0, y0, x1, y1))
    .. '\n' .. string.format('{\\pos(%f,%f)\\an4\\bord0\\shad0\\b1\\fs%f\\1c&H1C1610&}%s', x0 + size, (y0 + y1) / 2, size, label)
    .. '\n' .. string.format('{\\pos(%f,%f)\\an6\\bord0\\shad0\\fs%f\\1c&H6B6259&}Enter', x1 - size, (y0 + y1) / 2, size * 0.8)
  overlay:update()
  mp.set_mouse_area(x0, y0, x1, y1, 'serenity-button')
end

local function show_for(seconds)
  visible_until = math.max(visible_until, mp.get_time() + seconds)
  draw()
  if timer then timer:kill() end
  timer = mp.add_timeout(visible_until - mp.get_time() + 0.05, draw)
end

mp.set_key_bindings({ { 'mbtn_left', press, function() end }, { 'mbtn_left_dbl', 'ignore' } }, 'serenity-button', 'force')
mp.enable_key_bindings('serenity-button')
mp.set_mouse_area(0, 0, 0, 0, 'serenity-button')

-- An empty label hides it. Enter works for as long as there's a label, even once the button has faded.
mp.register_script_message('serenity-button', function(text)
  label = text ~= '' and text or nil
  visible_until = 0
  if label then
    mp.add_forced_key_binding('ENTER', 'serenity-enter', press)
    mp.add_forced_key_binding('KP_ENTER', 'serenity-kp-enter', press)
    show_for(SHOW_FOR)
  else
    mp.remove_key_binding('serenity-enter')
    mp.remove_key_binding('serenity-kp-enter')
    draw()
  end
end)

mp.observe_property('mouse-pos', 'native', function(_, mouse)
  if label and mouse and mouse.hover then show_for(SHOW_AGAIN_FOR) end
end)
mp.observe_property('osd-dimensions', 'native', draw)
