/**
 * English copy（ADR-020 §3.1）。键集合必须与 `zh.ts` 完全一致——开发构建启动时会比对，
 * 缺一条就是一条 error。
 *
 * 英文一律改写成**不依赖单复数**的句式（`Done ({n})` 而不是 `{n} task(s)`）：
 * `t()` 只做占位符替换，不做复数规则，为这一点引一套消息语法不划算（ADR-020 §3.1）。
 */
export const en: Record<string, string> = {
  'app.title': 'Prismbar',

  'common.minute': 'min',
  'common.second': 's',
  'common.count': 'rounds',
  'common.switch.on': 'On',
  'common.switch.off': 'Off',

  'phase.focus': 'Focus',
  'phase.short': 'Short break',
  'phase.long': 'Long break',

  'format.duration.hms': '{h}h {m}m {s}s',
  'format.duration.ms': '{m}m {s}s',
  'format.span.underMinute': 'under 1m',
  'format.span.days': '{d}d {h}h',
  'format.span.hours': '{h}h {m}m',
  'format.span.minutes': '{m}m',
  'format.months.short': 'Jan,Feb,Mar,Apr,May,Jun,Jul,Aug,Sep,Oct,Nov,Dec',
  'format.moment.full': '{mon} {d}, {y} {time}',
  'format.moment.short': '{mon} {d}, {time}',
  'format.moment.shortYear': '{mon} {d}, {y}, {time}',

  'panel.close': 'Hide panel (Esc)',
  'panel.closeAria': 'Hide panel',
  'panel.tab.mine': 'More',
  'panel.empty': 'No page here',
  'panel.back': '← More',

  'panel.mine.heading': 'Modules',
  'panel.mine.builtin': 'Built-in',
  'panel.mine.gripAria': 'Drag to reorder {name}',
  'panel.mine.gripPinned': 'Its bar is pinned to the outer edge, so it stays last',
  'panel.mine.grip': 'Drag to reorder',
  'panel.mine.orderFailed': "Couldn't save the new order; the list is unchanged.",
  'panel.mine.reorderNote':
    "Drag the handle on the left to reorder. It changes this list and the tab bar only — the bars on screen don't move, and the outermost bar always stays last.",
  'panel.mine.chevNote': '“›” means the row opens that module’s settings; its run page is on the tab bar.',
  'panel.mine.quit': 'Quit Prismbar',

  'panel.autostart.devOnly': ' (unavailable in a dev build)',
  'panel.hotkey.capturing': 'Press the new combination… (Esc cancels)',
  'panel.hotkey.unset': 'Not set',
  'panel.hotkey.cancel': 'Cancel',
  'panel.hotkey.change': 'Change',
  'panel.hotkey.disable': 'Turn off',
  'panel.hotkey.occupied':
    "Another program holds this combination, so it won't fire. Pick another one, or free it first.",
  'panel.hotkey.needModifier': 'The combination needs Ctrl, Alt or Win',
  'panel.scale.ruler': '10 vpx ≈ {px} physical px',
  'panel.scale.tooThin': 'Below 0.8 the bars get close to 1 physical pixel and may be hard to see.',
  'panel.area.monitor': 'Whole screen',
  'panel.area.work': 'Work area',
  'panel.width.default': 'Default',

  'panel.facts.phase': 'Phase',
  'panel.facts.elapsed': 'Elapsed',
  'panel.facts.today': 'Today',
  'panel.facts.todayValue': '{n} done',
  'panel.timer.start': 'Start',
  'panel.timer.pause': 'Pause',
  'panel.timer.stop': 'End',

  'panel.language.label': 'Language',
  'panel.language.note':
    'Follows the system language on first launch; once you pick one here, that choice wins.',

  'module.timer.name': 'Pomodoro',
  'module.timer.summary':
    'Focus, short break and long break in a loop; the eye reminder rides on the pomodoro rhythm',
  'module.todo.name': 'To-dos',
  'module.todo.summary': 'Order is priority; finishing moves an item to history, restorable anytime',
  'module.clock.name': 'Timers',
  'module.clock.summary':
    "One item, one period; leave the period empty for no deadline — then it can't go on the bar",
  'module.calc.name': 'Calculator',
  'module.calc.summary':
    'Arbitrary-precision arithmetic with nested parentheses; inexact results are marked as rounded',
  'module.tools.name': 'Toolbox',
  'module.tools.summary':
    'Color picker, screenshots, recording; open a card, more tools still fit, and none take a bar',
  'module.prefs.name': 'App settings',
  'module.prefs.summary': 'Virtual pixels, bar widths, launch at startup; the outermost bar is this one',

  'timer.focus.label': 'Focus',
  'timer.focus.note': '1–120 minutes.',
  'timer.shortBreak.label': 'Short break',
  'timer.shortBreak.note': '1–120 minutes.',
  'timer.longBreakEvery.label': 'Long break every',
  'timer.longBreakEvery.note':
    "A long break comes after this many completed focus rounds (1–12). Skipped rounds don't count.",
  'timer.longBreak.label': 'Long break',
  'timer.longBreak.note': '1–120 minutes.',
  'timer.autoStart.label': 'Auto-start the next round after a break',
  'timer.autoStart.note':
    'Off: a finished break stops and waits for you to start the next pomodoro. On: one round follows another. Ending focus into a break is unaffected.',
  'timer.eye.label': 'Eye reminder',
  'timer.eye.template':
    'Every {0} pomodoros, when the break starts the screen dims: look far away for {1} seconds',
  'timer.eye.note':
    '“Look far away for 20 seconds” is the 20-20-20 advice; the second number is how long the screen stays dim (3–120 s). Set the first number to 0 to turn it off. It fires when a focus round completes and the break begins; skipping or ending early does not count.',
  'timer.maskUnlockable.label': 'Allow ending the screen dim early',
  'timer.maskUnlockable.note': 'When off, you can only wait: the dim clears on its own.',
  'timer.maskUnlockAfter.label': 'Earliest end after',
  'timer.maskUnlockAfter.note':
    'The “End early” button unlocks this many seconds after the dim appears; 0 means immediately.',
  'timer.pageNote':
    'Changes apply to the next round; the round in progress keeps its length. Sound and snooze are not implemented yet.',

  'prefs.scale.label': 'Virtual pixel',
  'prefs.scale.note':
    'Density of the whole UI. Bar thickness and panel spacing and font sizes scale with it; the panel never shrinks below 1×, only grows.',
  'prefs.tick.label': 'Tick width',
  'prefs.tick.note':
    'Thickness of the “0” and “full” ticks at both ends of a bar; the window size does not change.',
  'prefs.guard.label': 'Edge bar width',
  'prefs.guard.note':
    'This bar itself. Widen it until the content bars are fully visible — it covers the pixels the screen edge hides, and each edge keeps its own value. 0 hides this bar; this page then lives under More → App settings.',
  'prefs.area.label': 'Bar sits against',
  'prefs.area.note':
    "Whole screen: the bar hugs the physical edge, on top of the taskbar if that's what's there. Work area: the bar clears the taskbar — and dragging can't put it back on the taskbar.",
  'prefs.autostart.label': 'Launch at startup',
  'prefs.autostart.note': 'Start Prismbar when Windows starts. Unavailable in dev builds.',
  'prefs.hotkey.label': 'Screenshot shortcut',
  'prefs.hotkey.note':
    'Press this anywhere to start a region screenshot; no need to open the panel first. Click Change and press the new combination — it needs at least one of Ctrl, Alt or Win. Turn off releases the keys entirely.',
  'prefs.topmost.label': 'Always on top',
  'prefs.topmost.note':
    'Normal windows cannot cover the bar. Exclusive-fullscreen apps and UAC screens sit above any window — a Windows limitation.',
  'prefs.version.label': 'Version',
  'prefs.pageNote':
    'This page only covers the shell itself. Modules are under More; Quit is at the bottom of that page.',

  'todo.placeholder': 'What needs doing',
  'todo.add': 'Add',
  'todo.note': 'New items go to the end; press ⇧ on a row to promote it.',
  'todo.loadFailed': "Couldn't load to-dos",
  'todo.saveFailed': "Couldn't save to-dos",
  'todo.pin': 'Move to top',
  'todo.edit': 'Click to edit',
  'todo.done': 'Mark done',
  'todo.remove': 'Delete',
  'todo.empty': 'No to-dos yet — add one above.',
  'todo.history': 'Done ({n})',
  'todo.historyEmpty': 'Nothing done yet.',
  'todo.restore': 'Restore to the end of the list',
  'todo.dropDone': 'Delete from history',
  'todo.clear': 'Clear history',
  'todo.clearConfirm': 'Clear history? Click again',

  'clock.unit.second': 'sec',
  'clock.unit.minute': 'min',
  'clock.unit.hour': 'hr',
  'clock.unit.day': 'day',
  'clock.unit.month': 'month',
  'clock.unit.year': 'year',
  'clock.titlePlaceholder': 'What are you timing',
  'clock.countPlaceholder': 'blank',
  'clock.add': 'Add',
  'clock.loadFailed': "Couldn't load timers",
  'clock.saveFailed': "Couldn't save timers",
  'clock.periodBad':
    'The period must be a positive number (decimals such as 1.5 are fine), or leave it empty for no deadline',
  'clock.periodMax': 'A period can be at most ten years',
  'clock.periodMin': 'A period must be at least 1 second',
  'clock.titleRequired': "The title can't be empty",
  'clock.target': 'Due · {time} (from now)',
  'clock.noPeriod': "No period: only elapsed time is shown, and it can't go on the bar",
  'clock.periodHint': 'The period must be a positive number; decimals such as 1.5 are fine',
  'clock.cardWithPeriod': 'Due {target} · period {period}',
  'clock.cardNoEnd': 'Since {start} · no deadline',
  'clock.restart': 'Restart: move the deadline to now + period',
  'clock.edit': 'Edit title and period',
  'clock.toBar': 'On bar',
  'clock.toBarDisabled': "No period, no deadline — there's no ratio to draw",
  'clock.toBarTitle': "Show this item's progress on the bar",
  'clock.remove': 'Delete',
  'clock.editHint': 'Changing the period restarts the round from now; an empty period means no deadline.',
  'clock.save': 'Save',
  'clock.empty': 'No timers yet — add one above.',
  'clock.footer':
    'The bar draws elapsed ÷ period; once past the deadline it fills and turns red, and only one item is on the bar at a time. An item without a period has no deadline and cannot go on the bar.',
  'clock.readingElapsed': 'Elapsed {span}',
  'clock.readingLeft': '{span} left',

  'calc.placeholder': '1 + 2 × (3 − 4)',
  'calc.exact': 'Exact',
  'calc.rounded': 'Not exact — rounded to {n} decimal places',
  'calc.help':
    'After =, a character key starts a new expression; C clears. × ÷ − equal * / -, and parentheses nest.',
  'calc.err.divZero': 'Cannot divide by zero',
  'calc.err.parens': 'Unbalanced parentheses',
  'calc.err.empty': 'The expression is empty',
  'calc.err.notDigit': 'Character {n} is not a digit',
  'calc.err.unknownChar': 'Unexpected character at {n}: “{char}”',
  'calc.err.unparsable': "Cannot parse the expression",

  'tools.color.name': 'Color picker',
  'tools.color.summary': 'Eyedropper for screen colors, plus 26 famous colors',
  'tools.shot.name': 'Screenshot',
  'tools.shot.summary': 'Select a region and pin it on screen: drag, copy, save as PNG',
  'tools.record.name': 'Screen recording',
  'tools.record.summary':
    "Region selection only: recording itself isn't built yet (frames must be captured, then encoded to MP4)",
  'tools.notReady': 'To do',
  'tools.openFailed': "Can't open: {reason}",
  'tools.shotFailed': 'Screenshot failed: {reason}',
  'tools.pinned': 'Pinned on screen: {w} × {h}. Hover it to copy, save or close.',
  'tools.recordRegion':
    "Region selected: {w} × {h}. Recording isn't built yet, so only the selection was captured.",
  'tools.hotkey.loading': 'Reading the shortcut…',
  'tools.hotkey.unset': 'No screenshot shortcut; set one under More → App settings.',
  'tools.hotkey.on': 'Region screenshot: {label} (no need to open the panel)',
  'tools.hotkey.occupied': 'Region screenshot: {label} is held by another program and will not fire',
  'tools.footer':
    'Color picking has its own window; screenshot and recording start a region selection right on screen. Tools take no bar and never interrupt the timer.',

  'color.title': 'Color picker',
  'color.feedInitial':
    'Click a swatch to select it and copy its HEX; the eyedropper picks anywhere on screen.',
  'color.copyFailed': 'Copy failed: {reason}',
  'color.copiedNamed': 'Copied {hex} · {name}',
  'color.pickingHint': 'Move to the target and left-click to pick; right-click or Esc cancels.',
  'color.pickFailed': "Couldn't start picking: {reason}",
  'color.copied': 'Copied {hex}',
  'color.pickedFromScreen': 'Picked from screen',
  'color.picked': 'Picked {hex} and copied it',
  'color.cancelled': 'Picking cancelled; nothing changed.',
  'color.pipette': 'Pick with eyedropper',
  'color.picking': 'Picking…',
  'color.copyHex': 'Copy HEX',
  'color.footer':
    'All values are sRGB: what you pick is the composited sRGB value, so HDR and wide-gamut screens may differ slightly.',

  'overlay.shot.drag': 'Drag to select the area to capture · right-click or Esc cancels',
  'overlay.shot.confirm': 'Enter or double-click to confirm · drag a new rectangle to start over · Esc cancels',
  'overlay.record.drag': 'Drag to select the area to record · right-click or Esc cancels',
  'overlay.record.confirm':
    'Enter or double-click to confirm · drag a new rectangle to start over · Esc cancels',

  'mask.lead':
    'Look up and focus on something at least 6 meters away for at least 20 seconds (the 20-20-20 guideline).',
  'mask.note':
    'This full-screen dim clears itself — that is the eye reminder. The break continues afterwards; rest until the next pomodoro starts. Its length is the second field under Eye reminder.',
  'mask.dismissLocked': 'Ending early is not allowed this time',
  'mask.dismissWait': 'Can end in {n}s',
  'mask.dismissNow': 'End early',

  'pin.copy': 'Copy to clipboard',
  'pin.save': 'Save as PNG',
  'pin.close': 'Close',
  'pin.readFailed': 'This image cannot be read',
  'pin.copied': 'Copied',
  'pin.copyFailed': 'Copy failed: {reason}',
  'pin.saved': 'Saved',
  'pin.saveFailed': 'Save failed: {reason}',

  'tool.close': 'Hide window',
}
