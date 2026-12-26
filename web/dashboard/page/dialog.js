// - Dialogs over the page (.ic-modal) ----------------
// Every dialog opens and closes here. On <body>: a tab's pane, once moved,
// would hold it to its own box instead of the window. While any is open the
// page behind it does not scroll.
const openDialogs = new Set();
function showDialog(el){
  if (el.parentNode !== document.body) document.body.appendChild(el);
  el.hidden = false;
  openDialogs.add(el);
  document.documentElement.classList.add('dialog-open');
  blockPage();
  // A dialog that puts the keyboard somewhere itself does it after this.
  el.tabIndex = -1;
  requestAnimationFrame(() => { if (!el.hidden && !el.contains(document.activeElement)) el.focus({preventScroll: true}); });
}
// Nothing behind a dialog, or behind the Studio, answers the keyboard: a
// Space or Enter meant for the dialog could arm a delay under it.
function blockPage(){
  const studio = $('ov-studio'), dialog = openDialogs.size > 0;
  document.querySelectorAll('.ic-app, #mini-bar').forEach(el => { el.inert = dialog || !!studio && !studio.hidden; });
  if (studio) studio.inert = dialog;
}
// Escape with a list open closes the list, not the dialog under it.
const CAN_ASK_OPEN = CSS.supports('selector(select:open)');
document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && CAN_ASK_OPEN && document.querySelector('select:open')) e.stopImmediatePropagation();
}, true);
function hideDialog(el){
  el.hidden = true;
  openDialogs.delete(el);
  document.documentElement.classList.toggle('dialog-open', openDialogs.size > 0);
  blockPage();
  liftToasts();
}
// Asks before something that can't be taken back, or not easily: true when
// they go ahead. `other` adds a second way out (its label) and answers
// 'other'. Escape, the backdrop and Cancel all mean no.
function askFirst({title, text, yes, other = '', danger = true}){
  return new Promise(answer => {
    const back = document.activeElement;
    const el = document.createElement('div');
    el.className = 'ic-modal ic-ask' + (danger ? '' : ' calm');
    el.innerHTML = `<div class="ic-modal-backdrop"></div>
      <div class="ic-modal-card" role="alertdialog" aria-modal="true" aria-labelledby="ic-ask-title" aria-describedby="ic-ask-text">
        <div class="ic-modal-head"><div class="ic-modal-title" id="ic-ask-title"></div></div>
        <div class="ic-modal-body" id="ic-ask-text"></div>
        <div class="ic-modal-foot"><button type="button" class="ic-btn ic-btn-ghost" data-say="">Cancel</button></div>
      </div>`;
    el.querySelector('.ic-modal-title').textContent = title;
    el.querySelector('.ic-modal-body').textContent = text || '';
    const foot = el.querySelector('.ic-modal-foot');
    const button = (label, say, look) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'ic-btn ' + look;
      b.dataset.say = say;
      b.textContent = label;
      foot.appendChild(b);
      return b;
    };
    if (other) button(other, 'other', 'ic-btn-ghost');
    const go = button(yes, 'yes', danger ? 'ic-btn-danger' : 'ic-btn-primary');
    const done = said => {
      document.removeEventListener('keydown', onKey, true);
      hideDialog(el);
      setTimeout(() => el.remove(), 260);
      if (back && back.isConnected) back.focus({preventScroll: true});
      answer(said === 'yes' ? true : said === 'other' ? 'other' : false);
    };
    // Before anything under it hears the key.
    const onKey = e => {
      if (e.key === 'Escape'){ e.preventDefault(); e.stopImmediatePropagation(); done(''); return; }
      if (e.key !== 'Tab') return;
      const all = [...foot.children], at = all.indexOf(document.activeElement);
      e.preventDefault();
      all[(at + (e.shiftKey ? all.length - 1 : 1)) % all.length].focus();
    };
    document.addEventListener('keydown', onKey, true);
    el.onclick = e => {
      const b = e.target.closest('[data-say]');
      if (b) done(b.dataset.say);
      else if (e.target.classList.contains('ic-modal-backdrop')) done('');
    };
    showDialog(el);
    // What can't be undone is not one Enter away.
    (danger ? foot.firstElementChild : go).focus();
  });
}
