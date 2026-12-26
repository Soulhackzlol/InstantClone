// ── Global hotkeys editor (Windows only) ───────────────────────────────
// Click a capture field, press a modifier+key combo, and it commits and
// saves instantly. Chips render the current binding; recording and invalid
// states carry the whole affordance. Order here is display-only (most-used
// first) and independent of the server-side action ids.
const HOTKEY_ACTIONS = [
  ['toggle',    'Toggle delay',        'Delay on, then back to live. One key for both.'],
  ['activate',  'Activate delay',      'Switches the armed delay on.'],
  ['cut',       'Cut to live',         'Back to live. The delay stays armed for next time.'],
  ['arm',       'Arm / disarm',        'Arms your Default delay ({}). Again to disarm.'],
  ['cut_after', 'Cut after this airs', 'Cuts once viewers have seen this moment. Again to cancel.'],
  ['end_hold',  'End crash protection', 'While the reconnect screen is on air after an OBS crash, end the stream on every destination now.'],
];
// Kept for anyone who bound it already, but not offered: the reconnect
// screen already has its own End now button, and a key for it is one more
// thing to read past.
const OFFERED_ONLY_WHEN_SET = new Set(['end_hold']);
const isOffered = (action, bindings) => !OFFERED_ONLY_WHEN_SET.has(action) || !!bindings[action];
const emptyBindings = () => ({toggle:'',arm:'',activate:'',cut:'',cut_after:'',end_hold:''});
let hkBindings = emptyBindings();
let hkRec = null; // {action, el} while recording, else null
let hkWarnTimer = null;

const hkTitleOf = a => (HOTKEY_ACTIONS.find(x => x[0] === a) || [,''])[1];
// What an integration's delay step did, for the toast (its "arm" sets the
// delay rather than toggling it).
const FIRED_BY_INTEGRATION = {arm:'Set the delay', disarm:'Disarm the delay'};

// Named keys beyond letters/digits/F-keys, keyed by KeyboardEvent.code and
// mapped to the exact tokens the server's NAMED_KEYS table expects.
const HK_CODE_MAP = {
  Space:'Space', Tab:'Tab', Escape:'Esc', Enter:'Enter', NumpadEnter:'Enter', Backspace:'Backspace',
  ArrowLeft:'Left', ArrowRight:'Right', ArrowUp:'Up', ArrowDown:'Down',
  PageUp:'PageUp', PageDown:'PageDown', End:'End', Home:'Home', Insert:'Insert', Delete:'Delete',
  NumpadMultiply:'NumMultiply', NumpadAdd:'NumAdd', NumpadSubtract:'NumSubtract',
  NumpadDecimal:'NumDecimal', NumpadDivide:'NumDivide',
};
// Physical-key name from a KeyboardEvent.code, mirroring the server's
// key_to_vk: letters, digits, F1-F24, numpad and the nav cluster.
// Modifiers and everything else -> null.
function hkMainKey(code){
  let m;
  if ((m = /^Key([A-Z])$/.exec(code))) return m[1];
  if ((m = /^Digit([0-9])$/.exec(code))) return m[1];
  if ((m = /^Numpad([0-9])$/.exec(code))) return 'Numpad' + m[1];
  if ((m = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code))) return 'F' + m[1];
  return HK_CODE_MAP[code] || null;
}
// Fixed modifier order matches the server's canonical form.
function hkMods(e){
  const m = [];
  if (e.ctrlKey) m.push('Ctrl');
  if (e.altKey) m.push('Alt');
  if (e.shiftKey) m.push('Shift');
  if (e.metaKey) m.push('Win');
  return m;
}

function hkSetWarn(msg){
  const w = $('hk-warn'); if (!w) return;
  w.textContent = msg || '';
  clearTimeout(hkWarnTimer);
  if (msg) hkWarnTimer = setTimeout(() => { if ($('hk-warn')) $('hk-warn').textContent = ''; }, 4000);
}

