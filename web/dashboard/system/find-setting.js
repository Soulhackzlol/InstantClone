// - Find anything ------------------------------------
// Every searchable section carries data-find keywords for words people
// search with that its own text may not contain ("keybind", "brb", "port
// 7799"). A section matches when every typed word appears in its title,
// keywords or text, as the start of a word: "port" finds Ports, not "support".
// Title hits rank first, then keyword hits. A section that only mentions the
// words in its text is listed when nothing is called that. Integrations answer by name, and the main tabs by theirs.
//
// Two boxes share it: the one in the System header, and the one "/" opens
// over any other tab.
const FIND_LIMIT = 7;
// Sections searched: System's, and any other tab's that asks to be found.
// The decks' cards are in a dialog that leaves the tab's panel once opened.
const FIND_SECTIONS = '.tab-pane [data-find], #decks-dialog [data-find]';
function findTitle(section){
  if (section.dataset.title) return section.dataset.title;
  const label = section.querySelector('.ic-label, .set-group > h3, .set-t > b');
  if (!label) return '';
  const copy = label.cloneNode(true);
  copy.querySelectorAll('.tag, .muted').forEach(extra => extra.remove());
  return copy.textContent.trim().replace(/\s+/g, ' ');
}
function findStartsAWord(text, word){
  return text.toLowerCase().split(/[^a-z0-9áéíóúñü]+/).some(part => part.startsWith(word));
}
function findTabName(pane){
  const tab = document.querySelector(`.tab[data-tab="${pane}"]`);
  return tab ? tab.textContent.trim() : '';
}
function findSections(words){
  return [...document.querySelectorAll(FIND_SECTIONS)]
    // A page of a tab counts while another one is open.
    .filter(section => !section.hidden || section.matches('.sub-pane'))
    .map(section => {
      const title = findTitle(section);
      const keywords = section.dataset.find || '';
      const haystack = title + ' ' + keywords + ' ' + section.textContent;
      if (!words.every(word => findStartsAWord(haystack, word))) return null;
      const score = words.reduce((sum, word) =>
        sum + (findStartsAWord(title, word) ? 2 : findStartsAWord(keywords, word) ? 1 : 0), 0);
      const pane = section.dataset.deck ? 'integrations' : section.closest('.tab-pane').dataset.pane;
      const subPane = section.closest('.sub-pane');
      const subtab = subPane ? subPane.dataset.subpane : '';
      const tab = subtab && document.querySelector(`[data-pane="${pane}"] .sub-tabs [data-subtab="${subtab}"]`);
      const subName = tab ? tab.textContent.trim() : '';
      const where = pane === 'system' ? subName : [findTabName(pane), subName].filter(Boolean).join(' › ');
      return {kind:'section', section, title, pane, subtab, where, score};
    })
    .filter(Boolean);
}
// Integrations by name: read when a search box opens (findLoadNames).
let findNames = [];
function findLoadNames(search){
  if (!window.Integrations) return;
  Integrations.names().then(list => { findNames = list; search(); }).catch(() => {});
}
function findIntegrations(words){
  return findNames
    .filter(i => words.every(word => (i.name || '').toLowerCase().includes(word)))
    .map(i => ({kind:'integration', id:i.id, title:i.name, where:findTabName('integrations'),
      score: 1 + words.filter(word => findStartsAWord(i.name, word)).length}));
}
function findTabs(words){
  return [...document.querySelectorAll('.tabs .tab[data-tab]')]
    .map(tab => ({kind:'tab', pane:tab.dataset.tab, title:tab.textContent.trim(), where:'Main tab'}))
    .filter(t => words.every(word => findStartsAWord(t.title, word)))
    .map(t => Object.assign(t, {score:3}));
}
function findSearch(query){
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const found = [...findTabs(words), ...findSections(words), ...findIntegrations(words)];
  const named = found.filter(match => match.score > 0);
  return (named.length ? named : found)
    .sort((a, b) => b.score - a.score)
    .slice(0, FIND_LIMIT);
}
// Opens an element that is folded, or inside something that is.
function openFolds(target){
  for (let el = target.closest('details'); el; el = el.parentElement.closest('details')) el.open = true;
}
function findGo(match){
  if (match.kind === 'tab') return showTab(match.pane);
  if (match.kind === 'integration'){
    showTab('integrations');
    Integrations.open(match.id);
    return;
  }
  if (match.section.dataset.go === 'connections'){ Integrations.connections(); return; }
  if (match.section.dataset.deck){
    showTab('integrations');
    openDecks(match.section.dataset.deck);
    return;
  }
  // Showing the open tab again would replay its entrance.
  if (match.section.closest('.tab-pane').hidden) showTab(match.pane);
  if (match.subtab) showSubTab(match.pane, match.subtab);
  // The OBS tab shows one app's setup at a time.
  const app = match.section.closest('[data-tab-app]');
  if (app) showSubTab(match.pane, app.dataset.tabApp);
  // Extras shows one of its editors at a time (screens.js).
  if (match.section.dataset.screen) screensShow(match.section.dataset.screen);
  openFolds(match.section);
  match.section.scrollIntoView({behavior: 'smooth', block: 'start'});
  match.section.classList.remove('sys-found');
  void match.section.offsetWidth;
  match.section.classList.add('sys-found');
  match.section.addEventListener('animationend', dropFoundGlow);
  match.section.addEventListener('animationcancel', dropFoundGlow);
}
// Left on, the glow would play again each time its page is shown.
function dropFoundGlow(e){ if (e.animationName === 'sysFound') e.currentTarget.classList.remove('sys-found'); }
/** One search box and its list: typing, arrows, Enter and Escape. */
function wireFind(input, box, done){
  let matches = [], active = 0;
  const render = () => {
    const open = input.value.trim() !== '';
    box.hidden = !open;
    input.setAttribute('aria-expanded', String(open));
    if (!open) return;
    if (!matches.length){
      const empty = document.createElement('div');
      empty.className = 'sys-find-empty';
      empty.textContent = 'Nothing matches "' + input.value.trim() + '"';
      box.replaceChildren(empty);
      return;
    }
    box.replaceChildren(...matches.map((match, index) => {
      const option = document.createElement('button');
      option.type = 'button';
      option.className = 'sys-find-option';
      option.id = box.id + '-' + index;
      option.setAttribute('role', 'option');
      option.setAttribute('aria-selected', String(index === active));
      const title = document.createElement('b');
      title.textContent = match.title;
      if (match.kind === 'integration') title.setAttribute('translate', 'no');
      const where = document.createElement('span');
      where.textContent = match.where;
      option.append(title, where);
      // mousedown, not click: it lands before the input's blur closes the list.
      option.onmousedown = e => { e.preventDefault(); go(match); };
      return option;
    }));
    input.setAttribute('aria-activedescendant', box.id + '-' + active);
  };
  const clear = () => {
    input.value = '';
    matches = [];
    render();
    input.blur();
  };
  const go = match => {
    clear();
    done();
    findGo(match);
  };
  const search = () => {
    matches = findSearch(input.value);
    active = 0;
    render();
  };
  input.addEventListener('input', search);
  input.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp'){
      e.preventDefault();
      if (!matches.length) return;
      const step = e.key === 'ArrowDown' ? 1 : -1;
      active = (active + step + matches.length) % matches.length;
      render();
    } else if (e.key === 'Enter'){
      e.preventDefault();
      if (matches[active]) go(matches[active]);
    } else if (e.key === 'Escape'){
      clear();
      done();
    }
  });
  input.addEventListener('blur', () => { box.hidden = true; input.setAttribute('aria-expanded', 'false'); });
  input.addEventListener('focus', () => {
    findLoadNames(search);
    if (input.value.trim()) render();
  });
  return search;
}
// The box "/" opens over any tab but System, built the first time.
let findPop = null;
function openFindPop(){
  if (!findPop){
    findPop = document.createElement('div');
    findPop.className = 'find-pop';
    findPop.hidden = true;
    findPop.innerHTML = `<div class="sys-find" role="search">${$('sys-find').previousElementSibling.outerHTML}
      <input id="find-any" type="search" placeholder="Find anything" aria-label="Find anything" autocomplete="off" spellcheck="false"
        role="combobox" aria-expanded="false" aria-controls="find-any-results" aria-autocomplete="list">
      <div class="sys-find-results" id="find-any-results" role="listbox" hidden></div></div>`;
    document.body.appendChild(findPop);
    const input = $('find-any');
    wireFind(input, $('find-any-results'), () => { findPop.hidden = true; });
    input.addEventListener('blur', () => { findPop.hidden = true; });
    findPop.addEventListener('mousedown', e => { if (e.target === findPop) findPop.hidden = true; });
  }
  findPop.hidden = false;
  $('find-any').focus();
}
(() => {
  wireFind($('sys-find'), $('sys-find-results'), () => {});
  // "/" opens the search from anywhere, unless the user is already typing.
  document.addEventListener('keydown', e => {
    if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.target.closest('input, textarea, select, [contenteditable="true"]')) return;
    // Not over an open dialog, the tour or setup: some stay in the page, hidden, when shut.
    if (document.querySelector('#tour:not([hidden]),#wizard:not([hidden]),.ic-modal:not([hidden]),.ovc-modal:not([hidden]),#ov-studio:not([hidden])')) return;
    e.preventDefault();
    if (!document.querySelector('.tab-pane[data-pane="system"]').hidden) $('sys-find').focus();
    else openFindPop();
  });
})();
