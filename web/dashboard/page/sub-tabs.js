// - Sub-tabs (the System, Overlay, OBS and Integrations panes) -------
// The Overlay tab's pages: Studio draws the gallery and the chat overlays,
// integrations.js draws Alerts and Goals, and only reads their data while
// one of them shows.
function overlaySub(){
  const on = document.querySelector('.tab-pane[data-pane="overlay"] .sub-tab.on');
  return on ? on.dataset.subtab : 'delay';
}
function overlaySubShown(sub){
  document.querySelectorAll('[data-ovact]').forEach(el => { el.hidden = el.dataset.ovact !== sub; });
  if (sub !== 'goals' && window.ICOverlay) Studio.show(sub);
  if (window.Integrations) Integrations.stage(sub);
}
// Jump straight to System -> Access (used by the "set an ingest key" pointer
// on the OBS tab; the key control lives under Access).
function goNetworkSettings(){ showTab('system'); showSubTab('system', 'access'); }
// Sub-tabs that were renamed or merged, so a remembered tab or an old link
// still lands in the right place.
const SUBTAB_MOVED = {
  system: {behavior:'general', buffer:'general', delay:'general',
    network:'access', notifications:'help', diagnostics:'help', alerts:'help',
    crash:'extras', transition:'extras', screens:'extras'},
  overlay: {overlays:'delay'},
};
const subTabNow = (paneName, subName) => (SUBTAB_MOVED[paneName] || {})[subName] || subName;

function showSubTab(paneName, subName){
  const pane = document.querySelector(`.tab-pane[data-pane="${paneName}"]`);
  if (!pane) return;
  subName = subTabNow(paneName, subName);
  const incoming = pane.querySelector(`.sub-pane[data-subpane="${subName}"]`);
  if (!pane.hidden && incoming && incoming.hidden) $('pane-card').scrollTop = 0;
  pane.querySelectorAll('.sub-tab[data-subtab]').forEach(t => t.classList.toggle('on', t.dataset.subtab === subName));
  pane.querySelectorAll('.sub-pane').forEach(p => p.hidden = p.dataset.subpane !== subName);
  moveSubTabInd(pane);
  staggerIn(pane.querySelector(`.sub-pane[data-subpane="${subName}"]`));
  try { localStorage.setItem('ic-subtab-' + paneName, subName); } catch(e){}
  if (paneName === 'overlay') overlaySubShown(subName);
  if (paneName === 'obs') obsTabPickApp(subName);
  if (paneName !== 'system') return;
  updateSaveBar();
  if (subName === 'about') aboutMaybeAutoCheck();
  if (subName === 'twitch') refreshSysVodScript();
  if (subName === 'controls') midiWatch();
  // Its strip can only measure itself once it shows; leaving rests both.
  if (subName === 'extras') screensShow(screensCurrent());
  else { cpScheduleRefresh(); dtSchedulePreview(); }
}
// The pane's own strip. A strip inside a section (System > Extras) has
// buttons without data-subtab and moves its own indicator.
function moveSubTabInd(pane, glide = true){
  const cur = pane.querySelector('.sub-tab.on[data-subtab]'); if (!cur) return;
  const ind = cur.parentElement.querySelector('.sub-tab-ind'); if (!ind) return;
  moveIndicator(ind, cur, glide);
  centerInStrip(cur);
}
$$('.sub-tab[data-subtab]').forEach(t => {
  t.addEventListener('click', e => {
    const pane = e.currentTarget.closest('.tab-pane');
    if (pane && !e.currentTarget.classList.contains('on')) showSubTab(pane.dataset.pane, e.currentTarget.dataset.subtab);
  });
});
window.addEventListener('resize', () => {
  document.querySelectorAll('.tab-pane:not([hidden])').forEach(pane => moveSubTabInd(pane, false));
});
// Restore last-active sub-tab per pane on load.
(() => {
  document.querySelectorAll('.tab-pane').forEach(pane => {
    if (!pane.querySelector('.sub-tabs')) return;
    let saved = null;
    try { saved = localStorage.getItem('ic-subtab-' + pane.dataset.pane); } catch(e){}
    saved = subTabNow(pane.dataset.pane, saved);
    if (!saved || !pane.querySelector(`.sub-tab[data-subtab="${saved}"]`)) return;
    // Classes only: this runs while the page script is still loading, so
    // the per-tab hooks in showSubTab wait for the first real switch.
    pane.querySelectorAll('.sub-tab[data-subtab]').forEach(t => t.classList.toggle('on', t.dataset.subtab === saved));
    pane.querySelectorAll('.sub-pane').forEach(p => p.hidden = p.dataset.subpane !== saved);
    pane.querySelectorAll('[data-ovact]').forEach(el => { el.hidden = el.dataset.ovact !== saved; });
  });
})();