// Paint a capture field: chips for a bound combo, a cue when unbound.
function hkRenderCapture(el, action){
  const combo = hkBindings[action] || '';
  el.classList.remove('recording','invalid');
  if (!combo){
    el.classList.add('empty');
    el.innerHTML = '<span class="hk-cue">Click to set</span>';
    el.setAttribute('aria-label', hkTitleOf(action) + ': no hotkey set, click to set one');
    return;
  }
  el.classList.remove('empty');
  const parts = combo.split('+');
  el.innerHTML = parts.map(p =>
    `<span class="hk-chip">${escAttr(p)}</span>`).join('<span class="hk-sep">+</span>');
  el.setAttribute('aria-label', hkTitleOf(action) + ': ' + parts.join(' ') + ', click to change');
}

// The table both lists share: one row an action, a keyboard field and a MIDI
// one. Built again only when the actions offered change, so a field being
// recorded or a chip on show is never replaced under the user.
function ctlRenderRows(){
  const rows = $('ctl-rows');
  const offered = HOTKEY_ACTIONS.filter(([action]) => isOffered(action, hkBindings) || isOffered(action, midiBindings));
  const key = [...offered.map(([action]) => action), lastConfig && lastConfig.auto_arm_delay_ms].join();
  if (rows.dataset.actions === key) return;
  if (hkRec) hkCancelRecording();
  rows.dataset.actions = key;
  const defaultDelay = fmtDelay((lastConfig && lastConfig.auto_arm_delay_ms) || 15000);
  rows.replaceChildren(...offered.map(([action, title, sub]) => {
    const row = document.createElement('div');
    row.className = 'ctl-row';
    const text = document.createElement('div');
    text.className = 'set-t';
    text.innerHTML = `<b>${escAttr(title)}</b><span>${escAttr(sub.replace('{}', defaultDelay))}</span>`
      + `<span class="hk-flag" data-flag="${escAttr(action)}">`
      + `<i aria-hidden="true">&#9888;</i> Another app owns this combo. Pick a different one</span>`;
    const keys = ctlField('keys', action, `Clear ${title} hotkey`,
      cap => { if (!hkRec) hkStartRecording(action, cap); }, cap => hkSaveBinding(action, '', cap));
    const midi = ctlField('midi', action, `Clear ${title} MIDI mapping`,
      () => midiToggleLearn(action), () => midiClear(action));
    midi.classList.add('ctl-midi');
    row.append(text, keys, midi);
    return row;
  }));
}
// One field and the x inside it that empties it.
function ctlField(kind, action, clearLabel, onPress, onClear){
  const field = document.createElement('div');
  field.className = 'ctl-field';
  field.dataset.kind = kind;
  const cap = document.createElement('div');
  cap.className = 'hk-capture';
  cap.dataset.action = action;
  cap.setAttribute('role', 'button');
  cap.setAttribute('tabindex', '0');
  cap.addEventListener('click', () => onPress(cap));
  cap.addEventListener('keydown', e => {
    // Once a hotkey records, its capture-phase handler owns every key.
    if (hkRec) return;
    if (e.key === 'Enter' || e.key === ' '){ e.preventDefault(); onPress(cap); }
    if (e.key === 'Escape' && midiLearnAction === action) midiCancelLearn();
  });
  const clear = document.createElement('button');
  clear.className = 'hk-clear idle';
  clear.type = 'button';
  clear.textContent = '×';
  clear.title = clearLabel;
  clear.setAttribute('aria-label', clearLabel);
  clear.addEventListener('click', () => onClear(cap));
  field.append(cap, clear);
  return field;
}
const ctlFields = kind => $$(`#ctl-rows .ctl-field[data-kind="${kind}"] .hk-capture`);
const ctlFieldOf = (kind, action) => [...ctlFields(kind)].find(cap => cap.dataset.action === action);
const showClear = (cap, on) => cap.nextElementSibling.classList.toggle('idle', !on);

