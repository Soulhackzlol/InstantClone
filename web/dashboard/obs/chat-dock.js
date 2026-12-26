// - OBS > Chat in OBS: the InstantClone chat dock, popout and browser source --
// One page shows every chat InstantClone reads (web/chat.html). Its links
// carry the dock token when a password is on, so they are masked like the
// dock URL.
function showChatUrls(dockToken){
  const token = dockToken ? 'token=' + dockToken : '';
  for (const [id, view] of [['chat-dock-url', ''], ['chat-stream-url', 'view=stream']]){
    const el = $(id);
    if (!el) continue;
    const query = [view, token].filter(Boolean).join('&');
    el.textContent = location.origin + '/chat' + (query ? '?' + query : '');
    el.classList.toggle('blur-secret', !!dockToken);
    el.classList.remove('revealed');
    el.title = dockToken ? 'Hidden to prevent leaks on stream. Use Show to reveal.' : '';
    const toggle = $(id.replace('-url', '-toggle'));
    if (toggle){ toggle.hidden = !dockToken; toggle.textContent = 'Show'; }
  }
}
// The chat in a window of its own, for reading on the PC.
function openChatPopout(){
  window.open('/chat?view=popout', 'ic-chat', 'width=380,height=640');
}
// A new chat overlay, on its page, with the picked message and votes on it.
function makeChatOverlay(){
  showTab('overlay');
  showSubTab('overlay', 'chat');
  ChatPage.create();
}
// Connections > Chats, where the chats are added.
function openChatsSetup(){
  if (window.Integrations && window.Integrations.chats) window.Integrations.chats();
}
