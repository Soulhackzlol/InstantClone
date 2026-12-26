// Something set up here for another tab returns to it once closed: called
// with that tab still open, then again (the answer) with the dialog open.
function wayBack(){
  const tab = document.querySelector('.tab.on'), from = tab ? tab.dataset.tab : '';
  return () => { if (from && from !== 'integrations' && modalOpen()) Modal.after = () => showTab(from); };
}

window.Integrations = {
  // A right-click on a card: its "⋯" menu, at the mouse.
  menuAt(btn, x, y){ Menu.open(btn, btn.dataset.id, {x, y}); },
  // The decks changed how they stand: the rail says it again.
  redraw(){ if (S.visible && S.data) render(); },
  // A guide pointing at the rail shows it with every group open, this
  // visit only: what this browser remembers stays as it was.
  openRail(){
    if (S.rail && !S.railFolded.size) return;
    S.rail = true;
    S.railFolded = new Set();
    if (S.visible && S.data) render();
  },
  async show(){
    S.visible = true;
    wireRoot();
    const root = $('ig-root');
    // Known data paints at once and refreshes quietly; a first visit shows
    // the skeleton until the app answers.
    if (S.data){
      render();
      enterStagger(root);
      load();
    } else if (root){
      root.innerHTML = skeletonHtml();
      if (await load() && S.visible) enterStagger(root);
    }
    if (S.visible) schedulePoll();
  },
  hide(){
    S.visible = false;
    if (!modalOpen() && !S.stage) clearInterval(S.pollTimer);
  },
  // The Overlay tab showing its Alerts, Chat or Goals page (`sub`), or
  // none of them any more.
  async stage(sub){
    S.stage = STAGE_ROOTS[sub] ? sub : null;
    if (!S.stage){
      clearTimeout(Stage.clockT);
      if (!S.visible && !modalOpen()) clearInterval(S.pollTimer);
      return;
    }
    wireStage();
    // Which goals have an overlay is the gallery's to say: ask each visit.
    if (S.stage === 'goals') Stage.loadSlugs().then(() => { if (S.stage === 'goals') Stage.render(); });
    if (S.data) Stage.render();
    else if (!(await load())){
      const root = $(STAGE_ROOTS[S.stage]);
      if (root) root.innerHTML = '<div class="lan-warn"><span class="lw-ic">⚠</span><span>The app did not answer. Is InstantClone still running?</span></div>';
    }
    // (Once the data is in: the default design is part of the alerts' look,
    // and the gallery says which alerts play each design.)
    if (S.stage === 'alerts' && S.data) Stage.loadDesigns().then(() => {
      if (S.stage !== 'alerts') return;
      Stage.render();
      if (typeof Studio !== 'undefined') Studio.alertsChanged();
    });
    if (S.stage) schedulePoll();
  },
  // A new goal or timer, from the Overlay tab's own button.
  async newTracker(what){
    if (!S.data && !(await load())) return;
    Stage.edit(what, '');
  },
  // For Find anything: every integration's name, read once if need be.
  async names(){
    if (!S.data) await load();
    return ((S.data && S.data.integrations) || []).map(i => ({id:i.id, name:i.name}));
  },
  async open(id){
    if (!S.data && !(await load())) return;
    const found = S.data.integrations.find(i => i.id === id);
    if (found) openEditor(found);
  },
  // For the chat overlay's editor: every integration, with what keeps it
  // from working (`needs`), the platforms whose chat is set up, and the
  // chats added on the side.
  async forChat(){
    if (!(await load())) return null;
    return {integrations:S.data.integrations.map(i => ({...i, needs:needsOf(i)})), chats:Chats.setUp(), own:Chats.ownChannels(), extras:Chats.config().extra};
  },
  // Whether TikTok's chat is read: its mods' deletions never arrive here.
  readsTiktok:() => !!S.data && Chats.setUp().includes('tiktok'),
  chatStylesOf:slug => ChatOverlays.stylesOf(slug),
  toggle,
  // What that editor opened (`opening`: its promise) goes back to it when closed.
  async fromChatPage(opening){
    ChatPage.hide();
    await opening;
    if (modalOpen()) Modal.after = () => { showChatPage(); ChatPage.resume(); };
  },
  async addPreset(preset){
    if (!S.data && !(await load())) return;
    const back = wayBack();
    showTab('integrations');
    await addFrom({preset}, true);
    back();
  },
  // For the Studio's pickers: your goals and timers, read once if need be.
  async tracking(){
    if (!S.data) await load();
    return tracking();
  },
  addOverlayToObs,
  // The Studio's Alert card layer: the themes, fonts and entrances it has.
  alertKit:{themes:THEMES, fonts:ALERT_FONTS, anims:ALERT_ANIMS, sounds:ALERT_SOUNDS},
  // The Overlay tab's Alerts page, the Studio's gallery of alert designs:
  // which alerts play one, one for every alert, a ready-made one made a
  // file, a deleted one let go, and a design's icon.
  designUse:slug => Stage.designUse(slug),
  alertsOf:slug => Stage.alertsOf(slug),
  useDesignEverywhere:slug => Stage.useEverywhere(slug),
  ensureDesign:slug => Stage.ensureDesign(slug),
  designGone:slug => Stage.designGone(slug),
  designIcon:designIconHtml,
  // The Studio's sound for a design: your uploads, one more, heard first.
  soundUploads:() => S.data ? mediaOf('sound').map(m => ['media:' + m.name, m.name]) : [],
  uploadSound:() => uploadMedia('sound'),
  playSound:sound => playAlertSound({title:'', text:'', sound, volume:'70'}),
  // The Alerts page with no alerts yet: Twitch alerts, opened to look at.
  addTwitchAlerts(){ return this.addPreset('twitch_alerts'); },
  // Connections > Chats, from the OBS tab and a destination's chat line.
  // `edit`: the platform whose channel to ask for at once.
  async chats(edit){
    if (!S.data && !(await load())) return;
    const back = wayBack();
    showTab('integrations');
    Chats.editing = edit || null;
    Conn.open('chats');
    back();
    if (edit) focusField('ch-own-' + edit);
  },
  // Every connection, all folded, from Find anything.
  async connections(){
    if (!S.data && !(await load())) return;
    showTab('integrations');
    Conn.open();
  },
  // What the quick guides (tour/guides.js) ask about and do.
  guide:{
    twitchOn:() => !!(S.data && S.data.twitch.main.login),
    discordOn:() => !!(S.data && S.data.connections.discord.length),
    phoneOn:() => !!(S.data && S.data.connections.phone.topic),
    count:() => (S.data ? S.data.integrations.length : 0),
    alerts:() => (S.data && S.data.integrations.find(i => i.preset === 'twitch_alerts')) || null,
    open:i => openEditor(i),
    closeDialog(){ if (modalOpen()) Modal.close(); },
    // The open editor's first moment that goes by an amount (bits, months...).
    amountMoment(){
      const n = Modal.kind && Editor.d ? Editor.d.handlers.findIndex(h => tierVar(h)) : -1;
      return n < 0 ? null : document.querySelector(`.ig-ed-body [data-act="moment"][data-n="${n}"]`);
    },
  },
};

// Integrations changed elsewhere (another window, a Discord channel or a
// phone just connected): what this page already loaded follows, the tab
// and an open catalog, Connections page or Overlay page with it (see Live
// in the dashboard). An editor keeps its own copy until it's saved.
if (typeof Live === 'object') Live.on('integrations', async () => {
  if (!S.data) return;
  await refreshData();
  if (Modal.kind === 'catalog') Catalog.render();
  else if (Modal.kind === 'connections') Conn.render();
  if (S.stage) Stage.render();
});

// A reload or a restored tab can land straight on Integrations.
const pane = document.querySelector('.tab-pane[data-pane="integrations"]');
if (pane && !pane.hidden) window.Integrations.show();
// Or on the Overlay tab, with one of this file's pages open.
const overlayPane = document.querySelector('.tab-pane[data-pane="overlay"]');
if (overlayPane && !overlayPane.hidden){
  const open = overlayPane.querySelector('.sub-tab.on');
  window.Integrations.stage(open ? open.dataset.subtab : null);
}