function hkRenderList(){
  ctlRenderRows();
  ctlFields('keys').forEach(cap => {
    // The one being recorded shows the keys held, not what is saved.
    if (!hkRec || hkRec.el !== cap) hkRenderCapture(cap, cap.dataset.action);
    showClear(cap, hkBindings[cap.dataset.action]);
  });
  hkApplyConflicts(hkConflicts);
}

// The last hotkey / MIDI press the backend saw, by sequence number so a
// repeat of the same action still reads as a new event. The first sighting
// after a page load is only recorded, never announced - it may be minutes
// old, and a toast for it would be a lie about what just happened.
let lastFiredSeq = null;
function showFiredAction(fired){
  if (!fired || typeof fired.seq !== 'number') return;
  if (lastFiredSeq === null){ lastFiredSeq = fired.seq; return; }
  if (fired.seq === lastFiredSeq) return;
  // The counter restarts with the process, so a lower number means the app
  // was restarted under us - adopt it silently rather than announcing an
  // action from before the restart.
  if (fired.seq < lastFiredSeq){ lastFiredSeq = fired.seq; return; }
  lastFiredSeq = fired.seq;
  const via = {midi:'MIDI', integration:'Integration', tray:'Tray menu', 'phone deck':'Phone deck'}[fired.source] || 'Hotkey';
  const what = (fired.source === 'integration' && FIRED_BY_INTEGRATION[fired.action]) || hkTitleOf(fired.action) || fired.action;
  const label = `${via} · ${what}`;
  toast(fired.problem ? `${label}: ${fired.problem}` : label, fired.problem ? 'err' : 'ok');
  // A tray pick or a phone key is no binding: nothing in the list to light up.
  if (fired.source === 'tray' || fired.source === 'phone deck') return;
  const cap = ctlFieldOf(fired.source === 'midi' ? 'midi' : 'keys', fired.action);
  if (!cap) return;
  const cls = fired.problem ? 'fired-bad' : 'fired';
  cap.classList.remove('fired','fired-bad');
  void cap.offsetWidth;  // restart the animation on a repeat press
  cap.classList.add(cls);
  setTimeout(() => cap.classList.remove(cls), 950);
}

// Bindings Windows refused to register, from the /state tick. Touches only
// the flag + the field's border, never the field's contents, so a conflict
// arriving mid-recording cannot interrupt what the user is typing.
let hkConflicts = [];
function hkApplyConflicts(list){
  const next = Array.isArray(list) ? list : [];
  // /state ticks once a second whether or not anyone is looking at this
  // section; nothing to do unless the set actually moved.
  if (next.join(',') === hkConflicts.join(',') && $$('#ctl-rows .hk-flag.on').length === next.length) return;
  hkConflicts = next;
  $$('#ctl-rows .hk-flag').forEach(f => f.classList.toggle('on', hkConflicts.includes(f.dataset.flag)));
  ctlFields('keys').forEach(c =>
    c.classList.toggle('conflict', hkConflicts.includes(c.dataset.action)));
}

// Global hotkeys have to stand down while we record: Windows hands a
// registered combo to us instead of to the browser, so the field would never
// see the keypress and the action would fire instead of being rebound.
function hkCaptureMode(on){
  try { fetch('/hotkeys/capture', {method:'POST', body:new URLSearchParams({on: on ? '1' : '0'})}); }
  catch(e){}
}

function hkStartRecording(action, el){
  if (hkRec) hkCancelRecording();
  hkCaptureMode(true);
  hkRec = {action, el};
  el.classList.remove('empty');
  el.classList.add('recording');
  el.innerHTML = '<span class="hk-cue">Press keys&hellip;</span>';
  el.focus();
  hkSetWarn('');
  document.addEventListener('keydown', hkOnKeydown, true);
  el.addEventListener('blur', hkOnBlur);
}

