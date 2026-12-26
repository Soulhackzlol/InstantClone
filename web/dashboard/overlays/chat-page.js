// - Overlay > Chat: the chat overlay's editor, over the dashboard ----------------------------
const CHAT_PLATFORMS = [['twitch', 'Twitch'], ['kick', 'Kick'], ['youtube', 'YouTube'], ['tiktok', 'TikTok']];
const CHAT_COUNTS = [{key: 'percent', label: 'Percent'}, {key: 'votes', label: 'Votes'}, {key: 'both', label: 'Votes and percent'}];

// The choices drawn as what they do, here and in the Studio's chat
// settings. `call(key, value)` writes the attributes that make a button act.
const ChatChoices = (function(){
  const choice = (cls, key, value, on, inner, call, title) =>
    `<button type="button" class="${cls}${on ? ' on' : ''}" data-key="${key}" data-value="${value}" aria-pressed="${on}"`
    + `${title ? ` title="${title}"` : ''}${call(key, value)}>${inner}</button>`;
  // A small chat in the look: three lines, their platforms' colours as names.
  const mini = look => `<span class="ovc-mini" data-look="${look}" aria-hidden="true"><i></i><i></i><i></i></span>`;
  const looks = (current, call) => `<div class="ovc-looks">${window.ICOverlay.CHAT_LOOKS.map(l =>
    choice('ovc-look', 'look', l.key, l.key === current, `${mini(l.key)}<span>${l.label}</span>`, call)).join('')}</div>`;
  // Pointed at, a motion's dot does what the messages will.
  const motions = (key, list, current, call) => `<div class="ovc-chips">${list.map(m =>
    choice('ovc-chip', key, m.key, m.key === current, `<i class="ovc-move" data-move="${key}-${m.key}" aria-hidden="true"></i><span>${m.label}</span>`, call)).join('')}</div>`;
  const words = (key, list, current, call) => `<div class="ovc-chips">${list.map(o =>
    choice('ovc-chip', key, o.key, o.key === current, `<span>${o.label}</span>`, call)).join('')}</div>`;
  // `w.no_<platform>` leaves one out, so pressed means its messages show.
  const platforms = (w, call) => `<div class="ovc-plats">${CHAT_PLATFORMS.map(([id, name]) => {
    const [color, path] = window.ICOverlay.CHAT_MARKS.p[id];
    return choice('ovc-plat', 'no_' + id, '', !w['no_' + id],
      `<svg viewBox="0 0 24 24" aria-hidden="true" style="--pc:${color}"><path fill="currentColor" fill-rule="evenodd" d="${path}"/></svg>`, call, name)
      .replace('<button ', `<button aria-label="${name}" `);
  }).join('')}</div>`;
  return {mini, looks, motions, words, platforms};
})();

// The editor is a page of its own (web/chat-editor/), in a frame over the
// dashboard, as the Studio is: it draws with the overlay's own code and
// styles. There only while one is open. Something it opened in the
// Integrations tab hides it, and closing that brings it back (resume); not
// back in a while, it is let go, unless it has changes to save.
const ChatPage = (function(){
  const LET_GO_MS = 2 * 60 * 1000;
  let modal = null, frame = null, letGoT = 0;
  const editor = () => frame && frame.contentWindow && frame.contentWindow.ChatEditor;
  const showing = () => !!frame && !modal.hidden;
  const dirty = () => !!editor() && editor().isDirty();
  function start(query){
    if (!modal){
      modal = document.createElement('div');
      modal.className = 'st-modal ovc-modal';
      modal.hidden = true;
      modal.innerHTML = '<div class="st-modal-card" role="dialog" aria-modal="true"></div>';
      // The keys are the editor's: a click on its rim leaves them there.
      modal.addEventListener('pointerdown', e => { e.preventDefault(); if (frame) frame.focus(); });
    }
    clearTimeout(letGoT);
    frame = document.createElement('iframe');
    frame.title = tr('Chat overlay');
    frame.src = '/chat-editor?' + query;
    modal.firstChild.setAttribute('aria-label', frame.title);
    modal.firstChild.replaceChildren(frame);
    frame.addEventListener('load', () => showing() && frame.focus(), {once: true});
    showDialog(modal);
  }
  // One left with changes to save, out of the way in another tab, first.
  async function open(slug){
    if (dirty() && editor().slug() === slug) return resume();
    if (dirty() && !(await editor().mayLeave())) return;
    start('open=' + encodeURIComponent(slug));
  }
  // A new one, step by step: from this page, or the OBS tab's button.
  async function create(){
    if (dirty() && !(await editor().mayLeave())) return;
    start('new');
  }
  // (Gone from the page once the window has faded.)
  function drop(){
    clearTimeout(letGoT);
    const was = frame;
    frame = null;
    setTimeout(() => was && was.remove(), 300);
  }
  // Back to the list, with the one that was open picked.
  async function close(){
    const at = editor();
    if (at && !(await at.mayLeave())) return;
    const slug = at ? at.slug() : '';
    hideDialog(modal);
    drop();
    Studio.show('chat', slug);
  }
  // Out of the way, for another tab.
  function hide(){
    if (!showing()) return;
    hideDialog(modal);
    clearTimeout(letGoT);
    letGoT = setTimeout(() => dirty() || drop(), LET_GO_MS);
  }
  function resume(){
    if (!frame) return;
    clearTimeout(letGoT);
    showDialog(modal);
    if (editor()) editor().wake();
    frame.focus();
  }
  // The overlays changed in another window or in their folder.
  function filesChanged(){ if (showing() && editor()) editor().reread(); }
  // The one left with changes to save, for the list.
  const unsaved = () => dirty() ? editor().slug() : '';
  return {open, create, close, hide, resume, filesChanged, unsaved};
})();
window.ChatPage = ChatPage;   // for the editor, in its frame