function hkStopRecording(){
  document.removeEventListener('keydown', hkOnKeydown, true);
  if (hkRec) hkRec.el.removeEventListener('blur', hkOnBlur);
  hkRec = null;
  hkCaptureMode(false);
}

function hkCancelRecording(){
  if (!hkRec) return;
  const {action, el} = hkRec;
  hkStopRecording();
  hkRenderCapture(el, action);
}

function hkOnBlur(){ if (hkRec) hkCancelRecording(); }

function hkFlashInvalid(msg){
  if (!hkRec) return;
  const el = hkRec.el;
  el.classList.add('invalid');
  setTimeout(() => el && el.classList.remove('invalid'), 340);
  hkSetWarn(msg);
}

// Combos that almost certainly mean something else somewhere. A global
// hotkey is taken from every other app on the machine, so binding Ctrl+V
// means paste stops working everywhere until InstantClone quits - the same
// surprise as recording a bound combo, one step further out. We still bind
// it (it is their machine) but we say so.
function hkCommonShortcut(mods, key){
  return mods.length === 1 && mods[0] === 'Ctrl' && /^[A-Z0-9]$/.test(key);
}

function hkOnKeydown(e){
  if (!hkRec) return;
  e.preventDefault(); e.stopPropagation();
  if (e.key === 'Escape'){ hkCancelRecording(); return; }
  if (e.key === 'Backspace' || e.key === 'Delete'){
    const {action, el} = hkRec; hkStopRecording(); hkSaveBinding(action, '', el); return;
  }
  const mods = hkMods(e);
  const key = hkMainKey(e.code);
  if (!key){
    // Modifiers only so far: live preview of what's held.
    const cue = mods.length ? mods.join(' + ') + ' + &hellip;' : 'Press keys&hellip;';
    hkRec.el.innerHTML = `<span class="hk-cue">${cue}</span>`;
    return;
  }
  if (mods.length === 0){ hkFlashInvalid('Add Ctrl, Alt, Shift or Win: a bare key would fire by accident'); return; }
  const combo = mods.concat(key).join('+');
  // One combo, one action - the same rule the server enforces and the MIDI
  // side follows. Taking it from the other action is what the user just
  // asked for; refusing would leave them to go and clear it by hand first.
  const dup = Object.keys(hkBindings).find(a => a !== hkRec.action && hkBindings[a] === combo);
  if (hkCommonShortcut(mods, key)){
    hkSetWarn(combo + ' is a common shortcut. While InstantClone runs, other apps stop receiving it.');
  }
  const {action, el} = hkRec;
  hkStopRecording();
  if (dup){
    hkBindings[dup] = '';
    hkRenderList();
    hkSaveBinding(action, combo, el, hkTitleOf(dup));
    return;
  }
  hkSaveBinding(action, combo, el);
}

// Persist one binding. Optimistic: paint it, then POST. On failure, resync
// from the server so the UI never lies about what is actually bound.
// A save that failed has painted what the app doesn't hold, and what the app
// sends back is what it sent last: repaint it even so.
function reloadBindings(key){
  seenData.delete(key);
  return loadConfig();
}
async function hkSaveBinding(action, combo, el, movedOff){
  hkBindings[action] = combo;
  hkRenderCapture(el, action);
  showClear(el, combo);
  // The new combo has not been through RegisterHotKey yet; the next /state
  // tick says whether it took. Until then, do not keep flagging the old one.
  hkApplyConflicts(hkConflicts.filter(a => a !== action));
  const body = new URLSearchParams(); body.set('hotkey.' + action, combo);
  const r = await postAction('/config', body);
  if (r.ok){
    toast(combo
      ? `${hkTitleOf(action)}: ${combo}` + (movedOff ? ` (moved off ${movedOff})` : '')
      : `${hkTitleOf(action)} hotkey cleared`, 'ok');
  } else {
    toastFailure("Couldn't save the hotkey", r);
    await reloadBindings('hotkeys');
  }
}

