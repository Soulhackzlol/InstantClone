# Changelog

All notable changes will land here. Format loosely follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions follow
[SemVer](https://semver.org/spec/v2.0.0.html).

## [0.2.3] - A chat overlay for every platform, and a stream delay that's ready when you are

### Chat on stream

- **A chat overlay for every platform.** Twitch, Kick, YouTube and TikTok in
  one, made in Overlay, Chat. Pick a style, then change the colours, the
  looks for mods, VIPs and subs, and how it all moves.
- **Show a message big.** Tap one in the chat dock or on the phone deck and
  it goes on stream.
- **Chat votes.** Add `!vote` in Integrations, then type `!vote Who next?
  Jett, Reyna, Sova`. Every platform can vote, the result shows on your
  overlay, and it waits for your delay so nobody misses out.
- **`!me pink glow`**: viewers style their own messages. Add it in
  Integrations and choose what they can change.
- A message a mod deletes on Twitch, Kick or YouTube leaves the overlay, the
  dock and the phone too. You can also hold new messages for 4 seconds, so
  bad ones never show.

### The delay

- **Up to 2 minutes, ready at a press.** InstantClone now keeps the last 2
  minutes of your stream, so a delay up to that long goes on right away once
  you've been live that long. If your default delay or the last one you used
  is longer, it keeps that much, up to 5 minutes.
- The dashboard, OBS dock and phone deck now use the same words for the
  delay, and never say LIVE when nobody can see you.
- Using another delay no longer changes your default one.
- Delay profiles moved to System, General. The quick buttons are where they
  were.

### Integrations

- **Alerts from Kick, YouTube and TikTok**, ready to add with no login:
  subs, gifts, Super Chats, hosts and TikTok follows.
- **Pins**: a line you can't miss on your dock and phone deck, with a
  countdown. Ready to add: a channel points challenge, and `!timer 3m
  coffee`.
- **More than one Twitch channel.** Each one has its own chat, and a command
  can listen to just one of them.
- Streaming to another Twitch channel, like a test one? Integrations now
  leave your main one alone, unless a Restream or Custom destination is on
  too.
- **Stream Deck**: press Update in Integrations to get the new plugin. Its
  keys now show when viewers are on the reconnect screen.

### Crash protection and the delay transition

- **Much lighter.** With both on, memory while live with a delay went from
  about 20 MB to 6 MB. Drawing a screen still takes about 30 MB for a few
  seconds.
- The delay transition has new default words, so one screen fits every
  delay. Words you wrote yourself stay.

### Dashboard

- **StreamElements** is now in setup and in the OBS tab. It's new, so tell
  me if something looks off.
- Right-click almost anything for its shortcuts. Deleting an integration, a
  destination, a saved delay or an overlay asks first.
- The logs hide your Windows user name, and folder paths stay covered until
  you click them.
- The privacy policy covers the new features.

### Fixes

- **Picking a Twitch server works again.** Most names in the list were old.
  Your pick moves to the closest current server. If you go back to 0.2.2,
  pick it again there.
- **The Linux download starts on far more systems**, like Ubuntu 22.04 and
  24.04, Debian 12 and 13, Fedora and Arch, and uses less CPU while live.
- After a short internet cut, a platform is tried again every few seconds,
  not every 30. One that gets stuck is reconnected after 30 seconds.
- Changing a destination to another platform no longer keeps the old stream
  key.
- If OBS drops InstantClone from its service list, InstantClone puts it
  back.
- Builds on ARM Linux (thanks **@kroilik** on GitHub for finding it).

## [0.2.2] - Phone deck, Stream Deck and every chat in one place

### Phone deck

- **Your integrations in your hand.** Switch the phone deck on, scan the
  code, and your phone shows keys that run your integrations and work the
  delay, over your own network. No app to install.
- Phone camera shows the link as text? Type the address in the phone's
  browser, then the 6-digit code shown beside the QR code.
- Keys, switches, scenes, counters, goals, timers, and **chat and alerts
  panels**, on tabs you arrange. Drag to move, resize, pick an icon, an
  emoji or a picture, and undo anything while you edit.
- Integrations answer back: the new **Deck key** step lights a key up,
  flashes it or puts a word on it.
- A phone's pass ends with your stream. With a dashboard password, a phone
  can be remembered, and forgotten again in System, Access.

### Stream Deck (experimental)

- **A plugin for Elgato Stream Deck and Ajazz / Mirabox Stream Dock**,
  installed from the dashboard. Keys for the delay, Cut now, and any
  integration, in five themes.
- On the same PC it finds InstantClone by itself, whatever the port or
  password.

### Every chat

- **Kick, YouTube and TikTok chats** of the places you stream to join by
  themselves, next to your Twitch chat, with no login. Extra chats (a
  friend's, a co-stream) can be added by pasting a link.
- Chat commands can run on every chat, or only the ones you pick. Where
  InstantClone can't post an answer, it shows it on stream instead.
- One chat view for the OBS dock, a popout and the phone deck. Messages
  show the moment InstantClone hears them, and a quiet chat sends nothing.
- Emotes show as pictures: Twitch, Kick and YouTube's own, and 7TV,
  BetterTTV and FrankerFaceZ emotes on Twitch (7TV on Kick too). Each line
  has an icon for its platform and for the broadcaster, mods, VIPs and subs.

### Integrations

- A **side panel** with your connections, filters and folders. It folds
  away, and so does each group in it.
- A failing integration's notice can be dismissed until it fails again.
- **Rehearse safely**: while OBS streams only to the Test destination,
  integrations don't post to chat, Discord or anywhere else outside your
  PC.
- The Phone connection is now called **Push alerts**.

### Setup and security

- **OBS on another PC or a server** can be set up from the first-run
  wizard.
- **Your keys are encrypted on disk.** On Windows, stream keys, webhooks,
  access keys and Twitch logins are now encrypted for your Windows account.
  Going back to an older version means entering them again.
- **Starts on a clean Windows**: the exe no longer needs the Visual C++
  runtime installed.
- Error messages say what failed, with a link to the logs.
- The privacy policy covers the new features.

## [0.2.1] - Friendlier with antivirus, and screens that move

### Windows Defender and antivirus

- **Friendlier with antivirus.** Windows Defender flagged 0.2.0 as a
  trojan (`Wacatac.B!ml`, a false positive) and could quarantine it in the
  middle of a stream (thanks **@ReddRubinho** on GitHub for the report).
  Every feature now does its job the way ordinary apps do, without hidden
  command windows, and nothing was removed. Engines decide for themselves,
  so a brand-new release may still get a false positive from a few.
- The exe now shows its name, version and icon in Explorer.
- The download is a little bigger (about 5 MB): the dashboard is stored as
  plain text, which scanners no longer mistake for a packed program.

### Crash protection screens

- **Six new styles**: Aurora, Halo and Tide (soft light in slow loops),
  plus Halftone, Lattice and Embers.
- **Every style moves smoothly**, at 30 frames a second.
- A soft style builds in the background while you're live. Until it is
  ready, a flat screen in the same colours and words stands in.
- **Previews are the real thing**: the same video your viewers would get,
  sharp on any screen, with a full-size view.
- The screen editors have their own **Extras** tab.
- No more streaks or ghosts around the text.

### Delay transition (experimental)

- **No more repeated seconds when a delay goes on.** Turning a delay on or
  raising it shows viewers a one-second screen ("Going back 30 s") instead
  of jumping them back into video they just saw.
- An optional **catch-up screen** plays when the delay goes down or off.
- Its own style, colours and words. Write `{delay}` to show the new delay.
  Left as they are, the words fit each change: on, up, down or off.
- The card says when the screens are **ready on your stream**.
- Works on H.264 and 8-bit HEVC. Destinations on AV1 or 10-bit HEVC jump
  as before.

### Fixes

- With Enhanced Broadcasting, the keyframe interval is measured on the main
  quality only, so delay cuts land where they should.
- Editing a screen while live no longer takes CPU away from OBS.
- A delay longer than your buffer can hold no longer replays its screen
  each time the buffer stretches.

## [0.2.0] - Polish, stability, and a friendlier first run

### Setup

- **Get my key from Twitch.** Approve once on twitch.tv and your stream key
  goes straight into your Twitch destination, nothing to copy. The same
  approval connects Twitch in Integrations too, unless an account is already
  connected there; otherwise the login is thrown away.
- Once a key is imported, the paste field hides. Skipping setup or picking
  another platform stops asking Twitch.
- **OBS is set up for you.** Registering with OBS (closed) also switches its
  current profile to stream to InstantClone, key included, so there is
  nothing to pick in OBS. Your old stream settings are kept, and
  **Unregister** puts them back, unless you moved that profile elsewhere
  since. Settings InstantClone can't read are never overwritten.
- Every setup step's heading is centred, and the last button reads
  **Save and start**.

### Guides and the tour

- **The ? button** opens the tour and quick guides in three folders: Getting
  started, Integrations and On stream. It remembers the folder you had open,
  ticks the guides you finish and marks the one that fits you now as
  Suggested.
- **Guides know your setup.** "Add your first integration" becomes "Add
  another integration" once you have some, and steps for things you haven't
  added are skipped.
- A step can do its part for you, or wait for you to do it and move on by
  itself.
- New Integrations guides: your first integration, connecting accounts,
  Discord, chat commands, alert levels, building your own and folders. On
  stream: alerts, and goals and timers.
- **A guiding trail** flies from where you are looking to the next control,
  waits for it to stop moving and lands with a ripple.
- The tour waits for the dashboard, explains what the OBS tab is for and
  shows the compact button.
- **A VOD audio guide**, step by step (download the script, add it to OBS,
  check it), in the destination form, setup and System. It remembers where
  you got to.

### Integrations

- **No longer experimental.** A full live pass on a real Twitch channel: 27
  runs, a real OBS crash included, none failed.
- **Starter packs** for the kind of stream you run: First streams,
  Competitive, Subathon and Community hub, with new cards in the catalog and
  on an empty Integrations page.
- **New presets** that replace Streamer.bot actions:
  - **Ad break notice**: chat hears how long the ad lasts, then "We're
    back!".
  - **Mute me**: a channel point reward mutes your mic for 10 seconds, shown
    on stream.
- A wait filled in from a value can last up to 3 minutes, Twitch's longest
  ad break.
- **Undo and redo** in every editor: Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y, and
  the footer arrows. A deleted moment, step or trigger, a deleted
  integration, destination or profile, and a folder move all come back from
  their toast; Ctrl+Z on the page presses the newest Undo.
- **Alert levels** (was "Bigger ones"): a second, bigger alert for big
  amounts of bits, resub months, gifted subs and raids. Units and layout
  fixed.
- **A clearer editor**: numbered sections (which alerts, what it says,
  options), moments as chips with their own switch, and the first time, a
  trail from the moment to what it edits.
- **Folders**: a floating drop zone while you drag, and Undo after a move.
- Connections that aren't set up read as an invitation (Add +, Connect +),
  not an error.
- Catalog search finds Spanish words, and catalog previews, sample alerts
  and step descriptions show in your language.
- Subathon reset is an icon button. Light colours have names, and the colour
  box is for colours other than the swatches.
- The alert preview shows a built-in design before it has been saved, as
  the live alerts page already did.
- Highlight markers say who marked them: you, or a mod in chat.

### OBS and Streamlabs Desktop

- **Streamlabs Desktop is no longer experimental** after a live pass: Go
  Live through InstantClone with the delay, cut, stop and disconnect.
- **The OBS tab** starts with your streaming apps, then the dock, chat and
  recommended settings; another app or a Custom RTMP server is folded away
  at the bottom.

### Crash protection

- **The preview moves frame for frame as viewers see it**, for every style
  (tested against the 30 fps stream), and pauses while scrolled out of view.
- The **End crash protection** hotkey only shows when it is bound.

### Lighter and faster

- **The OBS dock** while live: 116 to 2 ms of work a second. **The
  dashboard**: 99 to 15. **The Studio**: 143 to 11. Looping pulses now run
  off the main thread.
- **System fonts**: the dashboard and the dock no longer call Google Fonts,
  so nothing is fetched when they open, offline included.
- Hidden tabs are laid out in idle time, so the first visit is instant.
- **The header stays on one line** while live, tightening its least useful
  details first. Warnings and the update button are never shortened.
- **The compact delay panel** is the default on short windows and phones,
  until you choose.
- Section strips in System, Overlays and the OBS tab stay in reach while you
  scroll, and what passes under them fades instead of being cut.

### Look and feel

- Panels inside cards and dialogs have the darker, recessed background they
  were always meant to have.
- Overlay lists show names only; the address is in the tooltip.
- Dialogs share one spacing. The Reset dialog is solid and its "Type RESET"
  field has room.
- Every button presses the same way, and small controls are easier to hit.
- Phones and narrow windows: quick-delay chips share one row; the catalog
  header, starter cards and editor footer fit.
- The "s" after the delay counter no longer reads as a capital S; the Twitch
  format note lines up with its field; long catalog names take a second
  line; the Frames stat fits on one line.
- A profile name that is too long is explained in plain words, and Show me
  offers the size instead of asking you to type it.

### Spanish

- A full sweep of the dashboard, Integrations, alerts and guides, with
  consistent words: crasheo for an OBS crash, caída for a platform drop, en
  directo for live.
- OBS scene and source names and anything you typed are never translated.

### Fixes

- The Twitch stream key link opens your own Creator Dashboard instead of
  Access denied (thanks **@mxgic1337** on GitHub).
- The compact delay panel: an open Cut after card no longer slides under the
  tabs, the saving line no longer stops mid-word, and the saving bar runs
  along the whole card.
- Streamlabs Desktop: a Twitch key that went in is confirmed in green, not
  in the red of an error.
- The built-in test server closes when the app is killed or crashes, so its
  ports are free on the next start.
- The alert editor no longer crashes on Undo or Discard after adding a level.
- The help menu no longer holds on to memory each time it opens.
- Ctrl+Z in the Studio no longer also undoes a delete on the page.
- Guides: Back past skipped steps and closing a dialog mid-guide work.

### Under the hood

- The web code is split into feature folders, built from skeletons with
  strict, tested rules; `web/README.md` explains where everything lives.
- The build's minifier understands regex literals, which fixes one line of
  the Integrations script it used to cut short.
- A page test fails when a looping animation would run on the main thread.
- ureq 3.5.1.

## [0.1.19] - Everything updates live, Spanish, and a clearer first run

### Every page updates by itself

- **No more F5.** The dashboard and the OBS dock follow changes from another
  window, the dock or the API, and notice OBS or Streamlabs opening and closing
  within about 4 seconds. Only what really changed is redrawn.
- **A much lighter dashboard.** With a stream live, the page takes about a
  tenth of the main-thread time it did.

### InstantClone speaks Spanish

- The dashboard, the OBS dock, the sign-in page and server messages are in
  English and Spanish. Pick one on first launch or in **System → General**.
- The Logs tab, Windows' own dialogs and the tray stay in English, and so do
  default alert texts until you edit them.

### A clearer first run

- A short welcome asks for your language and three quick choices before setup.
- Setup's **Next** waits until your streaming app is connected, and the progress
  bar only moves forward over steps you've completed.
- With no OBS or Streamlabs installed, setup says what to do next.
- A second copy of the app now offers to open the one already running first;
  starting another takes a second yes.

### Integrations and overlays

- Values now appear under the field you're editing, with a searchable menu
  (or type `{`), in both the simple editor and the step builder.
- The catalog has search and uniform tiles, and the simple editor has two columns
  with one **Before it can run** box.
- Twin cards tell themselves apart, and card warnings sit under the name.
- The overlay preview zooms onto what the overlay actually draws.
- Profiles are edited in place.

### Clearer words

- The same words across the app: sending and destinations, **Test destination**,
  your streaming app. The main button shows one word per action: Arm, Activate,
  Cut, Re-arm, Adjust, Cancel.
- More room around the wizard and the main tabs, and a seamless language change.

### Fixes

- A live cut now only moves forward, instead of sometimes replaying a moment.
- The upload warning allows for your keyframe interval, and long keyframe
  intervals get a note about what they do to the delay.
- The Enhanced Broadcasting warning only shows for OBS.
- The memory reading now matches Task Manager's memory column.
- The second-copy dialog's "open the running one" works on the stream port too.
- A stream key draft no longer stays in the browser after setup.

Checked live on Twitch with OBS 33.0.1, single track and Enhanced Broadcasting
with the VOD track.

## [0.1.18] - Streamlabs Desktop (experimental), every OBS on your PC, and winget

### Streamlabs Desktop, experimental

Streamlabs never reads OBS's service list, so until now it needed the manual
Custom ingest setup, which gave up Enhanced Broadcasting and the VOD track.
Not anymore.

- **Connect it once** from the OBS tab (or the first step of setup) and keep
  going live from Streamlabs' own **Go Live** button. The stream comes
  through InstantClone with the delay. You don't change anything inside
  Streamlabs, and you don't have to close it.
- **Enhanced Broadcasting and the Twitch VOD Track keep working.** Both are
  Streamlabs' own switches. Leave Enhanced Broadcasting off in the Go Live
  window and the stream still comes through, as the single track you asked
  for.
- **Twitch is only how Streamlabs gets in.** Sign Streamlabs in with Twitch
  and go live to Twitch, but what InstantClone sends out is up to you:
  YouTube, Kick, any RTMP, with or without a Twitch destination. Without
  one, InstantClone builds the stream's tracks itself, on your graphics
  card.
- **Import Twitch key** fills your Twitch destination straight from
  Streamlabs. No copying keys around.
- **It says when something's off:** Streamlabs signed in with YouTube or
  Kick, or a stream that went around InstantClone (Streamlabs' own
  Multistream, say), which the delay can't hold back.
- **It stays connected while InstantClone is closed.** Streamlabs then
  can't start an Enhanced Broadcasting stream, so no stream skips the delay
  without you noticing. **Disconnect** gives Streamlabs its Twitch settings
  back.
- **OBS or Streamlabs, one at a time on the OBS tab.** The same switch as
  in setup picks which one you're setting up, so you only see that app's
  steps. Both can still stream to the same InstantClone, and the tab says
  so.
- **The dashboard names the app that's actually streaming.** With
  Streamlabs connected, either app could be the one, so the header, the
  go-live button and the destination cards say "your stream" until
  Streamlabs' stream arrives, then "Streamlabs". The VOD audio steps for a
  Twitch destination are Streamlabs' own (it has it built in, no script).
- Windows only, like Streamlabs. Tested on Streamlabs 1.21.9. It's new, so
  if something doesn't come through, the **report it** link under the
  card's **How it works** is the fastest way to get it fixed.

### Every OBS on your PC

- **An installed OBS and portable ones, side by side.** The OBS tab lists
  every OBS it finds, and you tick which ones get the InstantClone service:
  one, some or all.
- **Portable OBS without typing paths.** One that has been open while
  InstantClone ran is found by itself. Otherwise, **Using a portable OBS?**
  opens Windows' own file picker: pick its `obs64.exe` and that's it. Moved
  the folder? Edit it. Not using it anymore? Remove it.
- **"Close OBS first" means the right OBS.** Only the OBS you're changing
  has to be closed, and Streamlabs being open no longer counts as OBS.
- **Each copy reads its own OBS.** Your profile, the encoders, the WebSocket
  password for integrations, the Enhanced Broadcasting check: they now come
  from the OBS registered to this InstantClone, then the open one, then the
  one you used last, instead of whichever was found first.

### Two InstantClones, two channels

- **They no longer step on each other's Streamlabs.** Streamlabs is one per
  PC, so it streams through one copy. Starting another copy used to undo
  that connection. Now the other copy shows who has Streamlabs, and Connect
  waits until it's free, or moves it over when the copy that had it is
  closed.
- **Or each other's OBS**, as above: a copy reads the OBS it's registered
  in, not the one another copy streams from.

### Setup

- **Setup starts with the question that matters:** which app you stream
  with. OBS is one click (register the service), Streamlabs is one click
  (connect), and the Custom RTMP route is still there, just out of the way.
- **The Twitch step explains things in your app's words** and lost a
  switch that didn't switch anything.

### Updates

- **Installed with winget?** `winget install Soulhackzlol.InstantClone`
  works, **Update now** still updates in one click, and `winget list` and
  `winget uninstall` keep up with it. A copy in a folder that needs admin
  rights says how to update instead of "Access is denied".

### Fixes

- With Streamlabs live, the dashboard no longer warns that "OBS has
  Enhanced Broadcasting on but is not using it". It was reading OBS's
  settings for a stream that wasn't OBS's.
- The header's "Egress 0/2 live" kept counting destinations you had
  removed or switched off while nothing was streaming. It counts only the
  ones that are on now.
- **Import Twitch key** says what it did (added a destination, changed the
  key, or nothing to change) and the destination shows up right away,
  instead of only after reloading the page.
- The app picker in setup no longer cuts off its names on a phone.

## [0.1.17] - Alerts you design, goals and timers, events in the dock, and folders for integrations

### Alerts you design

- **Alerts you design.** Every alert plays a design made in the Overlay
  Studio: layers (its picture, its title, its words, shapes, anything) that
  wait hidden, come in with their own animations when the alert plays, and
  leave when it ends. One browser source still plays them all: the alerts
  page shows the alert's design for as long as it lasts, with its sound.
  Each alert can play its own, or one design can play them all. A new
  design starts from a ready one, the picture beside the title and words
  on a dark card, to change as you like.
- **Seven ready-made designs, built from layers.** Island, Signal, Banner,
  Bubble, Minimal, Paper and Cinema each come as their parts: the card
  (and its tail, tape, tag or gold lines), the picture, the title and the
  words, each a named layer with its own way in, to move, restyle or
  delete. Their accent and words colours are the design's (Theme tab), so
  one change recolours it all. A ready-made design is saved to your
  overlays the first time it is edited, copied or picked, as a file like
  any other.
- **Your look from before is a design.** The first time you open
  Integrations or the Alerts page, the look your alerts had becomes "My
  alerts", in its theme's layers, with its place, size, font, colors and
  sound, and every alert plays it, coming in as its card did. A look with
  custom CSS keeps its card, as the CSS was written for it, and so does
  one with the picture on top. An alerts source with `?at=top` in its
  address (as 0.1.15 set it up) still shows them at the top. The Alerts
  look window is gone: alerts look like their design.
- **Saved overlays catch up by themselves.** Each overlay says which
  version of the Studio made it, and the dashboard makes again those an
  older one made (never while you're live), so a fix to how layers draw
  reaches them without saving each one. Alert designs that were one Alert
  card ("My alerts", ready-made ones saved before) become layers on the
  way.
- **The viewer's words on stream.** An alert can show a message under its
  words (**Viewer's message** in the editor, `{{alert.message}}` in a
  design). Every ready-made design has a Message layer over its card, up
  to three lines, there only when the alert brings one.
- **The Alerts page is your designs.** Overlay → Alerts is laid out like
  Delay and Custom: your alert designs, then the ready-made ones, each
  saying how many alerts play it. The chosen one plays the same sample
  alert the Studio does, and beside it are **Edit in Studio**, **Use for
  every alert** (alerts added later play it too), **Duplicate**, and
  **Delete** (for a ready-made one you changed, **Reset**). Across the top
  is the one browser source that plays every alert: in OBS or not, **Add
  to OBS**, **Send a test**, and its address. With no alerts yet, **Set up
  Twitch alerts** is right there. **Use for every alert** asks first when
  some alerts have a design of their own.
- **An alert picks its design in Integrations.** An alert's "Show on
  stream" step has a **Design** chip beside Accent, Sound, Picture and On
  screen for: the designs as tiles, one click to pick (and **Use on every
  alert here**); the builder's step has it too. What it says, its accent,
  picture, sound and how long it stays are the alert's own, as before: its
  accent recolours what the design paints in its accent. The editor's
  live preview shows the design up close.
- **A design has its own sound**, in the Studio's Theme tab: a built-in
  one or your own upload, heard with **Play**. Alerts whose sound is "The
  design's sound" play it. The ready-made designs come with their theme's,
  and the look from before keeps the sound it had.
- **The Studio knows what it's editing.** Only a delay overlay gets the
  delay's states. An alert design gets **Play the alert**; a goal's overlay
  gets -1, +1 and **Count up and down**, so its bar fills and its "+1" pops;
  anything else says it looks the same whatever the delay does. The Add
  list leads with what fits, and an alert's own parts (its picture, its
  title, its words) are one click each.
- **New motions for every layer:** wipe on, shutter, grow from a dot,
  stamp and boing, the themes' own ways in. Words can also decode from
  scrambled letters or type themselves in.
- **Layers made for cards.** A Shape takes its own corners, a border and a
  drop shadow. A picture can fill its box (a circle or a rounded square,
  whatever size the GIF is), with corners and a border too. Words can keep
  to a width, so a long name shrinks to fit the card instead of running
  off it, or wrap onto up to three lines, and lose their shadow on a light
  card. Any layer can have a name
  of its own in the layer list. An alert design's layers don't offer the
  delay's states: they wait hidden and show while an alert plays. An
  alert with no picture moves the words into its place (each layer's
  **With no picture, move left**), any layer can show only when the alert
  has a message, and a text layer has the alert's title, words and
  message one click away.
- **The Alert card layer draws the seven themes as whole cards**, the ones
  alerts had before (the ready-made designs above are their look-alikes in
  layers). One click in the Studio's Add list; each card is its own
  build, with its own shape, font, sound, way in, life while up and way
  out:
  - **Island:** a black capsule like a phone's live island. It grows out
    of a dot, keeps a small equalizer going, and shrinks back into it.
  - **Signal:** an esports HUD. A scan line draws the panel, corner
    brackets snap out, the words decode from scrambled letters, and it
    glitches away.
  - **Banner:** a broadcast lower third. It wipes on, with the words
    coming up from under the line.
  - **Bubble:** a sticker speech bubble. It boings out with confetti,
    each word pops, and it bobs while up.
  - **Minimal:** just type. A line draws, the words ink in letter by
    letter, and the line is the time left.
  - **Paper:** a scrapbook clipping on torn paper. It slaps down, the
    tape sticks, the title stamps on, a marker highlights each word, and
    it peels off.
  - **Cinema:** a film's title card. It opens like a shutter, gold lines
    draw out, the words fade up in an italic serif under a little film
    grain, and it shutters closed.
- **A shared look becomes a design of your own.** Using the look of a
  recipe with alerts makes it a design your alerts play; a recipe never
  brings a design's name along.

### Goals, timers, and everything on stream in one tab

- **The Overlay tab holds everything viewers see, by what it shows.** Four
  pages: **Delay** (the overlays that tell viewers you're on a delay, the
  built-in ones and yours), **Alerts**, **Goals and timers**, and
  **Custom** (anything else: a starting-soon screen, your socials, your own
  HTML, and the .html files you drop in the overlays folder). Each overlay
  is on one page: a goal's or a timer's own overlay is on its card, an
  overlay stays on the page it was made on, and the Studio's menu moves one
  between Delay and Custom. Alerts are still integrations (an alert can go
  to chat or Discord with no overlay at all).
- **Laid out like the Studio.** The Delay and Custom pages list their
  overlays on the left (yours before the built-in ones), the chosen one's
  preview in the middle, and on the right **Add to OBS** (one click puts it
  in the scene on air), **Edit in Studio**, its browser source link, and
  duplicate and delete. The **Alerts** page is laid out the same way, with
  alert designs (see "The Alerts page is your designs"). So is **Goals and
  timers**: every goal and timer on the
  left, each still showing its count and bar or its running clock, its own
  overlay live in the middle (press +1 and watch the bar fill), and on the
  right the big number with what moves it, **Add to OBS**, **Edit its
  look** and its link. Every page's preview looks the same: the overlay at
  its real size on a 1920 × 1080 canvas, over the same see-through
  backdrop, under one bar saying what it plays (the delay state, a sample
  alert, or live numbers) with its controls at the end. Each page fits on
  one screen and grows with the window: the list shows more, and the
  preview is the largest that fits.
- **Restore built-ins restores only those.** It used to delete every
  overlay you had made, goals' and timers' too, to put the built-in ones
  back. Now it resets the built-in delay overlays and brings back any you
  deleted, and leaves everything else alone.
- **A goal's or a timer's overlay stays on its card.** Renaming it in the
  Studio used to give it a new file, which its card no longer found; it
  keeps its file now, and **Save as new** makes a copy of your own, on the
  Custom page.
- **Goals.** A goal counts subs (new, resubs and gifted), follows, bits, or
  only what you and your integrations add, toward a target. It can start
  from 0 with every stream or keep counting (InstantClone restarting
  mid-stream isn't a new stream). Set where it stands by hand
  ("Road to 1,000" starting at 874), and nudge it with +1 and -1.
- **Timers, and subathons.** A timer counts down from a length you pick.
  Subs, every 100 bits and follows can each add time (tier 2 and 3 subs add
  2 and 5 times as much, if you like), with an optional limit. Start, pause,
  add or take a minute, and reset from the dashboard. A timer that ran out
  stays over until you start it again; one that ran out while InstantClone
  was closed ends quietly, instead of "ending" as it starts.
- **On stream in one click.** "Put it on stream" makes the goal's or the
  timer's own overlay, then **Add to OBS** puts it in the scene on air, or
  **Copy link** gives you the browser source address. The bar fills
  smoothly, plays a small pop when the goal is reached, and a timer shows
  the time someone just added beside the clock.
- **Every part is a layer.** That overlay is a normal one in the Studio,
  and each part of it is its own layer to move, restyle or delete: a goal's
  bar, its name and its numbers; a timer's name and its clock. Any overlay
  can show them: the new **Goal bar** and **Timer** widgets, and any **Text**
  layer saying `{{goal.subs}}`, `{{goal.subs.target}}`, `.left`,
  `.percent`, `.name` or `{{timer.subathon}}` (the Studio lists them as
  chips under the text, and a clock in words ticks too). The bar has its own
  track colour, see-through and roundness; every layer has the per-state
  colour, gradient, glow, opacity and animations, and text layers a weight,
  spacing and one of 15 fonts. The Studio's **Theme** tab also takes CSS of
  your own, last in the page, for anything the controls don't reach.
  Alerts are designs made in the same Studio (see "Alerts you design").
- **Overlays update in OBS as you save.** An overlay open in OBS (or in the
  gallery's preview) reloads itself when the Studio saves it, so there is no
  more refreshing the browser source by hand.
- **The Studio, redone in the dashboard's own style.** Drawn icons
  throughout (layers, the Add tab, undo and redo, alignment), layers named
  by what they show ("33 / 50", "Sub goal bar") instead of their raw text,
  the Add tab as a grid of tiles, sliders with their value beside them,
  labelled animation settings, and sections that fold away and stay folded.
  The settings panel no longer jumps to the top when you tick something.
- **Same look in every delay state.** One switch on any layer: its colour,
  gradient, glow and animations are set once instead of per delay state.
  On by default for goal bars, timers and their words, which are on stream
  whatever the delay does.
- **Gradients that move three ways.** Flow, Wave (back and forth) or Shine
  (a light sweeping across), with their own speed and angle, and a glow
  that follows the gradient's colours as they move. A gradient's motion is
  no longer cut off by the widget's own animations, and theme colours
  (@live and the rest) now work for a goal bar's track.
- **Goal and timer overlays that look finished.** Made on a dark glass card,
  each part arriving in turn when the scene opens, with a shine passing
  over the bar. A goal shows "+1" rising from the end of the bar as it
  grows, and a timer's last minute turns orange with a beat each second.
- **Integrations can use them.** A new **Goal or timer** step adds to a goal
  or drives a timer (the amount can come from chat, like `{arg1}`). New
  triggers **A goal is reached** and **A timer runs out**. Messages can say
  `{goal.subs}`, `{goal.subs.target}`, `.left` and `.percent`, and
  `{timer.subathon}` as a clock. Tests never change your goals and timers.
- **Light on the stream PC.** A running timer is sent once, as the moment
  it ends: the overlay counts down by itself, waking once a second, and an
  overlay without a goal bar or timer does no extra work. Where each goal
  and timer stands is saved with your other integration data, so a restart
  mid-subathon loses nothing.
- **Leaner overlays.** A saved overlay is up to a third smaller: a layer
  with one look writes one style rule instead of one per delay state, and
  the script every overlay carries goes without its comments. Widgets no
  longer each hold a layer of graphics memory for as long as OBS shows
  them, and the buffer bar fills the way the goal bar does, by sliding.
- **Widgets, refreshed.** The graph meter has a soft fill under its line,
  the divider fades out at its ends, the pulsing dot sends out a ring like
  a live light, and a destination dot that drops beats in the theme's error
  colour. A lower-third left blank says "ON A DELAY" instead of showing an
  empty strip, and a new goal bar starts with the gradient and shine.
- **Studio fixes.** A widget's selection box no longer sits where its
  entrance animation started, and a widget that has played its entrance
  follows the mouse while you drag it. A new widget never lands exactly on
  another one, a dark layer's icon stays readable in Layers, and the
  settings panel shows what to do when nothing is selected.
- **An overlay file someone shares can't run code in the dashboard.** Its
  theme colours and numbers (positions, timings) were put into the
  Studio's settings as they were written, so a crafted file could break
  out of them when opened. They're escaped now, as its names already were.

### Twitch alerts and integrations

- **Twitch alerts show what viewers wrote.** A resub shows the viewer's
  message and a cheer what they wrote, without the Cheer100s (the new
  `{words}`). Each alert is listed in the dock's Events too. Twitch alerts
  added before this catch up by themselves, once.
- **Only from an amount, and bigger alerts for bigger ones.** A cheer, a
  raid, a gift or a resub can run only from an amount up (**Only from**:
  500 bits, 10 viewers...). **Bigger ones**, on an alert in the editor,
  plays another alert from an amount up, with its own design, sound and
  words: up to three, each kept as an If step on the amount, so the
  builder shows them as they are. Its preview and tests read that amount.
- **Two new catalog entries.** **Hype Twitch alerts** is Twitch alerts
  with bigger ones built in: cheers from 1,000 and 10,000 bits, raids from
  50 viewers and gift bombs from 10 and 50 subs play the Banner or Cinema
  design, louder and longer. It's meant instead of Twitch alerts: with
  both on, the dashboard says each event would play twice. **Stream log in
  the dock** lists your stream's own moments in the dock's Events, in
  groups: the stream starting and ending, crashes and recoveries,
  platforms dropping and coming back, delay changes, highlights and
  chapters. A dock line's group is a chip in the editor.
- **An older Twitch login asks before a command fails.** A login from
  before chat steps could moderate (timeouts, bans, shoutouts,
  announcements) is asked to log in again as soon as Twitch says what it
  allows: the Integrations tab and Connections have **Log in again**.
- **Chat steps run Twitch commands.** One that starts with
  `/timeout {user} 10m`, `/ban`, `/unban`, `/shoutout`, `/announce` or
  `/me` runs it. Twitch chat stopped running commands sent as messages, so
  InstantClone asks Twitch's API instead. What a viewer types only fills it
  in, never starts one, and a test only says what it would do. A ban or
  timeout of anyone but the viewer themself (`{user}`) or a name written
  into the step only saves on a command just mods can use, as a viewer
  could pick who it is (`{target}`, `{arg1}`, a cheer's words, a reply);
  one saved before this release stays off until it does. An anonymous
  gift or cheer has no account to name. A Twitch login from before this
  logs in again once, which the Integrations tab and Connections ask for.
- **A Twitch login that just ran out renews itself.** A chat command,
  channel points or stream title step that Twitch refused because the
  login ran out a moment ago (after the PC slept, say) gets a fresh one
  and runs again, instead of asking you to log out and in.
- **A step that sets your stream's title and category.** "Stream title and
  category" changes one, the other or both on Twitch, so mods can have
  `!settitle` and `!setgame`, a channel points reward can rename the
  stream, or a category can set itself when you go live. A category can be
  typed loosely: "valo" finds VALORANT, and `{stream.category}` gives later
  steps the name Twitch has for it. Your Twitch login already allows it.
- **A follow counts once a day per person.** Someone following, unfollowing
  and following again set off the follow alert every time. Now the repeats
  are ignored for 24 hours, and the end-of-stream report doesn't count them
  either.
- **An integration holds up to 256 steps,** up from 64. A chat game with
  every path spelled out (a slot machine with a pay table, streaks and a
  jackpot) fills 64 by itself.
- **Folders for integrations.** Drag an integration onto a folder (folded
  ones too), into another folder's group, onto "Not in a folder", or onto
  the "new folder" place that opens while you drag, which makes one and
  lets you name it. **New folder** makes an empty one to drag into, and
  **Move to folder** in an integration's menu does the same without
  dragging. The tab lists them by folder, A to Z, each with how many are
  on; a folder folds (it remembers), renames in place (everything in it
  moves along) and can be removed, which keeps what was in it. Moving,
  folding and new folders slide and fade into place. Search finds a
  folder's name too. Shared recipes leave folders behind.
- **The builder shows alerts as they look.** A "Show on stream" step has
  the editor's live preview, design tiles, accent swatches, sounds with
  Play and volume, pictures and On screen for, instead of typed names. Its
  card says its design and sound, and an alert's bigger ones read as
  "Below 1000 bits" and "From 1000 bits" instead of Then and Otherwise.
- **Adding an integration opens it**, to see it or finish it, with **Back
  to the catalog** taking it away again. An "Added · Undo" never stays up
  while you edit what it would take away.

### The OBS tab and the dock

- **Events in the dock.** A new **Events** widget (and an Events preset)
  lists what your integrations put there, newest first, with the time:
  show one group at a time (Follows, Subs, Bits, Raids...), **Replay** an
  alert on stream, or **Skip alert** to end the one on now, its sound
  too, and bring on the next. Twitch alerts list every follow, sub, cheer
  and raid; a new **Dock event** step lists anything else, in a group you
  name. The list lasts until InstantClone restarts.
- **The dock's destinations show their platform.** Each row has its
  platform's mark (Twitch, YouTube, Kick...) with the state's dot on its
  corner, and the icon view shows the marks instead of letters.
- **AV1 and HEVC from OBS.** The InstantClone service in OBS took H.264
  only, so OBS switched an AV1 encoder back to H.264. It now offers HEVC and
  AV1 too, and an entry from before updates itself when OBS closes. YouTube
  plays both and Restream plays HEVC; a destination that can't play what OBS
  sends (Kick, or Twitch without Enhanced Broadcasting) is named in the
  warning, with what to change.
- **An overlay that isn't there only says so.** Its "not found" named the
  overlays folder, and with it your Windows user name, to any page that
  asked.

### Look and feel

- **A compact delay panel.** The button beside Help in the top bar folds
  the delay panel into one row, for when you're working on overlays or
  integrations and want the room. What runs the stream stays in that row:
  its state, the delay (with the arming bar along its edge), the delay
  field, your profiles and the main button, with Disarm and Cut after
  sliding in beside it while a delay runs (in the full panel too), and the
  main button keeps one width so a
  state change never slides the row. Folding and unfolding is one motion:
  every part of the panel slides to its new place and really resizes on the
  way (the delay field, the main button, the delay figure's text), together
  with the panel's height, so nothing stretches, blurs or jumps. The
  dashboard remembers which size you left it in. Every tab's card now
  reaches the same bottom edge, so switching tabs never moves it.
- **The dashboard stays smooth next to OBS and a game.** It counts its own
  frames, and while the browser can't keep 30 a second its looping
  animations (pulsing dots, sweeps, the light behind the delay) rest; they
  come back when frames are fast again. That light now moves in small
  steps instead of asking for a frame at every screen refresh. And with
  many integrations the page is much cheaper to draw: each card's status
  badge carried a blur that showed nothing, and the Integrations tab was
  redrawn every two seconds whether anything had changed or not.

## [0.1.16] - Delays up to 1 hour, Twitch events and alerts, smart lights, chat games and points, and two InstantClones side by side

### Delays up to 1 hour

The delay stopped at 10 minutes, however big the buffer was. It now goes up
to 1 hour, and the buffer size is what decides how much of that you can use.

- **The range above the delay field is your buffer's.** It read "0 - 600s"
  for everyone. It now shows how much delay your buffer holds at your
  bitrate (planned at 10 Mbps until a stream comes in), so a new install's
  300 MB buffer reads about 3 minutes before you go live and about 6 at
  6 Mbps.
  Raise the buffer size in **System** for more: a 15-minute delay at 6 Mbps
  needs about 690 MB, a full hour about 2.7 GB.
- **One estimate everywhere.** How long the buffer holds is now worked out
  once, by the app, from the real buffer file and the bitrate OBS sends
  (averaged over 10 seconds so a keyframe's burst doesn't refuse a delay
  that fits, and held at its recent peak so a short dip doesn't unlock one
  that won't; each new stream is measured afresh). The dashboard and the
  dock used their own guess, which
  disagreed with the app's below 1 Mbps and read a new buffer size before
  the restart that applies it.
- **Every way in refuses a delay the buffer can't hold**, with the size it
  would need: the dashboard, the OBS dock, the HTTP API, and now hotkeys,
  MIDI and the integrations' "Set the delay" step too, which used to arm it
  and run short. All of them take the new 1 hour top. The refusal starts
  once OBS's bitrate is measured; before that, a longer delay is flagged
  as likely too long and runs at what the buffer holds.
- **`!setdelay` answers with the real limit.** A new `{delay_max}` variable
  holds the longest delay the buffer holds right now, and the chat preset
  replies "The buffer holds up to {delay_max}s right now" past it. Copies
  added before are upgraded when the app starts, unless you edited that
  check; the steps it runs when the delay fits stay as you left them.
- **The big delay number fits its card.** On a narrow window it shrinks just
  enough to keep "3599.9 s / 3600.0s" on one line. Before, the "/ target"
  part was cut off below about 900 px wide, even at 10 minutes.

### Updates spot a new build of the same version

A fix republished under the version you already run was invisible: the
update check only compared version numbers. Now, when GitHub's latest
release is your version, the app also compares its own SHA-256 with the one
in that release's `SHA256SUMS.txt`. If they differ, System -> About and the
header offer "New v0.1.x build", and **Install the new build** downloads,
verifies and swaps it like any other update. Only builds from the release
workflow do this: a build you compile yourself never matches the published
one, so it is never offered a replacement.

### Updates you hear about, and what they bring

- **Checks on their own.** With "Check for updates automatically" on, the
  app checks shortly after it starts and once a day, even with no dashboard
  open. On Windows a quiet tray balloon (no sound, held back during focus
  assist) says so once per new version, and the tray menu gets an "Update
  available" item. "Tell me in the tray" turns the balloon off.
- **What it brings, before and after.** System -> About lists the changes an
  update brings since your build. After updating (in the app or by replacing
  the exe), an "Updated to v0.1.x" card says what changed, once.
- **A self-update shuts down cleanly first**, like Restart and Quit:
  platforms are told the stream ended, logs and integration counts are
  saved, and the new exe's checksum is checked again just before the swap.
- **Restart and Update come back with a dashboard password** (they used to
  hang on "taking longer than expected"), and the page follows a Web UI
  port change instead of polling the old address.

### Destinations say why they fail

A wrong stream key or a refused connection used to read "Connecting..."
forever. The card now says what went wrong in plain words ("Stream key
rejected. Check the key in Edit", "The server refused the connection"),
counts down to the next try, and has **Retry now** and **Details**. The
dock's destination list says "Can't connect", with the reason on hover.

### Two InstantClones side by side

- **Run two setups at once** from two folders (two channels, two PCs' worth
  of scenes). Each keeps its own config, ports and buffer file; the tray
  icon names its folder. When a port belongs to the other copy, the prompt
  says so and offers the next free one.
- **Opening the same setup twice is safe now.** The second launch opens the
  running copy's dashboard and closes, instead of offering to move its
  ports and saving them into the shared config. If the running copy isn't
  answering (stuck on a question in another window, say), it says so
  instead of opening a tab that can't connect.
- **OBS stays pointed where you left it:** a copy never re-registers OBS
  over the other copy's registration, and the OBS tab says which copy OBS
  points at.
- **Pick each copy's tray colour** in System -> Behavior: blue (the
  default), purple, orange, green or pink. Its dashboard tab icon matches,
  so each tab pairs with its tray icon at a glance. Two copies left on the
  same colour still never match: the second shows the next free one while
  both run.
- **Logins no longer fight.** With a password on both copies, logging in to
  one used to log you out of the other (browsers share cookies across
  ports), and two docks in OBS did the same. Each copy now has its own
  login, and docks in OBS stay signed in through the update.
- **Start with Windows works for both.** Switching it on in the second copy
  used to take over the first copy's startup entry, and switching it off
  removed it. Each copy now has its own.
- **Two copies starting together** (both set to start with Windows, say) no
  longer both claim the same port: one gets it, and the other asks,
  naming "another InstantClone that is starting up".
- **Two copies never share a buffer file.** A copy whose buffer file the
  other one holds says so at start, instead of quietly opening a second
  buffer in the folder it was started from.

### The OBS tab and the dock

- **The OBS tab, redone.** Registration shows its real state: registered,
  out of date (it updates by itself when OBS closes), not registered, or
  "Close OBS first", because OBS rewrites its service list when it quits.
  Register and the launch buttons are refused while OBS is open. The control
  dock has its own card with setup steps, and the Enhanced Broadcasting
  launch buttons moved to a collapsed "Legacy" section. Once registered, the
  card is just the three steps to stream through it, with Unregister kept
  quietly in its footer, away from the main action.
- **The dock, polished** to match the dashboard. It can now change the delay
  while armed ("Re-arm at 1800s") or on air ("Adjust to 1800s"), says
  "Waiting for OBS" and "Buffer holds only X" like the dashboard, and
  manages its slots: new from this layout, rename, duplicate, delete. Delays
  are always in seconds, like the dashboard's big number, and its digits
  roll when the delay changes.
- **The dock works with a dashboard password.** Its switches (auto-arm,
  auto-activate, trace log, crash protection) save through a dock-only
  allow-list, and every dock link handed out carries its access token.

### Look and feel

- **Settings are switches.** Every checkbox in the dashboard is now drawn as
  the same switch a destination uses for Enabled.
- **Things open and close instead of snapping:** the buffer warning under
  the delay, the "Updated" card and its header pill, a destination's
  details, the restart banner and the dock's notice.
- **About, reordered.** The version and this session's numbers come first,
  then what an update brings as Added / Fixed / Faster badges, then the
  update settings. "Tell me in the tray" only shows while automatic checks
  are on.
- **The big number shows what really runs.** When the buffer can't hold the
  armed delay, the dashboard and the dock show the delay viewers really get,
  in amber, and the line under it says how much of the armed delay fits.
  While it fills it counts toward that, and Activate names it.
- **A delay too long for the buffer is flagged before OBS connects.** The
  warning says it's an estimate at a typical bitrate until OBS sends one.
- **The app's own color picker.** Every color opens a picker that matches
  the app instead of the browser's: drag for the shade, a hue bar, the hex
  value, your recent colors and the app's palette, and a screen eyedropper
  where the browser has one. On a phone it's a sheet along the bottom.
- **A clearer Logs tab.** Each line shows your time of day (point at it for
  the time since the app started), its source in its own color, and a dot
  for how it went. New lines ease in one after another, lines fade out and
  back in as you filter, Clear fades them away, "N new lines" appears while
  you read further up, filter text is marked, and on a phone the message
  gets the full width. Something being retried is a warning, not an error.
- **Better on a phone.** The header is two rows (the name, then the live
  pills in one line), the picked tab slides into view in the tab bars, and
  an edge that hides more tabs fades out. The Integrations filters sit on
  one row with search beside the view switch.
- **Every fold-out animates,** like "Ways to write a value", and anything
  that opens below the edge (an editor option, a connection, a fold-out)
  glides into view instead of opening out of sight.
- **Polish pass.** Links match the app instead of turning browser purple
  once visited. "Experimental" is the same amber badge everywhere. The About
  page's GitHub and license buttons look like buttons again. The setup
  wizard lights one button at a time. The integration catalog's
  Recommended count matches what it shows. On a phone, the Overlay tab, saved
  delays and integration packs fit the screen. Copy reads cleaner throughout.

### Twitch events and more of OBS in integrations

- **Follows, subs, resubs, gifted subs, bits, raids, channel point rewards
  and ad breaks** start integrations now, with their values (`{user}`,
  `{tier}`, `{bits}`, `{viewers}`, `{reward}`...). Pick one reward with "Only
  if". InstantClone listens on Twitch only while an integration uses one.
- **Twitch alerts** in the catalog: follows, subs, gifted subs, bits and
  raids thanked on stream, in the alerts page you add to OBS once. A chat
  welcome for raiders is there to switch on.
- **A login from before this asks once.** Raids work right away; the rest
  need Twitch's OK to read them. The Integrations tab, the trigger and
  Connections say which, with an **Allow** that logs in again as the same
  account.
- **OBS steps do much more:** start or stop recording, save the replay
  buffer, take a screenshot, mute or unmute a source, switch a filter on
  or off, play or stop a media source, and press any OBS hotkey. Sources,
  filters and hotkeys are picked from OBS's own lists.
- **OBS events start integrations:** recording starts or stops, a replay
  is saved (with its file), a source is muted or unmuted.
- The Webhook preset sends InstantClone's own events, as before: OBS and
  Twitch events stay out of it, so it never asks Twitch for anything.
- **Every Twitch event is listened for, even right after a long break.**
  Started with a Twitch login that had run out, the first thing InstantClone
  asked Twitch for was refused, and that one (usually follows) stayed off
  until the next restart. A call refused for an old login now waits for the
  refreshed one and tries again. VOD markers and clips made at that moment
  are covered too.
- **No gap when Twitch moves you to another server.** Twitch asks now and
  then; the old connection keeps delivering until the new one is up, so no
  follow or sub is missed in between.
- **The OBS pill tells the truth.** It read "Check" whenever no integration
  used OBS. The open dashboard now keeps OBS connected, so it says
  "connected", or "Set up" when OBS's WebSocket server is off and nothing
  needs it.

### Alert themes, sounds and your own files

- **Seven themes for the alerts page, each its own build:** its own
  shape, font, sound, way in, life while up and way out.
  - **Island:** a black capsule like a phone's live island. It grows out
    of a dot, keeps a small equalizer going, and shrinks back into it.
  - **Signal:** an esports HUD. A scan line draws the panel, corner
    brackets snap out, the words decode from scrambled letters, and it
    glitches away.
  - **Banner:** a broadcast lower third. It wipes on, with the words
    coming up from under the line.
  - **Bubble:** a sticker speech bubble. It boings out with confetti,
    each word pops, and it bobs while up.
  - **Minimal:** just type. A line draws, the words ink in letter by
    letter, and the line is the time left.
  - **Paper:** a scrapbook clipping on torn paper. It slaps down, the
    tape sticks, the title stamps on, a marker highlights each word, and
    it peels off.
  - **Cinema:** a film's title card. It opens like a shutter, gold lines
    draw out, the words fade up in an italic serif under a little film
    grain, and it shutters closed.

  **Alerts look** shows them all on the real page. Point at a theme, or
  at an entrance, to see it move; **Play it again** shows it come and go.
  It changes any part: where cards sit (on a little screen: pick a spot
  and the card slides there), size, the font (each one shown in itself),
  text, background and accent colors, background opacity, corners, how
  they come in, where a picture goes, the theme sound, and custom CSS for
  the rest (down to each word and letter). OBS follows as you change it:
  no new address to paste.
- **Ten built-in sounds**, and your own: upload MP3, OGG, WAV, M4A or WEBM
  sounds and PNG, JPG, GIF or WEBP pictures (up to 10 MB each), or link to
  one. Uploads live in `alerts-media` next to your settings, and only
  your own pages can read them, not other websites.
- **Each alert is edited on the real page:** its small title, text,
  accent, sound ("Theme sound" by default) with its volume, picture and
  how long it stays up, with **Play it** to see its entrance. **Use on
  every alert here** gives all of an integration's alerts the same one.
- **Show it on stream** puts the alert you're editing on your alerts page
  in OBS, with sample values, so you see and hear it for real.
- **Add to OBS in one click.** The alerts page goes into the scene on air,
  as big as the canvas, its sound going through OBS. One already in OBS is
  reused, whatever it's called.
- **Shared alerts look like the sharer's.** A recipe with alerts brings
  their theme and the sounds and pictures they use (up to 4 MB). On import
  you choose whether to use their look; their files join your uploads,
  and anything too big to come along falls back to the theme sound, or no
  picture. Their custom CSS comes along only if it loads nothing from the
  web, and pictures or sounds they linked from the web stay behind too, so
  a shared recipe can't reach another site from your stream.
- **The raid alert can be edited.** Its editor showed the chat welcome,
  which starts switched off, instead of the alert.
- **The alerts page in OBS updates itself.** After InstantClone updates,
  the page reloads on its own instead of drawing new looks with the old
  page until the source is refreshed by hand.
- **"1 viewer", not "1 viewers".** `{viewers#viewer#viewers}` writes the
  count and the word that fits it, in any language; Twitch alerts use it
  for raids, gifted subs, bits and resub months.

### Connections on one screen

- Discord, Twitch, Phone, OBS and the alerts page are one list, each
  saying how it stands and opening in place, instead of five tabs. The
  alerts page used to hide behind the other buttons; the Overlay tab
  points to it too.

### Smart lights and plugs, no hub needed

- **A Smart light step** turns a light or plug on your network on or off,
  colors it, or flashes it. **Find lights on my network** finds WiZ, LIFX,
  Govee (LAN Control on), Yeelight (LAN Control on), older TP-Link Kasa,
  Shelly and WLED in a few seconds, with no account or cloud; **Flash**
  shows which device is which. Each brand is reached the way the
  open-source library Home Assistant uses for it does.
- Color and brightness can come from chat (`!light blue`); which light
  never can.
- A light that got a new address from the router is found again by its
  id, without editing anything.
- **The On-air light** now uses a light on your network. Home Assistant
  and Philips Hue are still there, and On-air lights you already have keep
  working as they are.
- A device that never answers a command is given up on after a few
  seconds, and Shelly and WLED are only ever asked directly: an answer
  pointing somewhere else counts as a no.

### Chat games and points

What a chat economy needs, as steps you can build anything else with too.

- **Viewer value** keeps a number per viewer under a name you pick (coins,
  points), between streams. It gives, takes, sets, or **spends**: taken only
  when the viewer has enough, with `{paid}` saying yes or no. It can also pay
  **everyone who chatted lately**, or a viewer the step names. Read it
  anywhere as `{viewer.coins}` or `{target.coins}`, add `.rank` for their
  place, and `{top.coins}` lists the five who hold the most. The step's
  editor shows who holds the most and lets you fix a viewer by hand.
- **Maths** adds, subtracts, multiplies, divides, takes a percent, the
  smaller or bigger of two numbers, or a random number between them.
- **A "% chance" check** in If: `25` passes one time in four, `0.1` one in
  a thousand.
- **Wait for chat** pauses a run until someone types something (anyone, the
  viewer, or who they named), up to 5 minutes, and hands on who answered.
  Duels, "first to type !grab" and turn-based games need nothing else.
- **Blocks**: a new kind of trigger that never starts on its own. A **Run a
  block** step runs its steps by name with the run's values, so a check
  written once serves every command. A block can run itself (a turn that
  repeats), 8 deep at most.
- **Remember a value** can keep its text between runs and streams, read
  back as `{saved.name}`.
- **A chat command can answer a viewer who is too early**, with
  `{cooldown_left}`, once per wait. Cooldowns of 10 minutes or more now
  survive a restart, so a daily bonus stays daily.
- **Stop** can leave its run out of the history, for a timer that rolls for
  a rare drop every minute.
- **Your values** (a button on the Integrations tab): things you set once
  and any message or step reads as `{my.name}`, like what a point is
  called, how often a game is won or a list to pick from. Change one there
  and everything that uses it follows. Values are listed under the
  integration that reads them ("Spike Roulette", "Chat Coins: wallet"), and
  with more than a few the window opens as that list of integrations, each
  one click away, with a box to find a value by name. Each value shows what
  it is for and one field made for it: a slider for a chance, a box with
  one entry per line for a list, a roomy box for a sentence. Nothing moves
  while you type. Its name and label sit behind the pencil. A second tab
  shows what your viewers hold, where you can set
  one viewer's amount or start everyone over. In a counting word, write a
  value with a `$`: `{viewer.coins#$my.coin#$my.coins}` says "1 gem" or
  "5 gems" in your words. A recipe brings the values it uses; one you
  already set stays as you set it, and the import preview says so.
- **Channel points rewards, made and managed here.** A "Someone redeems
  channel points" trigger now has a list to tick which rewards start it
  (or any reward), and under it your rewards: a switch for each, edit
  (name, cost, description, whether the viewer types a message) and
  delete, plus **New reward**, all live on your channel without opening
  Twitch. Renaming a reward there updates the integration you are editing.
  A **Channel points reward** step switches one on or off during a run, so
  a reward is only there when it makes sense. Twitch only lets an app
  change rewards it made itself, and channel points need an Affiliate or
  Partner channel. If you logged in to Twitch before this build, log out
  and in again once under Connections to allow it; hearing redemptions
  keeps working either way.
- **A chat message trigger can match whole words.** "Has the word" with
  `nt` fires on "nt!" but not on "want" or "don't". New triggers start with
  it; ones you already have keep "Contains these letters". Under the
  choice, the editor says what it means and marks a few messages made from
  your own text as firing or not, and **Try a message** tells you for any
  message you type.
- **A test run starts from the values you give it**: `counter.wins`,
  `viewer.coins` and `target.coins` set what the test reads, and what it
  counts or pays stays in the test. Nothing saved changes.
- A counter is now read as it is at that moment, not as an earlier step of
  the same run left it, so a run that waited sees what changed meanwhile.
  The Counter step can also save its value under a fixed name.
- Twitch events (follow, sub, cheer, raid, channel points) bring
  `{user_login}`, and chat commands `{target_login}`, so viewer values work
  from them.

### Integrations

- **Why a run failed:** the editor's "Last ran · failed" and every Recent
  activity row open that run's steps, with Copy run log and Report it.
- **Unfinished builds save as drafts**, switched off, instead of failing.
- **Two integrations can't answer the same chat command:** a clash is caught
  on save and switch-on, and a second copy of a command is added switched off.
- **Mistyped variables are flagged as you type**, with "Did you mean...?".
- **Check OBS:** a step that keeps what OBS is doing for the steps after
  it: `{obs.scene}`, `{obs.streaming}`, `{obs.recording}`, and for a
  source `{obs.muted}` and `{obs.visible}`. `!mic` can answer whether the
  mic is muted, and an If step can act on it. Each check keeps its answer
  under its own name (`obs`, `obs2`, or one you pick), so two checks never
  overwrite each other; two steps sharing a name get a one-click fix.
- **Yes or no in words:** `{obs.muted?muted:unmuted}` writes the first
  text when the value is yes and the second otherwise, in any template.
  Clicking a yes or no value writes it this way, ready to change, and
  "Ways to write a value" under the values shows every form.
- **One OBS step, several sources:** mute, unmute, show, hide or play
  as many sources as you pick, and Check OBS reads them all: `{obs.muted}`
  says whether all are, and each has its own, like `{obs.mic_aux.muted}`.
  Scenes, sources, filters and hotkeys are picked from one list with a
  find box, and a name OBS doesn't have yet can still be typed.
- **A roomier, more visual builder:** it uses most of the screen; blocks
  and steps wear their icon, each step says its kind above what it does,
  the settings panel is wider, and the canvas keeps the steps in one
  readable column.
- **If / otherwise as two lanes:** Then and Otherwise sit side by side
  under the check, green and amber, one over the other when there's no
  room. One If holds up to four checks, all or any of them true, and a yes
  or no value gets yes and no to click.
- **Drag and drop in the builder, like building blocks:** drag a block
  from the list into any place in the steps, or drag a step up, down, into
  or out of an If's lanes. The step leaves the stack and shrinks into a
  small card in your hand; a socket opens where it would land, pushing the
  others aside, and it drops into place when let go. Near the top or bottom
  the steps scroll; Escape cancels. A tap still adds or picks, on a touch
  screen too.
- **Discard, right next to Save:** it shows as soon as something changes
  and puts the blocks back one by one, the added ones out, the moved ones
  to their saved places, the removed ones back in, without closing the
  editor; the toast has Undo. A new integration that was never saved is
  thrown away.
- **An If inside an If inside an If:** the builder now counts an If's own
  lanes when nesting, so it no longer lets a fourth level be made that
  then can't be saved.
- **The page under the builder no longer scrolls** when a pane reaches its
  end or the wheel is over the header.
- **Values grouped by where they come from:** what started the run, each
  earlier step under its answer's name, and the always-there ones folded
  away.
- **A program's answer:** Run a program can wait for it (10 s at most, no
  window) and keep what it printed, `{program.output}`, with
  `{program.code}` and `{program.ok}`, like a web request's answer.
- **InstantClone restarting during an Enhanced Broadcasting stream** now
  says what to do: Twitch won't take that session back, so the card and
  the Restart and Update questions say to stop and start streaming in OBS
  (it read as a wrong stream key).
- **OBS connects when its settings file can't be found,** as with a
  portable OBS: InstantClone tries OBS's own defaults (port 4455, no
  password) instead of giving up.
- OBS WebSocket status in Connections, Duplicate lands next to the original,
  pasted recipes preview at once, tests default to a dry run, and copying
  works when the dashboard is opened from another device.
- **Scene delay keeps its cut:** going from the lobby to the menu used to run
  "Back to live after this airs" twice, and the second run cancelled the
  first. An integration now keeps a cut that is already waiting.
- **`!delay` and `{delay}` say "off" with no delay on air.** They used to
  read the stream's own second of lag and answer "1s".
- **`!setdelay 0` answers "Delay turned off by ..."** instead of "Delay set
  to 0s". Mod controls you already have learn it on the next start.
- **Going back to 0.1.15?** It can't read an integration that uses
  something new here (a Smart light step, the new OBS steps or triggers,
  Twitch events): it leaves those out, and its next save removes them.
  Export them as recipes first, to import them again on 0.1.16.

### Smaller things

- **Saving a destination no longer empties OBS's stream settings.** With
  the registered InstantClone service picked, a cleanup for a setting
  from v0.1.0 to 0.1.2 cut OBS's one-line service file down to nothing;
  if OBS was closed at the time, it opened with no stream service. The
  cleanup now only touches the old Custom-server leftover.
- **An overlay can be called "Reset".** Saving one with that name wiped
  every Studio overlay and still said "Saved" (and "Seeded" saved
  nothing). A rename whose save failed also deleted the overlay; it now
  keeps it. A second overlay with a name already in use gets its own
  file, instead of writing over the first.
- A step inside the third nested check in the builder saves again. It
  was refused with "checks nest more than 4 deep", though the builder
  allowed it.
- **A delay switched on while the buffer fills now starts by itself.**
  The "Toggle delay" hotkey or MIDI button said "the delay starts as
  soon as it is ready", and then it only did with "Auto-activate when
  buffer ready" on: otherwise it armed and the stream stayed live. It now
  starts either way, and so does the HTTP API's one-step `POST /delay`.
  A cut or a disarm before then still calls it off.
- Deleting a destination that isn't on air, a saved delay or an
  integration happens at once, with **Undo**, instead of asking first.
  One that is on air still asks, as Undo can't give its viewers the
  stream back.
- **The Logs tab fits the window.** Its console fills the card below the
  filters and is the only thing that scrolls. It used to be taller than the
  card on most screens, so the card scrolled too, and the wheel over the
  console never reached it.
- **Switching tabs is smooth.** The card eases straight to the new tab's
  height, including one whose list arrives a moment later, instead of
  shrinking first and then jumping. The tab highlight stops on the tab
  instead of sliding past it, and the card leaves room for the footer, so
  the page itself no longer scrolls.
- A destination whose address can't work says "Not connected" on its card
  instead of "Connecting...": nothing tries again until it is edited.
- Click a line in the Logs tab to copy it; **Copy problems** copies every
  warning and error at once.
- On a phone, a slim bar keeps the delay and its main button at the
  bottom of the screen once the delay card scrolls away.
- Every tab is titled after its name in the tab bar, and System has a
  line saying what it holds.
- Messages like "Back to live" and "Disarmed" only show when it really
  happened; a failure says why. Error toasts stay longer, can be closed,
  and are read out by screen readers.
- An auto-armed delay longer than the buffer holds is now flagged on the
  dashboard, the dock and in a quiet tray balloon, instead of only the log.
- **Copy diagnostics** in the Logs tab copies version, settings, state and
  logs with every secret removed, ready for a bug report. A crash now leaves
  an `instantclone-crash.log` beside the config.
- The tray's Copy RTMP URL gives the same `localhost` address as the
  dashboard, its links follow a port change, and its Cut goes through the
  normal path (logged and saved).
- Windows: opening the dashboard (from the tray, or on first start) and
  "Make a desktop shortcut" no longer flash a console window.
- **Twitch VOD audio is no longer marked Experimental.**
- Notices in the corner are as wide as their text and line up on the right,
  with the close button at their end. The crash protection "Hold for"
  slider and the alert look's colour dots are drawn like the rest.
- Linux: `systemctl stop` shuts down cleanly, and delay changes from chat or
  hotkeys are saved. Windows logoff or shutdown also shuts down cleanly.
- Linux: closing the terminal InstantClone logs to (or a `| tee` that
  exits) no longer stops it mid-stream. Its log lines are dropped instead.
- "Show me" in the buffer warning opens the buffer setting with the size it
  needs filled in, without saving anything. The restart banner survives a
  page reload.
- **Reset settings follows the dashboard** to its default port, instead of
  reloading the old address that no longer answers.
- New destinations get a name from their platform, Enter saves the form,
  switching off a live destination asks first, and card buttons are
  reachable on touch screens. A 15-minute profile is added to new installs.
- Compatibility warnings name the exact OBS setting to change.
- With a delay longer than the buffer holds, the tray's status and the log
  name the delay that really runs. Copy diagnostics gives the buffer size
  in use, and a size saved for after a restart apart.

## [0.1.15] - Crash protection, Integrations (experimental), vertical without Twitch, and Enhanced Broadcasting on your GPU

### Crash protection: OBS crashes, the stream stays up

When OBS crashed, froze or lost its connection, every destination went
offline with it, and viewers were gone by the time OBS was back. Turn on
**Settings -> System -> Crash protection** and they stay live on a
reconnect screen instead, for up to the time you pick (30 s to 5 min).

- **A reconnect screen, not a black frame.** Five styles: **Whisper**
  (pulsing dots), **Beacon** (radar rings), **Orbit** (a spinner),
  **Studio** (a lower third, lifted clear of TikTok's buttons on vertical
  canvases) and **Arcade** (pixel art). Pick your own accent, background,
  headline and subline. Settings shows every style as a card with your
  colours and text on it, plus an animated preview in 16:9 and 9:16,
  drawn by the same code that streams it. Every style animates in small
  steps over a small area, so the loop stays light (under 1 Mbps at
  1080p). It plays at the resolution each destination receives, with
  silent audio, after any buffered delay has aired, and timestamps carry
  on from the last real frame, so platforms see one unbroken stream.
- **OBS coming back resumes on the same connection.** No reconnect on the
  platform side: the stream picks up at OBS's first keyframe. With a delay
  armed, the screen stays up until the delay has rebuilt, so viewers never
  see live.
- **Frozen OBS counts too.** OBS still connected but sending no video for
  3 seconds opens the same screen, and its next frame closes it.
- **Enhanced Broadcasting is covered.** Every track of a Twitch multitrack
  stream gets its own screen at its own resolution, the VOD audio track
  gets its own silence, and OBS reconnecting is handed the same Twitch
  session, so the destination carries on instead of restarting. Twitch
  VOD-audio sessions are kept the same way.
- **2K (HEVC) channels get the screen too.** Twitch streams Partners and
  Affiliates at 1440p in HEVC under Enhanced Broadcasting, so the screen
  is encoded in HEVC for HEVC tracks, at each track's own resolution and
  as light as the H.264 one. The log names each track's codec when it
  goes on air, for example `reconnect screen on air (2560x1440 HEVC,
  1920x1080 HEVC)`. 10-bit HEVC and AV1 hold the last frame instead,
  re-sent once a second.
- **Stopping in OBS never opens the screen,** even while it is up for a
  frozen OBS: the stream ends once your delay has aired. Only a drop
  without a goodbye opens it. **Protect every disconnect** (under
  Advanced) covers encoders that fail cleanly, like an NVENC error.
- **End it early from anywhere.** A banner on the dashboard and a strip in
  the OBS dock show the countdown with **End now** (click twice), the tray
  menu has **End crash protection** while it is on air, and it can be
  bound to a global hotkey or a MIDI pad. `POST /crash-protection/end`
  does the same for a Stream Deck.
- **You hear about it.** The destination card reads **Reconnect screen**,
  the tray status shows the time left, and the "Stream alerts" integration
  posts on Discord when the screen goes on air, when OBS is back, and when
  it ends.
- **Good to know.** After a crash, OBS asks whether to run in Safe Mode:
  pick **Run in Normal Mode**, or your scripts and plugins (the VOD track
  script too) stay off. The banner says so while it waits. The hold time
  counts from the crash, so a delay still airing uses part of it. A delay
  as long as the hold time or longer airs in full, and then the stream
  ends.

### Integrations (experimental): InstantClone talks to Discord, Twitch chat, your phone and your tools

A new **Integrations** tab. Each card previews its Discord message, chat
reply, phone push or VOD marker before you switch it on.

Integrations are **experimental**: they work, but how they look and how
you set them up (mostly the screens) may still change between versions.
Please try them and tell us what breaks or confuses you: the tab's
**Report it** link opens an integrations issue form, and a recipe from
**Share** shows what you built without any of your keys.

- **A catalog of ready-made integrations**, one click to add: a crash
  alert on Discord, a `!delay` command that always answers with your
  current delay, "tell chat" when OBS drops (only after 20 s, so short
  blips never reach chat), VOD markers at every crash and cut, a phone
  push, a destination-down alert, mod controls (`!cut`, `!setdelay 30`),
  a webhook for n8n or Home Assistant, a crash counter an OBS text source
  can show, and more. Starter packs add a few at once.
- **An editor that is the preview.** Pick a moment (OBS crashes, OBS is
  back, the hold runs out), write on the message itself, and click a
  variable to insert it. Every option (where it posts, when it sends,
  who can use a command, cooldowns) is a chip that opens its own panel.
- **Build your own, with no limits.** A step editor: any trigger (an
  InstantClone event, a chat command or message, a timer, or a secret web
  address a Stream Deck or script can call), checks with then/otherwise,
  waits, web requests whose answer later steps can use, delay actions,
  clips, programs, files and counters. Plus the one only InstantClone can
  do: **wait until the moment has aired for your viewers**, so a `!clip`
  captures what they actually saw.
- **Test runs** send the real messages marked `[TEST]`, skip the waits
  and never touch the stream, then show every step and what it answered.
  A **dry run** sends nothing at all and shows what each step would have
  sent, and you can test with your own values ("a Kick drop", "a mod
  typing !chapter Intro") instead of the samples. A test of a "Kick only"
  alert reads Kick, not YouTube.
- **Chat commands that call any API.** Add **Command from a website** and
  paste the command a site gives you for Nightbot, StreamElements,
  Fossabot or Streamlabs: the address, the reply and the command name fill
  in, their variables translated (`$(user)`, `${1}`, `$(touser)`). Every
  web request has **Try it**: send it for real, see the answer as a tree
  and click the value you want in the reply. What viewers type is encoded into
  its own spot of the request, so `!rank` can't be bent into calling
  something else. Or start from a ready-made one: `!uptime`,
  `!accountage`, `!followers` and `!game` work in one click, and the
  preview shows the real answer right away.
- **One Discord message per drop.** The crash alert posts "OBS dropped"
  with a live countdown to the end of the hold, then edits that same
  message to "back after 38 s" instead of adding another. Any Discord step
  can "edit the last one".
- **Start an integration from a hotkey or a MIDI pad**, even in game.
  The new **Clip button** clips the moment (once it has aired, so the delay
  never makes it clip the wrong seconds), drops the link in chat and says
  so on stream, from one key.
- **Show on stream.** Add InstantClone's alerts page to OBS once as a
  browser source; "Show on stream" steps put a card on it, queued so two
  never overlap. Tests never put anything on stream.
- **Edit text** shapes an answer before it goes out: its first line, the
  part between two texts, find and replace, round a number, group digits,
  or pick one line at random (an 8-ball in two steps).
- **React to every step of the delay**: you arm one, it's ready to go on
  air, it goes on, changes, goes off, or you cancel it before it went on.
  The new **Delay status** alert keeps one Discord message in step with
  all of it, and a delay step can now also **disarm** the delay.
- **Quiet hours** keep an integration silent overnight, `{uses}` counts
  how often one ran, and every card shows its last runs as a row of dots.
- **Everything can be taken back.** Every card has a menu (edit,
  duplicate, share, delete), adding and deleting come with **Undo**, and
  views opened from the catalog or the simple editor have a back button.
- **Nothing private on screen by default.** Your phone topic, webhook
  links, API headers and secret addresses are hidden until you click
  Show, and addresses elsewhere only show their site.
- **Twitch: log in once and forget it.** You approve InstantClone on
  twitch.tv with a code; no password goes through the app. The login
  refreshes itself, so as long as you open InstantClone at least once a
  month you never log in again. An optional bot account can post instead
  of you. Prefer your own Twitch app? Paste its Client ID in **System >
  Twitch & OBS > Twitch login app**; the steps to make one are right there.
- **Share integrations as recipes**: a line of text you can paste in
  Discord. Recipes never include your connections, keys or secret links,
  arrive switched off, and anything that runs a program or writes a file
  needs your explicit yes.
- **Nothing an integration does can touch the stream.** They run on their
  own thread; a slow webhook or a busy chat never delays a frame, and a
  failing integration shows up in the tab with the reason instead of
  failing quietly.
- **Discord cards.** Any Discord step can send a card: a colored edge, a
  title, fields side by side, a footer with the time, images, and a line
  above it where a clip link unfurls into a player. You write on the card
  itself in the editor, pick its color from swatches, and add or resize
  fields in place. The catalog's Discord alerts are cards now.
- **Smart platform alerts.** Quiet on blips: one card when a platform
  is really down (still down after 60 s), turning green when it's back;
  one card when it keeps dropping (3 drops in 10 min), updating its count
  live and turning green once it's steady again; and a health report
  when the stream ends. Every threshold is yours to change.
- **Stream timeline.** One Discord card per stream that writes itself:
  crashes, delay changes, platform outages, highlights and chapters, each
  with its place in the VOD (the delay is taken into account). Any
  integration can add a line with the new **Timeline** step.
- **Highlight button.** A hotkey, MIDI pad or Stream Deck button clips the
  moment once it has aired, marks the VOD, adds it to the timeline and
  posts it to Discord. When Twitch can't clip, the moment is still marked
  and the stream shows "Marked, but Twitch couldn't clip it". A
  `!highlight` for mods is one switch away, and answers the mod either way.
  Presses during a long delay queue up instead of being turned away.
- **Hype clip.** Chat decides when to clip. The new **Chat gets busy**
  trigger takes rules you stack (busier than normal, how many people,
  the words they use), all or any of them, over a window you pick.
  "Busier than normal" is measured against your own chat, so one setting
  fits a small and a huge channel. A live meter shows where chat is
  against each rule while you tune it. It fires once per burst, then waits
  for chat to calm down, so one hype moment is one clip.
- **Chapters.** Mods type `!chapter Boss fight` to mark the VOD; when the
  stream ends you get a YouTube chapter list ready to paste, with
  YouTube's rules applied (the first at 0:00, each at least 10 s, three or
  more). An optional "Technical difficulties" chapter for crashes goes
  back to the chapter before once OBS is back.
- **On-air light.** A light by your door: red when live, amber with the
  delay on, flashing if OBS crashed, off at the end. Pick Home Assistant,
  WLED or Philips Hue and paste its address. The light hears the current
  state as soon as the app starts or the integration is switched on.
- **Scene delay.** Your OBS scene runs the delay: on in game, back to live
  in the lobby. It only acts once a scene has stayed on air (3 s by
  default), so flicking through scenes does nothing, and never during the
  reconnect screen. Scenes come straight from OBS's own WebSocket server,
  whose settings InstantClone reads itself: switch the server on in OBS
  and pick from your scene list. The "back to live" rule is "any other
  scene", which never counts the game scene, and starting the stream
  already in game puts the delay on too. Scene and button triggers can be
  limited to while you stream.
- **OBS steps.** Switch to a scene, show or hide a source, or change what
  a text source says, from any integration. Scenes and sources are picked
  from OBS's own lists, and chat can never choose them.
- **A builder for real flows.** Steps move into and out of checks with
  the arrow buttons, any step can be switched off without deleting it,
  removing a step can be undone, and new blocks land right after the step
  you picked. Each step only offers the values it can really use, grouped
  by where they come from, and a step that misses something says what.
  Saving keeps the builder open.
- **Times read like times.** Every wait, cooldown and timer takes "10s",
  "2m" or "1m 30s".
- **Buttons work everywhere.** A hotkey or MIDI pad trigger is now a
  **button**: it also gets its own address a Stream Deck, Bitfocus
  Companion or any program can press. That works on any system, not just
  Windows.
- **New moments to react to:** a stream starts or ends (a crash OBS comes
  back from is the same stream), the on-air state changes, a destination
  comes back, stays down, keeps dropping or is steady again, and a line
  is added to the timeline. New variables: `{uptime}`, `{vod_time}`,
  `{onair}`, `{timeline}` and `{chapters}`. A Discord message can now also
  be **finished**: edited one last time, and the next alert starts fresh.
- **New packs:** Stream pro, Highlights and Studio. Every catalog entry and
  pack shows everything it needs (Discord, Twitch, OBS…) and what's
  already connected.
- **Recipes say what they do before you add them:** who can start each
  integration (anyone in chat, only mods…) and everything it reaches. A
  program or file on your PC, or a delay anyone in chat can change, shows
  in red; the delay and OBS in amber. **See every step** lists each step
  in plain words, checks and their branches included, and **Raw settings**
  shows exactly what gets added. A recipe can never choose a program, its
  arguments, a file, a web address or an OBS scene: you pick those
  yourself after adding it, and the steps say so. The delay action that
  turns the delay off now says so ("Turn the delay off"); it used to read
  as if it only cancelled one still getting ready.
- **Shared Chat is your choice.** While you share chat with other
  streamers, their viewers can't use your commands or count toward "chat
  gets busy" unless you switch on "listen to partner channels" in
  Connections › Twitch.
- **Clearer editors.** Fields show what they will say (sample values
  filled in, links and bold drawn like Discord) and turn back into what
  you wrote while you edit them. Insert buttons say what they hold ("how
  long it was down") instead of variable names, options read as plain
  sentences ("Repeat at most: once every 10 s", "Each time: updates the
  same message"), a card that misses something says what under its name,
  and the editor's switch says On or Off (draft).

Fixes in the new integrations, found before release:

- A network blip with crash protection off no longer ends the stream:
  OBS has a minute to come back before the health report, the chapters
  and a new timeline go out.
- Stopping on purpose with "hold on every disconnect" is no longer counted
  as a crash, and doesn't make the on-air light flash.
- A platform that keeps reconnecting no longer floods the timeline, and a
  full timeline drops plain lines before chapters and highlights.
- A "down" or "keeps dropping" card left open when a stream ended is no
  longer edited from the next stream, far up the channel.
- Timeline card updates arrive in order, wait out Discord's rate limit
  instead of failing, and a highlight that finished after the stream
  ended no longer adds a `0:00` line.
- A card with only a title or fields can be switched on; the "Ping" option
  shows when it can actually ping; each words rule counts its own words;
  OBS's crash reasons are only offered where they can match, and filters
  take lists and wildcards (`YouTube, Kick`, `*timed out*`).
- Shared recipes keep the on-air light's states and give buttons a fresh
  Stream Deck address, and a switched-off trigger or step no longer stops
  the rest from being switched on.
- Recipes can never pick an OBS scene or source, or keep a web request's
  body by claiming to be a light; a card's link and images can't come
  from chat; a wait filled in from chat lasts a minute at most.
- An OBS request that timed out is dropped instead of being done late, and
  a busy chat (a raid) is judged a few times a second instead of on every
  message. Counters are saved with the rest every few seconds.
- An OBS drop without crash protection shows in the health report and
  lights the on-air light, and a moment's reconnect of OBS's WebSocket no
  longer re-runs the scene delay.
- Adding a pack before any Discord channel opens the Discord setup right
  away, and the pack's integrations switch on once it's saved.
- In the builder, Alt+Up and Alt+Down move the picked step, Ctrl+D copies
  it and Delete removes it.
- On a smaller window, the builder's steps keep their text readable: only
  the picked step shows its move, copy and delete buttons, on a row of
  their own. Chat-activity rules fit the side panel too.
- A switched-on integration that pushes to your phone says "Needs your
  phone" on its card until a phone is connected.
- `!setdelay 0` turns the delay off. It used to set your default delay
  instead, while chat said "Delay set to 0s". A "Set the delay" step left
  blank still uses your default, and a new Mod controls answers
  `!setdelay 9999` with the 600 s limit instead of claiming it.
- `!setdelay` takes whole seconds only. `!setdelay 0.5` used to set 1 s
  and `!setdelay 0.0004` your default delay, while chat said otherwise; a
  new Mod controls now answers with how to use it, and checks have a new
  "is a whole number".
- Removing a Discord channel that couldn't be removed says so, instead of
  "Channel removed".
- A card's message box no longer shrinks and cuts its text when the
  editor redraws while you type in it (most visible on a phone).

Also fixed before release:

- **InstantClone no longer crashes in the first hour after Windows
  starts.** The Twitch login check worked out "an hour ago" from the
  time since boot, and that is negative right after a restart. Launching
  at startup hit it every time.
- **The Twitch login can't get stuck.** A Twitch request that never
  answered could stop token refreshes for the rest of the session. Twitch
  requests now time out. Logging out during a refresh no longer logs you
  back in. A clip or marker refused for a revoked login checks the login
  right away. Chat reconnects with the current login instead of the one
  it started with.
- **Hotkeys and MIDI pads, sorted out:**
  - A delay hotkey or pad can't silently take one an integration uses.
  - An integration can't be switched on with a key the delay already
    uses.
  - A key another app holds shows "Key taken" on its card.
  - A knob or fader fires once per turn, not dozens of times.
  - An integration's pad works on any controller, not just the one
    picked in Controls, and learning one can use any controller.
  - Learning a delay pad in Controls refuses a pad an integration uses,
    and says which one.
- **A chat message Twitch refuses fails its step**, with Twitch's reason
  (slow mode, a duplicate, a ban), instead of showing as sent.
- **A destination that drops again during the alert cooldown still gets
  its "dropped" alert** once the 5 minutes are up, so "live" is never the
  last word on a dead one.
- **Duplicate makes a copy that starts switched off**, with its own web
  call link and no hotkey, so one press never runs both.
- **Cooldowns only start when something ran.** A command skipped during
  quiet hours, or while the integration was busy, no longer makes the
  viewer wait. "Busy" runs no longer hide a failing integration, and a
  flood of them is one line in the log.
- **A Discord ping is kept when the message it edits was deleted** and
  has to be posted again.
- **`{uses}` survives a restart or quit**, and the integrations data file
  is written safely: a file damaged by a power cut is kept aside as
  `.bad` instead of being overwritten.
- **Phones:** the editor's Save button and the builder's close button no
  longer fall off the screen. The builder scrolls as one page, and the
  dashboard scrolls normally instead of in a small box.
- **Modals stay put.** The Connections tabs and opening a chip no longer
  shift the window, and Esc closes an open chip before the whole editor.
- **The builder is easier to follow:**
  - Each trigger's on/off switch and Remove sit right under its name,
    instead of at the end of the panel, where the confirm overflowed it.
  - Two triggers alike are numbered, so their tabs never read the same.
  - Settings for the whole integration (wait between runs, quiet hours)
    are grouped apart from the trigger's own.
  - Every block says what it does, and an empty trigger says how to
    start.
  - The catalog's tiles no longer cut off their Add button.
  - Integrations with many moments show them as chips that wrap, each
    with its switch, instead of a bar running off the edge.
  - Choices that don't fit a phone's width wrap instead of sticking out.
- **A delay changed by an integration says "Integration"** in its toast,
  not "Hotkey".
- **Smaller fixes:**
  - A timer switched back on waits a full period.
  - "Wait for the delay" can't crash on an unlucky tick.
  - A chat reply starting with `/` stays within Twitch's 500 characters.
  - Logins in web addresses (`user:pass@`) are hidden like the rest.
  - Counters named after viewers stop at 5,000.
- When the Twitch account you logged in with isn't the channel your
  Twitch destination streams to, Connections says so, and markers and
  clips show "Other channel" instead of failing with Twitch's "offline".

Your existing Discord webhook moves over by itself: it becomes a Discord
connection plus a "Stream alerts" integration that sends the same
messages as before.

Going back to 0.1.14 afterwards: 0.1.14 doesn't know integrations, so it
stops posting to Discord and drops your integrations the first time it
saves its settings. Copy `instantclone.config.json` first if you might go
back.

### Vertical (9:16) no longer needs a Twitch destination

Sending a vertical feed to TikTok, YouTube Shorts or Kick mobile used to
require a Twitch destination, because the only 9:16 canvas InstantClone knew
about was Twitch's Dual Format one. Streamers who only go to TikTok (through
Restream, for example) could not use it at all, and the Vertical option was
greyed out for them (thanks **fashion** on Discord for the report and the
logs that tracked it down).

- **OBS's Additional canvas feeds vertical destinations.** With no Twitch
  destination, InstantClone now builds OBS's Enhanced Broadcasting config
  itself from what OBS reports, and asks for your Additional canvas (for
  example Aitum Vertical) when you picked one. Set it once in OBS:
  Settings -> Stream -> Enhanced Broadcasting, then Additional canvas.
- **Vertical is always selectable.** The lock that disabled it without a
  Twitch destination is gone.
- **A waiting destination says why.** Its card shows **EB off** or
  **No 9:16 canvas** with the fix written out underneath, the Destinations
  header counts how many are waiting, and the log says it once per stream
  instead of the destination sitting silent. With a Twitch destination
  whose channel has no Dual Format, the log names the vertical
  destinations that will get nothing.
- **Twitch 2K channels feed vertical destinations too.** Twitch streams
  Partners and Affiliates at 1440p in HEVC, vertical track included, even
  with H.264 set in OBS. InstantClone could only find a vertical track in
  H.264, so a vertical destination showed "No 9:16 canvas" and got nothing.
  It now reads the vertical track from Twitch's config, in any codec, and
  forwards it as Twitch sent it. Restream takes HEVC and converts it to
  H.264 for TikTok and the rest.
- **A horizontal destination besides Twitch gets an H.264 main track.**
  While one is on, InstantClone asks Twitch for H.264, since Kick and most
  ingests can't play HEVC. Twitch then streams at 1080p instead of 2K.

### Enhanced Broadcasting without Twitch now uses your OBS settings

With Enhanced Broadcasting on, OBS asks InstantClone which video tracks to
encode. Where that answer comes from depends on your destinations:

- **A Twitch destination is on when you start streaming:** nothing changes.
  InstantClone asks Twitch, and Twitch's own Enhanced Broadcasting config is
  used, exactly as when OBS streams straight to Twitch. Twitch picks the
  codec, resolution and bitrate, and that's the best quality you can get
  there.
- **No Twitch destination is on:** there is no Twitch to ask, so
  InstantClone answers itself. This is the fallback, and it is what changed
  in this version.

Twitch is only asked at the moment you press Start Streaming. Switching a
Twitch destination on mid-stream keeps the fallback until you stop and start
streaming in OBS again.

**What the fallback does now.** It used to make up its own settings: first
three x264 encodes at once (enough to overload a gaming PC's CPU), then a
fixed 6000 kbps at your full canvas size plus a vertical track nobody asked
for. That could look worse than streaming with Enhanced Broadcasting off.
Now it copies you instead:

- **Your stream settings, as with Enhanced Broadcasting off.** The main
  track uses what you set in OBS under Settings > Output. In Advanced mode
  that is your encoder with all its settings, your bitrate and your Rescale
  Output. In Simple mode it is your bitrate. To change how the fallback
  looks, change it in OBS as you always would.
- **A vertical track only when you stream one.** OBS's Additional canvas is
  encoded only while a destination is set to Vertical, so it costs no GPU
  otherwise. It gets the same quality per pixel as your main track. It uses
  your encoder too when every vertical destination plays its codec (HEVC to
  YouTube or Restream, for example), and H.264 otherwise, which plays
  everywhere.
- **If your OBS settings can't be read**, the old defaults are used: 6000
  kbps for the main track (or the Maximum Streaming Bandwidth you set for
  Enhanced Broadcasting), on your GPU's H.264 encoder (NVENC, AMF or QSV)
  when OBS lists it as available, and x264 otherwise.

The event log says which one you got, for example `main track uses your OBS
stream settings: h264_texture_amf, 6000 kbps`.

### Security

- **Websites can't reach the dashboard any more.** With no dashboard
  password, a web page could reach InstantClone through DNS rebinding: a
  domain that re-resolves to your own PC. It could then save an
  integration that runs a program. The dashboard now answers only when
  it's opened by its address (`127.0.0.1`, `localhost` or a LAN IP).
  Opening it by a name needs a password, and a reverse proxy should
  always have one. Overlays, the alerts page and web call links keep working from
  anywhere.
- **Your settings can't be read by other websites.** Every page used to
  let any website read it. Now only the overlay, alerts and delay-status
  pages can be read from another site. The config (your ingest key and webhooks),
  destinations, integrations and logs can't.
- **Programs and files need a password once the dashboard is on your
  network.** With the dashboard open to your network and no password,
  anyone on the network could add a step that runs a program and start it
  from chat, directly or through an overlay page the streaming PC loads.
  While the dashboard is open to the network, or reached through a
  reverse proxy or a port forwarder, Run a program and Write a file can
  only be added, changed or switched on once it has a password; they show
  as locked and say why. A web request step aimed at the dashboard itself
  counts as coming from outside, so it can't set the first password
  either. With the dashboard only on this PC (the default), nothing
  changes.
- **Overlay pages run sandboxed.** An overlay is a page from the overlays
  folder; it now runs with an origin of its own, so it still draws but
  can't act as the dashboard. An overlay file opened in the Studio is
  cleaned first, so one made to break out of its styles can't run code
  in the dashboard either.
- **Chat can't run commands through a program.** A value typed in chat
  stays one argument, and keeps only plain letters, numbers, spaces and
  `_ . , + = / -`: a step like `cmd /c echo {arg1}` can't be talked into
  running something else, look-alike letters can't turn into quotes, and
  no word of it can pass itself off as an option (`--config`, `/s`).
- **Web request addresses are hidden** until you click Show, like webhook
  links: they can hold keys (`?key=`, a Hue bridge username).
- **A stream key under six characters is no longer logged in the clear**
  when a destination drops. Platform keys are never that short, but a
  custom RTMP destination takes whatever you paste.
- **Recipes leave out more**: request bodies and program arguments too.
  An import is now cleaned the same way, so a hand-made recipe can't
  bring in a web address, a program or a hotkey.
- **Web requests don't follow redirects.** A redirect could have pointed
  a request at the dashboard itself and posted its answer to chat. The
  step now says where the server moved instead.

### Fixes

- **Integrations: a clear error when OBS wants a WebSocket password you
  haven't saved.** It used to try an empty one, and OBS closed the
  connection with an unclear code. The same goes for a malformed OBS
  greeting that asks for a password without saying how.
- **Stopping in OBS no longer cuts the end of a delayed stream.** With a
  delay on and no crash protection hold (protection off, or a stop it
  lets through), the last seconds of the delay used to vanish: viewers
  never saw your goodbye. Now the rest of the delay airs, then the stream
  ends. A crash without protection airs what OBS sent before it, too. The
  dashboard and dock show "Your delay is still airing" with a countdown,
  and **End now** or **Cut delay** cuts it short. Starting OBS again before
  it finishes reconnects the destinations at your delay, as before.
- **Restarting OBS no longer leaves a destination offline for up to 30 s.**
  After a platform had refused a few connections, the wait between
  retries stayed long even once it worked, so a quick OBS restart had to
  sit it out. A stream that ended because of OBS now resets that wait,
  and one that ends the moment it starts backs off instead of redialling
  the platform every second.
- **Nothing airs twice after a freeze you ended.** When you ended the
  reconnect screen of a frozen OBS (or it ran out) and OBS then recovered,
  a destination starting afterwards could join on video from before the
  freeze and replay it, sometimes over and over. It now joins OBS's new
  video at your delay.
- **A 9:16 destination stays on when OBS comes back from a crash.** It was
  ended if its vertical canvas arrived a moment after the main one; it now
  gets a few seconds' grace.
- **End now when there's nothing left to end** says so, instead of "Stream
  ended on every destination".
- **Discord webhooks work.** The HTTPS client checked certificates
  against a bundled list instead of Windows' own store, and refused
  Discord's certificate chain, so every Discord alert failed silently. It
  now uses the system store.
- **The "Twitch · mobile risk" chip no longer flickers.** It read the
  total bitrate one second at a time, so a stream at 8 Mbps bounced
  across the line with every keyframe, and audio plus the VOD track
  pushed a 7.8 Mbps video over it. It now reads the video alone,
  averaged over 10 s, and clears only once it drops back under 7.7 Mbps.
- **A warning when OBS ignores Enhanced Broadcasting.** OBS only applies
  Stream settings while nothing is running: tick EB with the Replay
  Buffer on and the next stream still goes out single-track, with no
  vertical canvas. When OBS's saved settings have EB on but the stream
  arrives single-track, the dashboard says so and how to fix it.
- **Crash protection keeps a new Twitch session when the hold ends first.**
  If OBS came back and asked for a fresh Enhanced Broadcasting session just
  as the hold ran out (or you pressed End now), the session was thrown away
  and Twitch restarted without it.
- **An OBS that reconnects but never sends a picture** no longer keeps the
  reconnect screen up forever: after 10 seconds it counts as a freeze and
  gets the normal time limit.
- **No backwards timestamps when the reconnect screen starts.** Its first
  frames are stamped after the newest audio or video already sent, not the
  last one, which can be a few milliseconds older.
- **A second Twitch account on a 2K channel** gets an H.264 main track like
  Kick does, since it streams outside the Enhanced Broadcasting session.
- **The vertical track survives a stray config request** made with the wrong
  InstantClone key, and the header's Vertical pill now also recognises an
  HEVC vertical canvas.
- **Arcade style draws accents and curly quotes.** "¡Volvé!" and "We’ll" show
  as VOLVE and WE'LL instead of dropping the letters.
- **Dashboard:** unsaved System edits survive saving a destination or the
  password; saving a destination no longer replays the tab's animation;
  arrow-key style changes show the save bar; Space on a focused button or
  inside a dialog no longer arms or stops the delay; a log source filter
  that empties resets to all sources; End now reports failures in the
  dashboard and the dock; the panel refits when the crash-protection banner
  appears.
- **Twitch no longer loops on "connection aborted" after OBS reconnects
  during crash protection.** When OBS dropped with no Enhanced Broadcasting
  session to keep and then started a fresh one, the reconnect threw that new
  session away as stale. Twitch then got the multi-track stream on its plain
  ingest and refused it on every retry. The same happened when OBS took
  back the kept session and the hold ran out, or was ended, before OBS
  started publishing on it.
- **A frozen OBS that recovers just after crash protection's deadline is
  reported as ended, not as back in time.** Its first frame could beat the
  deadline check and post "OBS is back, live again" for destinations that
  had already ended.
- **A delay always goes on air, and never shorter than you set.** A 1 s
  delay, or a 2 s delay with a 4 s keyframe interval, counted as "close
  enough" to live, so viewers kept watching live while the dashboard said
  delayed. A delay now lands on the newest keyframe at least that old, so it
  can run up to one keyframe interval longer than set, never shorter.
- **Raising the delay on air jumps back once.** It could jump back twice
  and show viewers the same stretch again.
- **An OBS restart mid-delay never puts viewers on live.** With crash
  protection off, destinations came back live and then jumped back once the
  buffer refilled. They now wait for the buffer to reach the delay.
- **A destination added mid-delay starts delayed** with long keyframe
  intervals too, instead of airing live.
- **A delay longer than the buffer holds no longer gets stuck.** Only the
  dashboard checked a delay against the buffer size; a hotkey, a MIDI pad,
  auto-arm or a bitrate that rose after arming could ask for more than it
  holds, and then the delay never filled: destinations waited forever and
  ones already on air stalled. A full buffer now counts as ready, the delay
  runs at what it holds, and the log says so.
- **A delay no longer replays the same moment over and over** when the
  encoder's keyframes turn out further apart than first measured (OBS's
  "auto" keyframe interval, right after a restart).
- **Crash protection plays out what's airing.** When its time runs out while
  the delay is still airing, the rest airs in full before the stream ends,
  as promised. **End now** ends at once. A frozen OBS that outlasts the
  hold ends the stream too; it used to replay the delay's last seconds in a
  loop.
- **Coming back from a freeze keeps the full delay.** The delay rebuilds from
  OBS's first keyframe, not its first frame, so it no longer rejoins short
  of the delay.
- **A destination switched on during crash protection joins the reconnect
  screen** instead of waiting for OBS.
- **"Track 2" destinations get only the clean track.** With OBS sending both
  tracks, a YouTube or Kick destination set to the VOD / clean track also
  got the live one mixed in, copyrighted music included (since 0.1.13).
- **The VOD unlocker script works without Enhanced Broadcasting.** With EB
  off, OBS's own stream setup freed the script's VOD audio encoder right
  before going live, so OBS sent one audio track and the Twitch VOD had no
  separate audio. Re-download the script from **System -> Twitch & OBS ->
  Twitch VOD audio** and replace the old one in OBS. It now also logs a
  warning when the VOD track goes missing, without needing verbose logging
  (thanks **adTexaz** on Discord for the report and the logs that tracked
  it down).
- **Editing a live destination restarts it cleanly.** A new URL, stream
  format or audio track takes effect right away with a proper goodbye to
  the platform. Switching to Vertical mid-stream used to corrupt the picture
  until the next cut, and audio track changes waited for the next restart.
- **A platform that accepts and then drops the stream** is retried with a
  growing backoff instead of every second, and a platform that never answers
  a connect is retried after 20 s instead of showing "connecting" forever.
  The reconnect counter now counts only real drops.
- **Restarting a hung OBS works.** A publisher that stopped sending video
  hands over to a new one instead of locking it out until its connection
  dies.
- **A stopped destination no longer holds the buffer back**, which let the
  buffer grow to its full size.
- **Hardened ingest.** Oversized commands, half-sent messages and idle
  connections that never publish are cut off before they can use lots of
  memory, and refused publishes are logged at most every 10 s. The local
  test sink now listens on this computer only.
- **Keyframes are read more carefully:** an encoder's end-of-stream marker is
  no longer taken for a keyframe, and streams with short NAL lengths get cut
  points. Custom RTMP servers that reject part of the publish setup
  InstantClone sends (some answer it with an error) no longer fail the
  connection.
- **No backward timestamp when OBS reconnects within half a second**, and a
  new stream header mid-stream now goes out before the frame that needs it.
- **Your settings survive a settings file that can't be read.** A file
  saved from Notepad as ANSI with an accent in it, or one briefly locked by
  antivirus or OneDrive, used to start InstantClone on defaults and save
  them over every destination and stream key. Now a stray byte only costs
  that character, a locked file is retried, and a file that still can't be
  read is copied to `.unreadable` and never overwritten at startup.
- **A deleted destination stays deleted.** Removing your last destination
  brought back an enabled "Main" one on the next launch.
- **A malformed video frame can no longer close InstantClone.** A frame
  ending in an empty NAL unit crashed the app mid-stream. The RTMP ingest
  also no longer reserves memory for data a client only announces.
- **Enhanced Broadcasting destinations start on a clean picture.** A
  destination joining a multitrack stream could start on another track's
  keyframe and show blocky video until the next one.
- **A broken control request no longer disarms the delay.** A `POST /arm`
  with an unreadable body, or one cut off before its end, used to run as if
  it had no arguments. It now gets an error and changes nothing.
- **The OBS dock and Stream Deck token no longer see custom RTMP URLs**,
  which often hold a stream key. The dashboard still shows them for editing.
- **OBS's service list stays valid.** Registering InstantClone into an OBS
  with no services wrote invalid JSON, a failed refresh could list
  InstantClone twice, and every refresh added a blank line.
- **The OBS VOD track setting sticks** when OBS's settings file has the same
  section twice.
- **Update checks see every newer version**, including `beta.10` after
  `beta.9` and versions tagged with build info.
- **Custom RTMP destinations accept IPv6 addresses** like
  `rtmp://[::1]:1935/app/key`, and a URL with no stream key is reported
  instead of publishing with an empty one.
- **Servers that send AMF0 dates or long strings** in their replies no
  longer drop the connection.
- **No false "1920p" warning for Kick** when the main canvas is portrait.
- **Ending a stream now reaches the platform as a clean stop.** InstantClone
  sent the platform its goodbye and closed the connection straight away,
  and the closing could throw that goodbye away before the platform read
  it, so the platform saw a dropped stream instead. It now closes only
  after the platform has read it (or after 1 second).
- **The old "VOD + EB" desktop shortcut no longer edits OBS 32.2+.** On
  those versions it can't turn on Enhanced Broadcasting for Custom RTMP, so
  it now only opens OBS and the log points to the InstantClone service and
  the VOD unlocker script.
- **Editing a Twitch destination could reset its pinned ingest to Auto.**
  The first time the editor opened after loading the dashboard, the region
  list arrived after the saved value was applied, so saving wrote Auto.
- **The Twitch mobile-risk pill never appeared.** It looked for a platform
  field the live state doesn't carry.
- **The VOD + EB setup button reset a destination's audio track** to Auto.
- **The header's Vertical pill stayed on after OBS stopped.**
- **Destination save errors are shown as plain text,** and a save that
  gets no answer from the app says so instead of doing nothing.
- **Hovering a blue button turned it grey** with near-invisible text, on
  every primary button in the dashboard (Save, Arm, Add destination...).
  Amber warning buttons lost their colour on hover the same way.
- **Buttons hovered green while a delay was arming.** The hover colour
  blended the accent with the stream state's colour, and cyan plus amber
  came out green. Each state now hovers in one clean colour: amber while
  arming, green while active, the accent otherwise.
- **The bitrate stuck at its last value after OBS stopped** (the header and
  graph kept showing, say, 17.40 Mbps with OBS offline). It now drops to 0
  a couple of seconds after data stops, and a destination's rate does the
  same.
- **"… Applying" lingered for 2.5 s after Cut or Disarm** even when the app
  answered at once. It now clears as soon as the new state arrives, and
  reads "Applying" with the dots used elsewhere. The OBS dock no longer
  flashes Arm for a moment after Cut delay (the delay stays armed, so it
  goes straight to Activate).
- **Idle destination cards squeezed their message** into a narrow column
  beside the counters. The counters now drop to their own line.

### Polish

- **System is organized by topic.** General, Crash protection, Controls
  (hotkeys and MIDI), Twitch & OBS, Access (ingest key, password, ports,
  LAN), Alerts & logs, and About. Behavior used to hold six unrelated
  things while three tabs held one each.
- **Find a setting.** Type in System's search (or press **/**) and it
  opens the right tab and highlights the section. It knows the words
  people use, like "keybind", "brb" or "port".
- **A save bar that follows you.** It stays on screen while there are
  unsaved changes, with **Discard** to undo them, and the page asks before
  you close it with changes unsaved.
- Each tab's scroll area now ends inside the window instead of under it.
- **Destination cards say what they're doing.** "Goes live when OBS does",
  "Connecting…" or "Off. Switch it on to stream here." instead of a dash,
  frames, cuts and reconnects in words once there is something to count,
  and one pulse in the platform's colour when a destination goes live.
- **Platform logos.** Twitch, YouTube and Kick show their own marks in their
  colours on destination cards, the platform picker and the setup wizard;
  Restream, Custom and the test sink get a clear symbol each.
- **A roomier destination editor.** Two columns on wide screens (name beside
  platform, server beside stream key, format beside audio), one on narrow
  ones, and a full-screen sheet on phones. The header shows the platform's
  logo and an Enabled switch, and Save stays in view while the rest scrolls.
- **Livelier fields and buttons.** Inputs glow softly when focused and their
  label lights up with them; buttons lift a touch on hover. Both pick up the
  stream state's colour: cyan when idle, shifting toward amber or green.
  Dropdowns open as a styled list that fades in, with a turning arrow and a
  check on the current choice (older browsers keep the native list).
- **The aurora, reworked.** Five soft pools of light circle slowly behind the
  whole delay panel, each at its own size, speed and direction, so the
  colours keep folding into each other. They take the stream state's colour
  (grey offline, amber buffering, cyan armed, green delayed), and while
  buffering the light grows as the buffer fills. The page top glows faintly
  with it, the panel's top edge catches the light, and each state change
  blooms from the number. Buttons and cards pick up a subtle lit edge too.
  It holds still with the system's reduced-motion setting.
- **Clearer at a glance.** Larger section titles, labels and stats numbers,
  bigger tab icons with the open tab in the accent colour, and screens that
  explain themselves when there's nothing yet (Stats before OBS streams, an
  empty Profiles list).
- **A log you can read.** Every event is a row with its time and source;
  errors are red, warnings amber, good news green. Filter to Problems or
  Errors (with counts), one source, or any text, and jump back to the latest
  line after scrolling up.
- **A friendly start.** With no destinations yet, the Destinations tab asks
  where you stream and opens the form with that platform picked.
- **Motion that guides the eye.** Cards and sections ease in one after
  another when a tab opens, and buttons give a small press. All of it
  switches off with the system's reduced-motion setting.
- **A delay panel that answers back.**
  - The main button eases between Arm, Activate, Adjust and Cut instead of
    snapping, and when only the number changes, only the number flips.
  - The delay field rolls its digits up or down as you step through values.
  - − at 0, + at 600 or a typed 700 light up the range, and a typed value
    past 600 settles on 600.
  - A profile too big for the buffer says why when clicked, instead of
    hiding it in a tooltip.
  - "Waiting for OBS" visibly listens, and the button blooms once when OBS
    connects.
  - Clicking a profile sends a spark into the button it arms, and the armed
    profile fills in.

  All of it plays only on a real change, never on the dashboard's 4× a
  second refresh, which now writes nothing when nothing changed. Reduced
  motion keeps the colour cues and drops the movement.
- **The status pill glides.** Its words change in step with its colour, and
  it eases to its new width instead of jumping. The delay readout also stops
  rewriting itself on every refresh when nothing changed.
- **The OBS dock, reworked for mid-stream use.**
  - While the buffer fills, the main button counts down ("Ready in 0:23")
    and fills toward Activate, instead of a spinner that restarted four
    times a second.
  - During a crash hold the dock says **Holding** (not Active and Offline
    at once), and the hold card shows the countdown, how many destinations
    are on the reconnect screen, and **End now**. It takes the place of the
    delay controls, which step aside until OBS is back. A dock without
    them, like a destinations-only dock, shows the card on top.
  - Destinations show when they are on but not streaming yet ("Connecting…"
    in amber) and when they are on the reconnect screen, instead of the
    same grey dot as off. They follow the live state instead of a 4 s
    refresh, so a "Turn off?" no longer vanishes before you can confirm.
  - The status chip glides between states, the number pops only on a change
    you made (not while the buffer counts up), and the idle "0 s" sits
    together as "0s" without moving the +/− buttons.
  - Like the dashboard, the dock now writes nothing when a refresh changes
    nothing.
- **Add destination** is a tinted button with a real plus icon.
- The log wraps long lines instead of cutting them off, and stops jumping
  to the bottom while you are reading older lines.
- Destination cards in a row line up, the frame, cut and reconnect counters
  have a tooltip, and the "+ Add" tile keeps keyboard focus.
- The destination editor shows the vertical setup as two steps, only when
  Vertical is picked, and folds the audio track details away.
- The OBS tab recommends a GPU encoder and notes that Custom RTMP can't use
  Enhanced Broadcasting on OBS 32.2 and newer.

## [0.1.14] - Hotkeys and MIDI for the delay, a dashboard password, and Linux builds

### Drive the delay without alt-tabbing

Arming a delay meant leaving the game to find the dashboard, which is the
one moment you cannot afford to be looking somewhere else. Five actions are
now bindable to a global hotkey, a MIDI pad, or both (thanks **@4amMagic**
on X for the idea!).

- **Five bindable actions.** Delay on/off, arm or disarm the buffer,
  activate the armed delay, cut back to live, and schedule a cut for the
  moment the current live edge airs. The arm key toggles: press it again to
  free a buffer you armed by mistake. It refuses to disarm while a delay is
  on air, since that would drop every viewer to live - **Cut to live** is
  the key for that. All configured in **Settings**, and re-registered
  the instant you save through the tray's message loop, so nothing needs a
  restart.
- **Hotkeys fire under a fullscreen game.** Registered with Win32
  `RegisterHotKey`, so a binding lands while OBS or the game holds focus.
  Every binding must carry at least one modifier: a bare keypress mid-match
  can never trip a delay action by accident, and that requirement is the
  whole misclick guard.
- **Modifier-plus-key only, deliberately.** Full chords would need a
  low-level keyboard hook, which is the same API a keylogger uses and gets
  an unsigned binary flagged by AV vendors. Not a trade worth making for
  five actions.
- **MIDI with a learn mode.** A background listener (winmm) watches every
  MIDI input device, so a deck or pad is bound by pressing it rather than by
  hunting for a note number. Note-on with velocity 0 is a note-off in
  disguise and is ignored, and a control change only counts as a press at
  value 64 or above, so releasing a button never double-fires. Both paths
  route through the same action handler as the keyboard, so a pad and a
  hotkey behave identically. Marked experimental for this release: it works,
  but it has had far less real-world use than the rest of the app.
- **One control, one action.** Binding a combo or a pad that another action
  already holds moves it, rather than leaving a second entry that the
  dashboard shows as bound and that could never fire: Windows refuses the
  second registration of a combo, and a MIDI signature matches the first
  action that claims it. The MIDI toast names the action it was moved off.
- **A combo another app owns says so on the row.** Windows refuses to
  register a hotkey somebody else holds (try Win+L), and the binding then
  sits in Settings looking set while nothing ever fires. The row now flags
  it and the field turns amber, updated live, so the fix is one keypress
  away instead of a hunt through the log.
- **Recording a combo no longer fires it.** A registered hotkey is handed to
  us by Windows instead of to the focused window, so pressing an already
  bound combo in the capture field ran its action and the field never saw
  the key - rebinding one was impossible. Global hotkeys now stand down
  while the dashboard is recording, and come back when it commits, cancels,
  leaves the tab or closes the page. The backend holds a 30 second deadline
  rather than a flag, so a dashboard that dies mid-capture costs one window,
  never a session without hotkeys.
- **A combo that other apps use warns you.** A global hotkey is taken from
  every app on the machine, so binding Ctrl+V means paste quietly stops
  working everywhere until InstantClone quits. Recording one of those now
  says so, and still binds it - it is your machine.
- **You can see which binding fired.** Press a hotkey or a pad and the
  dashboard flashes that row and toasts what ran, so a press that landed
  while you were looking at a game is still visible when you come back. A
  refusal flashes amber and carries the reason instead.
- **Two controllers, different bindings.** A mapping records which device
  it came from, so pad 1 on one deck and pad 1 on another are two different
  controls even though both send note 36 on channel 1 - which is what half
  the controllers ever made send. The row shows the device, and a mapping
  written by hand without one still matches any device.
- **Pick which MIDI device listens.** The listener took every input it could
  open, so a keyboard or a control surface sharing the desk could fire delay
  actions of its own. **Settings → MIDI controller → Listen to** narrows it
  to one device, and the line underneath says what is actually being heard -
  including when the device you picked is unplugged, which used to read the
  same as listening to it.
- **A refused action tells you why, where you are.** Press activate before
  the buffer is ready, or arm while a delay is on air, and a tray balloon
  says so. Only refusals raise one - anything that worked stays silent, so
  a balloon never lands on a display-captured scene during normal use.
- **A delay armed by pad or key survives a restart.** Those paths run
  outside the dashboard, which is what used to write the delay state to
  disk, so they now ask the runtime to persist on their behalf.

Windows only for now. The config fields parse and round-trip everywhere, so
a config shared with a Linux build stays valid, and the dashboard hides the
sections on a build with no backend rather than showing dead controls.

- **Updating repairs your OBS service entry by itself.** The entry
  InstantClone writes into OBS carries the addresses OBS uses to reach it, and
  0.1.13 wrote an IPv4 literal there. That still works unless OBS's **IP
  Family** is set to IPv6, where it cannot resolve at all - and until now
  fixing it meant noticing the **Register** button had quietly changed back
  and pressing it. If you had registered before, it is repaired for you.
  Updating with OBS open is fine: OBS keeps that file in memory and writes it
  back when it closes, so the repair waits for that and lands before the next
  time OBS reads it. Your current session is unaffected either way, and an
  entry you never made, or deliberately removed, is left alone.

### Lock the dashboard down, and run it on Linux

Two things this release ships that are easy to miss, because neither is on
the delay path.

- **Optional dashboard password.** Off by default and nothing changes if you
  leave it that way. Turn it on in **System → Network** when the dashboard is
  reachable from anywhere but your own machine. Hashed with PBKDF2-SHA256 and
  a per-install salt, with rate limiting and a lockout after repeated failed
  attempts; the first password can only be set from the local machine.
  **If you forget it,** delete the `dashboard_password_hash=` line from
  `instantclone.config.json` next to the exe and restart. There is no reset
  button, by design: a reset button reachable from the network is not a lock.
- **Optional ingest key.** Also in **System → Network**. Requires OBS to send
  a matching stream key before a publish is accepted, which is what stops a
  second machine on your LAN from pushing into your delay when you have
  turned on "listen on all interfaces".
- **OBS dock token.** The dock gets its own least-privilege credential rather
  than your password, so a docked panel inside OBS cannot change settings.
- **Overlays keep working under a password, and read only what they draw.**
  An OBS browser source cannot log in, so an overlay pointed at the
  dashboard's data feed would have painted once and frozen the moment you set
  a password, silently. Overlays now have their own read-only feed carrying
  just the numbers they render: phase, the delay figures, buffer fill, cut
  count, bitrate, and one liveness flag per destination. It is deliberately
  narrower than the dashboard's, so your destination names, ingest URL and
  machine stats never reach a page that is composited into your stream. It is
  also read-only in the strict sense: reading it gives no way to arm,
  activate, cut, or go live. An overlay is a picture, not a remote control.
- **Linux (x86-64) builds are published.** `instantclone-v0.1.14-linux-x64`
  runs headless on a VPS or on an Ubuntu desktop. There is no system tray
  there, so the dashboard is the whole control surface and Quit and Restart
  live in its System tab. Global hotkeys and MIDI stay Windows-only, since
  both sit on Win32 APIs. For anything network-facing, pair the dashboard
  password with TLS through a reverse proxy.
- **A malformed request could disarm a live delay.** A `Content-Length` the
  server could not parse was read as "no body", and several POST routes treat
  a missing argument as an instruction - `POST /arm` with no `ms` is a disarm.
  So a corrupt request did not fail, it dropped the delay. The server now
  answers 400 for a body it cannot read honestly, including two
  `Content-Length` headers that disagree and a `Transfer-Encoding` it does not
  implement. Found by fuzzing the running dashboard, which returned 200 to
  `Content-Length: -5`.
- **Linux fixes found by auditing every platform split before release.**
  Three places assumed Windows and quietly did nothing elsewhere. A binary
  installed the normal Linux way, in `/usr/local/bin`, anchored its working
  directory to that root-owned folder and then could not create its buffer -
  it did not start at all; it now keeps its files where you launch it from.
  TCP keepalive was a no-op on Linux, and since keepalive is off by default
  there, a publisher whose machine lost power stayed "connected" forever
  instead of dropping after ~60 s. And the buffer error listed Windows causes
  ("a folder Windows protects") to Linux users reading `Permission denied`.
- **One-click update works on Linux too.** The About tab's update button
  downloads the Linux binary, checks it against the release's
  `SHA256SUMS.txt`, marks it executable, swaps it in and relaunches - the
  same verified path Windows has had, and it will not run an image whose
  checksum does not match. Both binaries ship under one `SHA256SUMS.txt`,
  so a 0.1.13 install updating to 0.1.14 still finds its own line.

### Fixes

- **Nothing to delay now means nothing happens, and it says so.** With no
  encoder connected the buffer cannot fill, so arming dropped you into
  "preparing" forever and activating was a countdown that never moved. Every
  surface - hotkey, MIDI pad, dashboard, dock - now refuses to build a delay
  while nothing is publishing, with one message that names what it is
  waiting for. Anything that *removes* delay still works, because OBS
  crashing mid-delay is exactly when someone needs to cut back to live.
  Auto-arm on connect is unaffected: it fires on the connect itself, when a
  publisher is already there.
- **"Start with Windows" died at launch with "Access is denied (os error
  5)".** Turning the setting on and logging back in popped the buffer-file
  error before InstantClone ever came up (thanks **@GM0NIE** on X for the
  report). Windows launches startup entries from `C:\Windows\System32`, and
  every default path we use is relative to wherever we were started from -
  so the config sitting next to the exe was never read (every setting
  silently back to its default) and the delay buffer was aimed at a folder
  no unelevated program may write. InstantClone now anchors itself to the
  folder holding the exe before it touches a single file, so autostart, a
  shortcut and a plain double-click all keep the same files in the same
  place. Two exceptions keep that from being a surprise: if the folder you
  launched from already holds a settings file, that is your install and it
  is left where it is, so upgrading never hands you a factory-fresh copy
  while your real config sits untouched a few folders away; and on Linux,
  where the binary usually lives somewhere root-owned like /usr/local/bin,
  it anchors only if it could actually write there. The buffer error dialog
  also reports the full resolved path now instead of `./instantclone.buf`,
  so a genuinely unwritable folder names itself, with causes listed for the
  platform you are on. Set `CONFIG_PATH` to keep your own layout.
- **The clear button on a MIDI mapping did nothing.** It reported success,
  emptied the row, and left the mapping in place: the pad kept firing its
  action and the row came back on the next dashboard load. The config route
  simply did not accept `midi.<action>` keys, only `hotkey.<action>` ones,
  so there was no way to unmap a control at all. Both now go through one
  allow-list with a test that fails if the two ever drift again.
- **A learn request nobody finished could bind a control days later.**
  Learn mode swallows the next press instead of running it, and closing the
  tab left it armed forever: a pad press mid-stream vanished, and the next
  time the dashboard opened it was committed as a binding. Learning now
  stops when you leave the System tab, hide the tab or close the page, and
  the listener expires it after 30 seconds regardless, for the browser that
  is killed outright and never gets to say so.
- **Hotkeys were torn down and rebuilt on every arm, activate and cut.**
  Each of those writes the delay state, and any settings write re-registered
  the whole set: a press landing in that window was lost, and a combo owned
  by another app repeated its warning in the log all session. It now
  re-registers only when a binding actually changed.
- **A MIDI controller swapped between polls went unnoticed**, because the
  listener only reconciled when the device *count* changed. It compares the
  device names now, and retries a controller that another app held open at
  startup instead of waiting for the count to move.
- **The IPv6 ingest listener could retry a port forever.** If something else
  owned `[::1]:1935` for good, that leg retried once a second for the rest
  of the session with nothing said in the dashboard. It now retries for 30
  seconds (long enough for a restart to hand the port over), then logs one
  line and stops. IPv4 is where all but a handful of setups connect and it
  is unaffected either way: that leg still retries forever, because giving
  up there would mean no ingest at all.
- **The Register button could stick on a services.json OBS had rewritten.**
  We found our own entry by walking backwards from its name to the nearest
  `{`, which lands inside a string when any key ordered before `name` holds
  one - a `url_template` carrying `{stream_key}` is exactly that shape. The
  span then covered something that was not our entry, so registration always
  read as stale. It is a single string-aware pass now, which returns the
  object that actually encloses our name whatever the key order.
- **"Failed to connect" when OBS is set to IP Family = IPv6.** OBS reported
  `Error reaching host. Make sure that the interface you have bound can
  access the internet...`, which points at a firewall and is the wrong place
  to look (thanks **@GM0NIE** on X for the report and for testing the fix). 
  **Settings -> Advanced -> Network -> IP Family** is handed straight
  to `getaddrinfo` as the address family, and `127.0.0.1` does not resolve
  under IPv6 - the lookup fails with `WSAHOST_NOT_FOUND`, and librtmp
  relabels it as an unreachable host because a bind IP is set. Two things
  were wrong on our side: the address we hand OBS was an IPv4 literal, and
  we only ever listened on IPv4, so a resolvable name would have found
  nothing waiting.

  The ingest now listens on both families, and the server we register is
  `rtmp://localhost:1935/live`. `localhost` resolves under either setting,
  and OBS races every resolved address, so one entry covers both without
  asking you to pick. IPv6 is best effort: a machine with it disabled logs
  one line and carries on over IPv4 exactly as before. **Re-register the
  server in Settings after updating**, or pick the refreshed entry in OBS,
  since the old IPv4-literal entry stays until you do.
- **The Register button could stick on "registered" with no way back.** The
  check compared against the whole of `services.json`, so an entry named
  like ours living inside another service's server list pinned the button
  permanently. It now looks only at our own entry.
- **Registering could target the wrong OBS profile.** We located the active
  profile by its display name, but that is not the folder name: OBS
  sanitises the folder and records it separately. A profile whose name
  contains a character OBS strips resolved to a path that does not exist, so
  registration silently landed nowhere. It now reads the recorded directory,
  and falls back to matching profiles by name for older layouts

- **A delay running for 49.7 days straight would empty its own buffer.**
  RTMP timestamps a stream in unsigned 32-bit milliseconds, which rolls over
  every 49.7 days. Audio and video interleave and cross each other by a few
  milliseconds constantly, so at the instant the counter rolls, one track is
  over the line and the other is not - and the tag still carrying a pre-roll
  timestamp was read as if it belonged to the new cycle, landing it 49.7
  days in the future. The buffer trim measures everything it holds against
  the newest timestamp it has seen, so that one late audio tag put the
  cutoff past every frame in the ring and evicted the whole delay at once,
  dropping every viewer to live with no way back short of a restart. Only
  reachable by streaming without interruption for seven weeks, which is the
  unattended-relay case rather than the streamer one. Found by a new
  10,000-hour simulation, not in the wild.

- **A stream key or webhook URL with non-Latin characters crashed the app.**
  The redaction that hides a key on the dashboard counted bytes where it
  should have counted characters, so a value containing any multi-byte
  character (Japanese, Cyrillic, an emoji) cut one in half and took the whole
  process down. Because the value was already saved, it then crashed again on
  every dashboard load until the config was hand-edited. Present since the
  first release.
- **A recording path with an accent could stop the local sink from starting.**
  `instantclone sink --file <path>` prints the path in a fixed-width banner,
  shortening it to fit by counting bytes rather than characters. A path long
  enough to need shortening whose accent happened to straddle the cut took the
  process down before it ever listened. Same byte-versus-character mistake as
  the key redaction above; this was the last copy of it in the codebase. The
  banner's right-hand border now lines up for accented paths too, which it
  never had. Present since the sink shipped.
- **The overlay URL accepted more than a language code.** `/overlay?lang=`
  was written straight into the page it returns, so a crafted link could run
  script inside the overlay's page on InstantClone's own origin, which is
  enough to read your stream key or repoint a destination. The language is
  now checked against the list we actually have translations for, the same
  way the style parameter already was. Present since overlays shipped.
- **Video could be pushed into the delay without publishing first.** The
  stream key, and the optional ingest key with it, is checked when a client
  sends RTMP `publish`. A client that skipped that command and sent video
  frames anyway had them accepted, so the ingest key could be walked around
  and a second sender could interleave frames into your buffer. Media is now
  ignored until the connection has published. Only reachable with "listen on
  all interfaces" turned on. Present since the first release.
- **A stray early timestamp could empty the buffer at any moment.** The
  same 49.7-day arithmetic had a second way in that needed no waiting: a tag
  stamped before the session's first one has no earlier cycle to belong to,
  and was read as 49.7 days into the future instead, which the buffer trim
  then measured everything against. Reachable by anything that can publish
  to the ingest port, not only after seven weeks of uptime. The first tag of
  a session now sets the timeline and anything stamped before it is pinned
  to the present rather than launched past it.
- **Recording your first MIDI binding works on a fresh install.** Devices are
  only held open once something is bound to them, but the Learn button was
  checking whether a device was open rather than whether one was plugged in,
  so on a config with no bindings yet the two waited on each other and the
  first mapping could never be made. Caught by a pre-release review, not in
  the wild.
- **The tray drops its "Launch OBS (VOD + EB)" item.** It came from before
  the InstantClone service existed, when Enhanced Broadcasting on a custom
  RTMP server had to be switched on by launching OBS with a `--config-url`
  flag. The registered service now carries that configuration itself, so
  picking **InstantClone** as your service in OBS *is* Enhanced
  Broadcasting, with nothing to launch specially. The other half of the item
  wrote OBS's built-in VOD-track flag, which OBS 32.2 locked to Custom
  services - a VOD track comes from the unlocker script now. The item did
  neither job any more, so it is gone rather than misleading.
- **InstantClone no longer takes your MIDI controller hostage.** A MIDI
  input is exclusive on Windows: while one program holds it, nothing else
  can open it. The listener was opening every input device on the machine at
  startup whether or not anything was bound to one, so upgrading could have
  taken a controller away from the DAW or plugin host already using it. It
  now holds a device only while there is a binding to serve, or a learn
  waiting for a press, and hands it back when the last binding is cleared.
  Listing devices to choose from opens nothing, so the dropdown still fills.
- **A MIDI device could be selectable and never match.** The device name was
  cleaned one way when stored inside a binding and not at all when stored as
  the selected device, so a controller whose name contained the character
  that separates a signature from its device could be picked in the dropdown
  and then silently never fire. Every path now cleans the name identically,
  and the selected name is bounded like the one in a binding.

### Internal

- **The delay actions now build on every platform.** Toggle, arm, activate,
  cut and cut-after are plain state-machine code with no system call in
  them, but they were compiled only on Windows because the only things
  driving them (the tray's hotkey loop, the MIDI listener) are Windows-only.
  That left the Linux CI job compiling a different controller and skipping
  ten of the tests covering the newest logic. They are one clearly named
  block now, built and tested everywhere, with the platforms that have no
  driver yet declaring that rather than hiding it behind conditional
  compilation.

## [0.1.13] - Twitch VOD audio on the InstantClone service + per-destination audio routing

### Twitch VOD audio, unlocked with an optional script

OBS hardcodes its built-in **VOD Track** to the service literally named
"Twitch" (`ServiceSupportsVodTrack == {"Twitch"}`), so it was unavailable
while using the InstantClone service. A tiny optional OBS script now unlocks
it on *any* service, with no config spoofing and no plugin.

- **One-click VOD unlocker.** A new **System -> Behavior -> Twitch VOD audio
  unlocker** card (and the Twitch destination editor) downloads
  `optional-vod-unlocker.lua` straight into OBS's scripts folder. You add it
  once via **Tools -> Scripts**, and OBS starts sending a second audio track:
  the script attaches the same AAC encoder OBS's own VOD Track would, just
  without the service gate. **Required on OBS 32.2+** (that release locked the
  built-in VOD Track to Custom services); older OBS can still use the classic
  checkbox, and the dashboard steers you based on your detected OBS version.
- **Wizard rework.** The Twitch step now explains the script flow and no
  longer flips the legacy VOD-audio flag, so new setups don't trip the old
  IVS-override path.

### Per-destination audio track routing

Once OBS sends a second audio track, each destination picks what it receives.

- **Audio track selector.** Per destination: **Auto**, **Both** (Twitch VOD),
  **Track 1** (live) or **Track 2** (clean). Send the music-free track to
  YouTube to dodge copyright while Twitch keeps both, or the live track to
  Kick. Only Twitch consumes a second audio track, so every other platform
  always receives a single, flattened track (AAC is rewritten to legacy so
  every ingest accepts it), mirroring the existing video-side flatten. If the
  chosen track isn't being sent, the live track is used instead, so a
  destination never goes silent. Defaults to **Auto**, so existing
  destinations are unchanged.

### Fixes

- **Permanent "update available" nag.** The 0.1.12 build reported itself as
  0.1.11 (its package version was never bumped), so its update check flagged
  an update forever. The version now tracks the release and the About tab
  shows the real number.

## [0.1.12] - Kick RTMPS egress + per-streamer Server URL

### Kick now works (RTMPS egress)

Kick was never reachable before: the egress spoke plain RTMP on a hardcoded
host, but Kick ingests over **RTMPS** (TLS on :443) and hands each streamer
their own **Server URL** in the dashboard. Both are fixed.

- **RTMPS egress.** A destination whose URL is `rtmps://` now transparently
  upgrades the egress socket to TLS before the RTMP handshake, reusing the
  same `native-tls` (schannel) backend already linked for the HTTPS webhook
  client - no second TLS stack, ~120 KB of binary growth rather than the
  ~1.4 MB a rustls + ring stack would cost. Plain `rtmp://` destinations are
  unchanged.
- **Kick is a paste-your-Server-URL platform.** The destination form and the
  first-run wizard both show a **Kick Server URL** field (copied from the
  Kick dashboard: Settings -> Stream) alongside the stream key, validated
  and with a link to the dashboard. There is no hardcoded host, because the
  Server value is per-streamer. If you leave the `/app` path off, it is
  added for you (Kick's ingest app is always `app`).
- **Custom RTMP accepts `rtmps://` too.** Any TLS ingest (a non-standard
  Kick host, Facebook, etc.) works through the Custom platform now.
- **Simulcast is unaffected.** Kick over RTMPS runs alongside Twitch over
  plain RTMP on independent per-destination connections; a Twitch Enhanced
  Broadcasting ladder is still flattened to the single primary H.264 track
  for Kick automatically.

### Wizard fix

The OBS-wiring step showed a duplicate "I've set this up in OBS" button on
its optional Step 2 ("Check it's connected"), and the validation nudge that
highlights the confirm button pointed at that hidden Step 2 copy. Removed
the duplicate and moved the id onto the real Step 1 button, so the nudge now
draws the eye to the button you can actually see.

## [0.1.11] - Encoder compatibility warnings, Start with Windows, adaptive re-cut, and UX polish

### Encoder compatibility warnings

InstantClone now measures what OBS is actually sending and says something
only when it will bite one of your **enabled** destinations.

- **Keyframe interval** is measured from the IDR index (mean of the first
  5 gaps, then frozen for the session) and flagged above 2.6 s. OBS's
  "auto" typically lands at 4 s, which causes rebuffering on Kick and
  YouTube. The 0.6 s of headroom means a correctly-set 2 s stream, which
  measures ~2.0-2.1 s in practice, never trips it.
- **Resolution** is decoded from the SPS and checked against Kick's 1080p
  ceiling.
- **Codec** is flagged when HEVC/AV1/VP9 is heading for Kick's H.264-only
  ingest. Twitch and YouTube are deliberately excluded - Twitch negotiates
  codecs under Enhanced Broadcasting and YouTube has HEVC ingest paths, so
  warning about either would risk a false positive.

The design constraint was not adding clutter: **nothing renders when the
stream is healthy**, every problem collapses into a single line naming the
affected platforms (never per-check badges), disabled destinations and the
local sink are ignored, and the line is dismissible. Dismissal is keyed by
the message, so fixing one problem and hitting a different one brings the
strip back on its own. Custom RTMP gets no opinion at all - we have no idea
what a user's own ingest wants.

The measurement freezes once its sample budget is spent, on purpose. A
value that keeps drifting is what made the buffer-capacity gate strobe in
0.1.10, and a warning that flickers mid-stream is worse than no warning.

### Start with Windows

**System → Behavior → Start with Windows** registers InstantClone under the
per-user `Run` key (HKCU, so no elevation) with `--no-browser`, so it waits
in the tray at login instead of throwing a dashboard tab at you.

The registry entry is its own source of truth rather than a mirrored
setting: Windows gives users their own switches for startup entries (Task
Manager's Startup tab), and a stored copy of the flag would sit there
claiming "on" after someone turned it off elsewhere. Enabling always
rewrites the command, so an entry left behind by a previous install
location gets corrected instead of pointing at a missing executable.

### LAN exposure warning

The **LAN access** toggles now say what they actually do. The control API
has no authentication - the CSRF guard blocks cross-origin browser POSTs,
but a direct request (curl, Stream Deck) carries no `Origin` header and is
allowed through by design so CLI integrations keep working. On loopback,
the default, that is exactly right. Exposed to a LAN it means anyone on the
network can change the delay, cut, and edit destinations, and the ingest
port accepts any stream key. Both toggles remain off by default; the
warning appears only while one is ticked.

### Fixes

- The keyframe-interval sampler discarded the real first keyframe of every
  session. It used `first_idr_ts_ms == 0` as its "not started yet"
  sentinel, but an RTMP session normally starts at timestamp 0, so the
  window re-opened on the *second* keyframe and every subsequent mean was
  computed from the wrong origin. Caught by its own regression test before
  shipping; the window now has an explicit flag.
- The compatibility strip's dismissal is scoped to the publishing session:
  it clears when the stream stops, so a new session that hits the same
  problem warns again instead of inheriting a stale dismissal.
- The one-click updater now confirms before restarting while OBS is
  publishing, matching the tray Quit guard - an update tears down every
  egress the same way a quit does.

### Dependencies

- `tokio` 1.52.3 -> 1.53.0, `bytes` 1.12.0 -> 1.12.1.

## [0.1.10] - Improving visuals, adding "sink" test mode as destination, UX improvements and OBS dock

### Customizable OBS browser dock

A composable, per-slot browser dock so you can drive InstantClone from
inside OBS without opening the full dashboard - competitive players keep
the CPU free and only show what they need.

- **Widgets + presets** - status bar, delay number, buffer bar, egress
  glance, hint, destinations, delay profiles, health stats, auto
  behavior, live-safe settings, and an overlays picker. Toggle, reorder
  (drag), and restyle each from an in-dock editor. Presets range from
  **Delay only** to a full **Dashboard**.
- **Multiple docks** - `?dock=<id>` slots, each with its own saved
  layout, plus copy-URL flows to run a second dock in OBS. Layouts save
  server-side (survive OBS wiping its cache) and sync live across docks.
- **Destinations on the dock** - rows or icons, platform-coded colors,
  and a two-tap misclick guard on every toggle.
- **Safe cut on the dock** - schedule "cut after this airs" and watch a
  live, cancellable countdown; a cut scheduled anywhere shows on every
  dock.
- **Buffer-capacity gate** - a delay too big to fill at the current
  bitrate is greyed out and refused, with a tooltip naming the buffer
  size it needs. Enforced on the dock, the dashboard, and server-side on
  `/arm` so a stale page or scripted call can't stall in "arming".

### Fixes

- The first-run wizard could reappear after setup was already done (thanks
  **fashionxd** for the report). Two causes: (1) `configured` was recomputed
  live on every destination toggle/delete, so turning off or removing your
  last destination flipped it back to false and reopened the wizard - it is
  now a one-way first-run latch that only an explicit full reset clears;
  (2) every settings write did an unsynchronized clone -> mutate -> `send()`
  of the whole struct, so two overlapping POSTs lost one update (which could
  resurrect a stale `configured=false`). All settings mutations now
  serialize through a single process-wide write lock, closing the
  lost-update race for every field, not just this flag.
- The OBS dock showed a phantom **1.0s** delay in passthrough. It fed
  the big number from `current_delay_ms`, which includes the pipeline's
  own transit latency (encoder → ingest → ring → egress) even with no
  delay armed. The dock now mirrors the dashboard: the armed target
  while a delay is engaged (or the fill while arming), and 0 in
  passthrough.

### OBS quick launch from the System tab

The Enhanced Broadcasting launchers no longer hide inside the Twitch
destination editor. **System → Behavior → OBS quick launch** now offers:

- **Launch OBS · Enhanced Broadcasting** - starts OBS with the
  `--config-url` flag pointed at InstantClone, session-only.
- **Launch OBS · EB + VOD audio track** - same, plus it enables VOD
  audio mode on your enabled Twitch destination and writes OBS's
  VOD-track unlock flag, reporting each step as a red-to-green
  checklist. Persisting the destination flag matters: OBS's on-disk
  flag is derived from the destinations on every save, so a launch that
  skipped it would be silently reverted later.
- **Make a desktop shortcut** - the existing VOD+EB cold-start shortcut,
  now reachable without opening a destination.

The card warns inline when no enabled Twitch destination with a stream
key exists (OBS still launches, but EB has nothing to engage), and the
buttons disable with a reason when OBS isn't installed.

### Smooth aurora + hero text state transitions

The hero now changes state as one coordinated sweep - glow, number, and
pill move together - and the per-second stutter in the text and counter
is gone.

- The two aurora colors are registered CSS custom properties
  (`@property`), so a state change interpolates the colors themselves
  over ~1.1 s - the old `transition: background` never worked because
  gradients aren't transitionable as images. Browsers without
  `@property` keep the previous instant swap.
- The drift animation is now identical in every state. The old "arming"
  speed-up overrode `animation-duration` (14 s → 4 s) mid-flight, which
  remaps elapsed time and visibly teleported the blobs on every
  enter/exit of buffering. Arming's energy is a new dedicated breathing
  layer instead: a bottom glow that fades in over 0.9 s and pulses
  gently (transform only, so its restart never fights the fade).
- The big delay number's color rides the same 1.1 s sweep as the aurora
  (it used to snap a second ahead of the glow), and the state pill's
  text/background/border colors sweep too instead of hard-cutting.
- The subtext under the number only animates when the MESSAGE changes,
  not when the live numbers inside it tick (buffer fill, bitrate, and
  the auto-cut countdown update up to 4x/s - each tick used to replay
  the fade, a constant pulse). Message changes get a cleaner
  directional swap: the old line drops out, the new one drops in.
- The big delay number now actually animates - it never did. The shared
  `animateNumber` helper only stored per-element state on its animate
  path, which a fresh id could never reach (its throwaway object always
  had `to === target`), so the state map stayed empty and every number
  SNAPPED to each value. The counter has been a direct-set since it was
  written; the arming "stutter" and the "disarm 15s→0s with no
  animation" were both this. The helper now seeds its map on first
  sight, so the stat readouts ease properly too.
- The hero delay figure is driven by a dedicated critically-damped
  spring (SmoothDamp) on one persistent rAF, not a per-update tween. It
  tracks the buffer fill at smooth near-constant velocity while arming
  (no jerk from retargeting a varying gap over a fixed time) and eases
  the big jumps - notably the roll DOWN to 0 on cut / disarm - to rest
  with no overshoot, snap, or freeze, independent of update cadence.
- The hero delay-profile chips and the Profiles pane no longer flicker.
  Both rebuilt their whole DOM on every state tick (~4x/s); they now
  skip the rebuild unless the rendered content actually changed.
- The "delay too big for your buffer" gate is stable instead of jumpy.
  It planned from the raw instantaneous bitrate, so a momentary dip
  inflated the computed capacity and briefly unlocked a delay the
  buffer can't hold - and during that flicker the chip was clickable,
  arming a delay that could then never fill. Planning now uses a
  slow-decaying peak-hold of the bitrate (worst case), so the gate
  can't flicker or transiently unlock an unfillable delay.
- The "Adjusting → rewinding to 15s (currently 0s)…" line told a story
  the engine doesn't do - the delay never rewinds gradually; it waits
  for enough buffered history, then makes ONE IDR-aligned jump. The
  copy now says exactly that ("Building history - jumps to 15s once
  … buffered reaches it", then "Jumping back to 15s of delay…"), and
  the adjusting detector is gated on a live destination - with none
  connected, delivered delay reads 0 and the old line showed a fake
  permanent "rewinding" state.

### Local test sink destination

**Try the whole pipeline with zero risk.** The in-binary RTMP sink
(`instantclone sink`, until now a CLI-only tool) is available as a
destination: pick **Local test sink** in the Destinations tab and
InstantClone spawns its own tiny receiver on this PC and streams to it.
No platform account, no stream key, nothing leaves your machine - test
arm / activate / cut (and vertical) end to end before touching a real
key.

- The managed child process follows the destination's lifecycle: spawned
  when a sink destination is enabled (one child serves any number of
  them), killed when the last one is disabled or removed, reaped and
  respawned if it dies, and taken down with the app. It lives on fixed
  high ports (rtmp :19350, player :19351) so manual `instantclone sink`
  runs on the documented defaults (:1936/:1937) never collide with it.
- The destination card gets a **▶ Watch output** link to the sink's
  built-in live player - watch exactly what a platform would receive,
  delay and cuts included.
- The sink's own log lines (`publish accepted`, the 1 Hz stat windows)
  are forwarded into the dashboard's Logs tab, so the feedback loop is
  visible without a terminal.
- The destination form hides the stream-key field for it (any key works)
  and explains the feature inline; the first-run wizard deliberately
  does not offer it - the wizard wires your real platform.

### "Cut after this airs" - scheduled safe cut

**Stop counting your delay down in your head.** With a delay active, a new
**⏱ Cut after this airs** button appears under Cut in the dashboard. Press
it the moment your match reaction ends: InstantClone records that exact
live-edge timestamp, lets everything up to it reach your viewers, then
fires the normal IDR-aligned cut to live on its own. Built for competitive
streamers who finish a match on a 30 s delay and want the win/lose
reaction to air in full before snapping back - without the mental
countdown or the risk of clipping the reaction short.

How it behaves:

- The cut fires only when the **slowest** live destination has aired past
  the mark, so a faster destination can never cut a slower one short of
  it. Exactly one pump fires the cut (compare-exchange), and it rides the
  same IDR-aligned, connection-preserving machinery as a manual Cut - the
  new e2e scenario F verifies the downstream connection survives.
- While the mark is pending, the button becomes a live countdown
  ("auto-cut in ~27s"); tapping it again cancels without cutting. A
  manual Cut, a disarm, or a fresh OBS publish session all clear the
  mark (a mark on a dead session's timeline could never be reached).
- New HTTP endpoints: `POST /cut-after` (409 when no delay is active) and
  `POST /cut-after/cancel`; `/state` gains `safe_cut_pending` +
  `safe_cut_remaining_ms`.
- The setup wizard and the onboarding tour both explain the flow, and the
  button carries a hovercard with the press → airs → auto-cut timeline.

### Tests

- Added a unit suite for the RTMP chunk-stream layer (`rtmp/chunk.rs`),
  previously covered only by the end-to-end job. 15 new cases exercise the
  reader's fmt-1 / fmt-2 / fmt-3 decode paths (which the writer never emits
  but OBS and Twitch send constantly), extended-timestamp encode+decode
  including across fragmentation, in-band Set-Chunk-Size and Window-Ack
  control handling, basic-header CSID range encoding, and malformed-input
  guards (truncated header, truncated payload, zero-length message) that
  assert an error is returned rather than a panic.
- Added pure-function tests for `trace::hex_prefix` (formatting, boundary,
  and truncation-suffix behaviour).
- Added 5 controller tests for the scheduled safe cut: refusal without an
  active delay, schedule/cancel round-trip, slowest-consumer firing gate,
  clearing on manual cut / disarm, and clearing on publisher reconnect.
- New e2e scenario F drives `/cut-after` against a live ffmpeg stream:
  409 refusal, cancel-without-cutting, auto-fire back to passthrough, and
  the sink's connection surviving the auto-cut.
- Test count: 210 -> 234, all green.

## [0.1.9] - Vertical output + VOD/EB convenience

### Vertical output for non-Twitch destinations (YouTube Shorts, Kick mobile, TikTok)

**Reuse Twitch Dual Format's vertical canvas to simulcast 9:16 anywhere,
with zero extra encoding.** When you enable Twitch Dual Format (Enhanced
Broadcasting) in OBS, OBS already produces a vertical 9:16 canvas and
sends it to InstantClone alongside the horizontal one. Until now every
non-Twitch destination only ever got the horizontal primary track and the
vertical canvas was discarded. Each destination now has a **Stream format**
choice (Horizontal / Vertical); set a YouTube, Kick, or custom destination
to **Vertical** and it forwards the vertical canvas instead, flattened to a
standard single-track 9:16 RTMP feed those platforms accept natively (this
is exactly YouTube's "Dual stream, separate encoder key" path - paste the
vertical stream key).

How it stays robust:

- The vertical canvas is identified by **decoding each track's SPS for
  orientation** (portrait = `height > width`), not by guessing track IDs -
  the canvas-to-track mapping lives only in Twitch's private session JSON,
  so we read what's actually on the wire instead. The SPS parser is fully
  bounds-checked and never panics on partial or hostile bytes.

- A vertical destination whose canvas isn't available yet (Dual Format
  off) **waits and sends no video**, showing "Waiting for Dual Format",
  while Twitch and every horizontal destination keep streaming untouched.
  Detection re-runs each supervisor tick, so turning Dual Format on/off
  mid-stream self-heals with no restart.

- The control is **hidden for Twitch**, which sends both canvases natively
  via Dual Format - a note explains that so the choice never confuses.

- Each destination card shows the **detected resolution + codec** of the
  track it forwards (e.g. `1080x1920 · H.264`), so you can confirm the 9:16
  canvas is really flowing - and a **Dual Format** header pill lights up
  whenever a vertical canvas is on the wire.

- The vertical AVC feed is forwarded as **legacy AVC framing**, matching the
  horizontal primary. YouTube's vertical ingest is viewable but flaky with
  Enhanced-RTMP `avc1` (it aborts the connection on a ~11 s cycle); rewriting
  the vertical track to legacy AVC keeps the connection stable. A vertical
  destination also **leads with its own keyframe** after every (re)connect or
  cut, so viewers get a clean picture instead of a mid-GOP glitch.

### Clearer vertical / Dual Format status in the dashboard

- The **Stream format** picker now **disables Vertical when no enabled Twitch
  destination exists** (with an inline reason + a link to Twitch's guide).
  Vertical has no source without Twitch Enhanced Broadcasting, so the choice
  is no longer a silent dead-end. A destination already set to vertical is
  never force-flipped - the option stays available in case its source returns.

- A waiting vertical destination now says **why** it isn't live instead of a
  generic "waiting": **Needs Twitch EB** (no Twitch source at all), **No
  vertical canvas** (Enhanced Broadcasting is live but the 9:16 canvas isn't
  on the wire), or **Waiting for Dual Format** (nothing streaming yet). The
  copy makes clear Dual Format is **Enhanced Broadcasting + Aitum Vertical**
  (per Twitch's guide), not a single OBS toggle, so the setup path is honest.

- The per-destination status endpoint now parses each cached video sequence
  header **once per poll** instead of once per destination - less work on the
  frequently-polled dashboard path.

### VOD audio + Enhanced Broadcasting: fewer manual steps

- New **one-click "Set up VOD + EB"** writes OBS's VOD-track unlock flag,
  launches OBS with the `--config-url` flag (the only path OBS honours for
  Custom RTMP), and re-verifies the flag landed, reporting a red-to-green
  checklist with the exact fix when a step fails (partial-success aware,
  e.g. "close OBS and retry").

- New **"Create desktop shortcut"** generates a Desktop `.lnk` (with a
  `.cmd` fallback) that cold-starts InstantClone in VOD + EB mode via the
  new `--launch-eb` flag - one double-click brings up the whole setup with
  no dashboard clicks. The same one-click launch is available from the
  tray ("Launch OBS (VOD + EB)").

## [0.1.8] - VOD-audio session race fix

**VOD audio could go live Source-Only with duplicate sessions.** On a
stream with VOD audio enabled, Twitch Inspector sometimes showed several
short sessions for a single go-live, the first one Transmuxed
(Source-Only) instead of Transcoded, and viewers hit a playback error.

Root cause: the egress supervisor wakes every ~2s and, for a Twitch
destination with VOD audio on, asks Twitch's API to allocate an IVS
session, then points egress at the URL it returns. The old code fired a
fresh GetClientConfiguration call on every tick until one came back. When
Twitch answered slower than the 2s tick, the calls stacked. Each one
allocated its own IVS session and rewrote the destination's override URL,
and each rewrite restarted egress, so a single OBS stream reached Twitch
as a string of brief sessions. Whichever session won the race decided
whether the stream came up Transcoded or Source-Only.

Two guards, both per-destination so multistreaming is unaffected:

- A single-flight latch keeps exactly one session fetch in flight at a
  time. It re-checks the override under its lock, so a fetch that just
  finished can't let a duplicate slip in right behind it.

- A session epoch, bumped on every publisher disconnect, records which
  publisher session a fetch belongs to. A request that returns after OBS
  disconnected, whose IVS token is now bound to a dead session, is
  discarded instead of being written into the next stream. The apply check
  and the disconnect both touch the override under the same lock, so they
  cannot interleave.

The `/obs/multitrack-config` proxy path (Enhanced Broadcasting via the
registered OBS service, and the experimental VOD+EB Launch button) was
never affected: it runs inside OBS's blocking config request, before the
stream starts, so it always sets the override for the session about to
begin. Non-Twitch destinations do not use this path at all.

## [0.1.7] - Tour + VOD audio UX fixes

**App tour overlay step updated.** The tour bubble for the Overlay tab
said "Picks one of 6 built-in overlay styles" - that was the old UI
before Overlay Studio shipped. It now describes what's actually there:
browse the gallery, preview overlays in any delay state (Idle / Arming /
Ready / Active), copy the URL into OBS as a Browser Source, and hit
**+ New overlay** to open Overlay Studio for a full visual editor.
Hand-written `.html` files in the overlays folder still show up
automatically.

**VOD audio has a setup guide and a clearer warning.** Enabling VOD
audio requires switching OBS to Custom RTMP mode first, but that step
was easy to miss. A collapsible "How to set this up in OBS" guide now
sits inside the toggle - five steps covering Service: Custom..., ingest
URL from the OBS tab, Advanced output mode, the VOD Track checkbox under
Streaming, and the apply-then-restart sequence. A separate warning line
also flags that OBS must be closed before saving: the config file can't
be updated while OBS holds it open, so the setting won't take effect
until the next OBS launch.

## [0.1.6] - Overlay flow: one list, copy a URL

Reworks the Overlay tab around a single idea: **everything is just an
overlay with a URL you copy into OBS.**

**One list, presets pre-installed.** The old preset / editable / legacy
split (and its type filter) is gone. On first run the built-in presets
are baked to real overlay files, so they show up in the same list as
anything you make - each with a working URL, no hidden "materialize on
copy" step. A one-time `overlays_seeded` flag keeps deleted presets from
reappearing.

**Three real actions.** Per overlay: **Copy URL**, **Edit in Studio**,
**Duplicate**, **Delete** (hand-written legacy files: Copy URL + Delete).
The standalone "Open Studio" button is replaced by **+ New overlay**. In
the Studio, save is now two clear buttons: **Save** (overwrite) and
**Save as new**.

**Auto-hide as a quick toggle.** A per-overlay **Auto-hide when live**
switch; turning it off appends `?autohide=off` to the copied URL so the
overlay stays up, no re-bake. The per-state control in the Studio remains
the baked default.

**Restore defaults.** A button (and the factory reset) wipes your Studio
overlays and reinstalls the built-in set, with a confirmation that says
so plainly. Legacy hand-written files are left untouched.

**Legacy overlays retired.** The bundled `minimal` / `corner` / `strip`
hand-written overlays are removed (superseded by the Studio presets); the
startup no longer drops them. Serving still works - any `.html` you put in
`overlays/` is served, and the older `/overlay?style=…` URLs still render.
The `custom-template.html` hand-write example stays.

**Calmer graph meter.** The line widget now smooths its signal (a
**Smoothing** slider, on by default) and floors its vertical scale, so a
steady stream reads as a calm line instead of amplifying tiny jitter into
a full-height sawtooth - while a real drop still swings the whole graph.

**One-click updates.** When the About tab finds a newer release, an
**Update** button now does it for you: download the new build, verify it
against the release's published SHA-256, swap it in, and relaunch - your
settings, destinations, and overlays are kept. Updating stays optional,
and the manual download link is still there for anyone who prefers it (or
when antivirus blocks the swap). Saving settings also shows an in-flight
state and reports network failures instead of silently doing nothing.

**Effects you can tune.** Liquid fill gained real controls - **Fill level**
(follow the buffer or a fixed %), **Wave**, **Speed**, and **Smoothness** -
instead of a hardwired behavior. Heartbeat gained **Speed**; the buffer bar
and ring gained **Smoothness**. Untuned widgets look exactly as before.

**Studio preview stays in sync.** Editing a setting now re-arms all auto-hide
timers together immediately (a brief "synced" tag confirms it), instead of
drifting until the next preview cycle. The **theme colour picker** also no
longer slams shut the moment you drag the hue.

**Auto-hide exits actually animate.** When a widget hid after its delay, it
used to just blink out regardless of the chosen exit (fade / slide / pop):
the browser collapsed the animation-stop and the fade into one frame and
skipped the transition. The exit now plays its full animation. The Studio
preview also adapts its replay timing so a hide longer than 5 s plays its
exit instead of looking like it never fires.

**Unsaved overlay changes are guarded.** The Studio's Save button shows a dot
when there are unsaved edits, and leaving (Back, switching tabs, or closing
the page) now asks before discarding them.

**Restart from the dashboard.** The "restart required" banner (and the
About tab) now has a **Restart now** button that relaunches the app and
reconnects the dashboard on its own, instead of asking you to find and
relaunch the exe by hand. **Show in Explorer** buttons on the Buffer and
Diagnostics sections open the buffer file, trace log, and overlays folder
straight in Explorer for troubleshooting.

## [0.1.5] - Overlay Studio (experimental)

A no-code visual editor for building OBS browser-source overlays that
react to the delay state machine, replacing the old fixed style-picker
on the Overlay tab.

**Experimental, and isolated by design.** The studio is new, so rough
edges and bugs are expected *in the studio itself*. It cannot affect a
live broadcast: the delay proxy, buffer, and SSE state stream are
untouched, and overlays only ever run as an OBS browser-source. The
hand-written overlays (`minimal`, `corner`, `strip`) still serve
verbatim, so anyone who wants zero overhead can ignore the studio, pick
a minimal preset, or keep their own static HTML.

**Author rich, bake to lean static.** A shared JS runtime renders the
editor canvas, then *bakes* each overlay to a self-contained static HTML
file with only the CSS and JS it actually uses inlined. `/overlay/<slug>`
serves that static artifact, so a baked overlay costs about what a
hand-written one does at stream time, with no shared-runtime fetch.

**Widgets, states, animations.** 21 ready-made widgets (delay readout,
state pill, buffer bar/ring, graph meter, destination status, heartbeat,
liquid fill, edge accent, corner frame, banner, image, and more). Every
property (colour, opacity, position, size, font, gradient, glow,
animation) is editable per delay-state (idle / arming / ready / active /
error). 13 compositor-only animations, each with an adjustable intensity,
plus gradients (including animated) and glow.

**Presets.** 10 built-in presets across minimal / casual / ambient /
tournament / technical / power styles. Editing forks to a copy; the
originals stay immutable. Presets fade themselves out 4s after going
live so the overlay clears once viewers have registered the delay; a
quick toggle on the Overlay tab keeps it up instead, or tune it per
state in the Studio. Appending `?autohide=off` to the browser-source
URL also keeps any overlay up, no re-save needed.

**CustomHTML escape hatch.** A sandboxed widget with live data exposed
two ways: `{{template}}` vars for non-coders and a `window.ic` JS API
(`ic.phase`, `ic.delay`, `ic.onUpdate(...)`) for power users.

Studio overlays are stored as `<slug>.json` (editable source) plus the
baked `<slug>.html`; both are served from `overlays_dir`. Saving, slug
sanitization, and path-traversal containment are covered by new tests.

## [0.1.4] - Auto-arm + auto-activate behavior toggles

Two independent System settings, both default off, for streamers who
don't want to remember the manual arm/activate ceremony every
session. The deliberate two-phase flow stays canonical for everyone
else.

**Auto-arm on OBS connect.** When the publisher handshake completes,
the supervisor detects the false-to-true edge on `ingest_alive` and
fires `arm_delay(auto_arm_delay_ms)`. Skipped if the streamer
manually disarmed earlier in the same session (since `armed_delay_ms`
stays at 0 until the next publisher reconnect). Designed for
tournament players + IRL streamers who always want a safety buffer.

**Auto-activate when buffer ready.** Independent toggle. The
supervisor detects the phase transition into `ready` and fires
`activate_delay()`. With both toggles on, every OBS-connect becomes
a zero-touch path to live-with-delay. With only auto-activate on,
every manual arm becomes one-step. Loses the "click when I'm ready"
deliberate moment but matches casual-stream UX.

**Default delay.** New `auto_arm_delay_ms` field tracks the last
value the streamer manually armed at, so "default" matches habit
without a separate UI to maintain it. `persist_delay_state` writes
this on every non-zero arm; Disarm (`arm_delay(0)`) preserves the
preference. Default 15s on fresh install. `sanitize_load` clamps to
the same 10-min ceiling as the other delay fields and replaces 0
with 15s so a hand-edited config never auto-arms at "0 seconds of
delay" (which would be a no-op + confusing).

**System tab UI.** New "Behavior" section sits at the top of the
existing System tab grid: two checkboxes + one number input,
descriptions below each. Step 1 of the planned multi-step System
tab redesign; the rest follows in v0.1.6.

**Tests added: 154 -> 160.** Six new regressions in `config::tests`
and `web::tests` covering the `apply_field_str` dispatch path
(post_config's whitelist + the match arm), the save/load round-trip
(conditional emit + parse path), the config-lean default-omission,
and the sanitize-load clamp + zero-fallback. Modeled after the
existing `tracing_enabled` regression which caught the same class of
bug between beta builds.

## [0.1.3] - VOD audio flag actually works (issue #9)

**VOD audio toggle did nothing on OBS 32.** Reported as issue #9
on v0.1.2: the streamer toggled VOD audio in InstantClone, restarted
OBS, and the "Twitch VOD audio track" option stayed locked - both
with the InstantClone-registered service AND with Custom RTMP.

Root cause: OBS 32 split the legacy `global.ini` into two files -
`global.ini` (app-level) and `user.ini` (user-level) - and the
VOD-track frontend gate reads `App()->GetUserConfig()` which now
maps to `user.ini`:

    bool enableForCustomServer = config_get_bool(
        App()->GetUserConfig(), "General", "EnableCustomServerVodTrack");
    bool enableVodTrack = ui->service->currentText() == "Twitch";
    if (enableForCustomServer && IsCustomService())
        enableVodTrack = true;

We were writing the flag to `global.ini`, which OBS 32 simply
ignored. v0.1.0..0.1.2 shipped the toggle as a no-op without anyone
catching it because we never tested against a fresh OBS 32 install
with a real Custom RTMP service.

Fix: a new `obs_user_config_path()` prefers `user.ini` when present
(OBS 32+) and falls back to `global.ini` for older installs that
haven't been split yet. The active-profile detection now resolves
through the same helper, so both the VOD flag and the `[Basic]
Profile=` lookup follow the same source of truth. Every write to
`set_vod_audio_flag` also flips the same key to `false` in the
now-orphan `global.ini`, so users upgrading from v0.1.0..0.1.2 end
up with no live flag anywhere. Pure path-resolution helpers
`resolve_user_config_in` and `legacy_global_ini_in` are unit-tested
against a temp directory so the prefer-user.ini behaviour can't
silently regress.

**Toggle-OFF now flips the value in place instead of deleting the
line.** On the v0.1.3 test build, OBS 32 was observed rewriting
`user.ini` on shutdown and consolidating its own duplicate
`[General]` sections - which would have left a "deleted by us" path
fragile against where exactly OBS chose to keep the key after the
rewrite. New semantics: `set_vod_audio_flag(true)` writes
`EnableCustomServerVodTrack=true`, `set_vod_audio_flag(false)` writes
`EnableCustomServerVodTrack=false`, and we never try to find-and-
delete. OBS's `config_get_bool` reads `=false` and "key absent"
identically, so the runtime behaviour is the same; the robustness
gain is that wherever OBS shuffles the key to between sessions, the
next toggle just flips the value in place. Insertion is still gated
to the enable path, so a never-toggled `user.ini` stays clean.
Tests `ini_set_writes_false_in_place_when_disabling`,
`ini_set_does_not_create_false_line_when_disabling_a_virgin_file`,
and `ini_set_flips_value_to_false_in_trailing_duplicate_general_section`
lock in this behaviour against the exact file shape OBS 32 produces.

**Stopped swallowing reconcile errors.** `reconcile_obs_vod_files`
previously used `let _ = ...` on every write call. When OBS was open
and held its files locked, `write_or_friendly` returned
`PermissionDenied`, the toggle silently failed, and the user got no
feedback. The function now takes the controller and logs failures
to the dashboard event log with the message
`vod-audio: couldn't write OBS user config (...). Close OBS, then
toggle the destination off and back on to retry.` so the path
forward is obvious from the Logs tab.

**Enhanced-RTMP audio wire format read correctly for the first time.**
The fundamental bug behind issue #9's "both tracks silent" symptom
on manual test: v0.1.0..0.1.3 mis-located the `AudioPacketType` and
`TrackId` fields in Enhanced-RTMP audio tags. The classifier read
`PacketType` from `payload[1] & 0x0F` and `TrackId` from `payload[7]`;
the correct positions per OBS's
`plugins/obs-outputs/flv-mux.c::flv_packet_audio_ex` are
`payload[0] & 0x0F` (high nibble of byte 0 is `SoundFormat=9`, low
nibble is the packet type) and `payload[6]` (after the multitrack
header byte and the 4-byte FourCC).

The user-visible failure: when OBS sends the Live track as
Enhanced-RTMP single-track (which it does whenever VOD audio is
enabled, since the encoder switches to the EX header path for
idx=0 even without multitrack wrapping), our classifier saw
`PacketType = 'm' & 0x0F = 0x0D` and never matched
`SequenceStart=0`. The `AudioSpecificConfig` tag flowed into the
ring buffer like a regular audio frame, got evicted by `trim_older_than`
once newer tags accumulated past the delay window, and the
destination consumer connected to Twitch with no decoder config
ever sent. Twitch's `Inspector` still listed both tracks because
OBS's `onMetaData` declared them, but the actual frames were
undecodable - both tracks silent.

Fix: corrected `classify_audio_tag`, `select_audio_bytes`, and
`audio_seq_header_track_id` to read the real byte positions. Test
data builders (`enhanced_audio_onetrack`, new
`enhanced_audio_single_track`) now emit byte sequences identical
to what OBS actually puts on the wire, verified against
`flv_packet_audio_ex`. Two existing tests that asserted the broken
interpretation (`enhanced_rtmp_opus_audio_recognised`,
`enhanced_aac_seq_header_via_packet_type_0`) were rewritten to
match the spec layout. New test
`enhanced_single_track_seq_header_is_detected` locks in the exact
bytes that triggered the regression so a future refactor can't
silently re-introduce the off-by-one.

**Audio multi-track passthrough decoupled from Enhanced Broadcasting.**
Reported during manual test of the v0.1.3 build: OBS was sending
VOD audio (mixer track 2, wire TrackId 1) but Twitch was receiving
both Live and VOD tracks silent. Root cause was a flag-scope bug
in v0.1.0..0.1.2: `pass_through_multitrack_video` gated both audio
AND video selection, and was only set true when an EB session was
allocated. For a Twitch destination without EB but with VOD audio:
TrackId 0 (live) was forwarded wrapped in Enhanced-RTMP multi-track
framing that Twitch's regular ingest can't decode, and TrackId 1
(VOD) was dropped entirely. New `pass_through_multitrack_audio`
flag is decoupled and set to true for every enabled Twitch
destination - VOD audio has worked on Twitch's regular ingest for
years, predating EB. Non-Twitch destinations still drop TrackId
!= 0 so a simulcast YouTube / Kick doesn't choke on a track its
decoder can't map. `send_sequence_headers` also gates the audio
seq-header replay on the same audio flag now, so a VOD track's
AudioSpecificConfig gets re-emitted on egress restart for any
Twitch destination, not only EB ones.

**Phase C (experimental "EB on Custom RTMP") replaced with a "Launch
OBS for EB + VOD" button.** After confirming the file-injection path
was architecturally dead (OBS's `rtmp_custom` plugin only declares
five known settings keys in `rtmp_custom_update` and discards every
other field at LOAD time, never at SAVE - so our injected
`multitrack_video_configuration_url` was never read at all),
re-implemented Phase C using the only path OBS's frontend actually
honours for Custom RTMP: the `--config-url` command-line argument
(`frontend/utility/GoLiveAPI_Network.cpp::MultitrackVideoAutoConfigURL`
checks the CLI flag before consulting the service settings object).
The dashboard's destination editor now shows a "Launch OBS for EB +
VOD" button under the VOD audio toggle when the user enables VOD
audio on a Twitch destination. The button hits a new
`POST /obs/launch-with-eb` endpoint that spawns
`C:\Program Files\obs-studio\bin\64bit\obs64.exe --config-url <our
endpoint>` (detached process group so closing InstantClone afterwards
doesn't take OBS down). The flag is per-launch, so the UI copy makes
it clear the user has to use this button every time they want EB on
top of VOD audio. The old `inject_vod_eb` file-edit path and its UI
sub-toggle are gone; the legacy strip is preserved and runs on every
reconcile so users upgrading from v0.1.0..0.1.2 end up with a clean
service.json. Recommended paths for the simpler cases stay the same:
- EB alone -> register InstantClone as an OBS service
- VOD audio alone -> Custom RTMP + the per-destination VOD toggle
- Both together -> the new Launch button (experimental)

**EB cuts no longer pixel-glitch on the legacy primary track.**
Confirmed via trace log inspection during the v0.1.3 EB+VOD manual
test: `compute_delay_cut` was landing on whichever ladder rung's IDR
happened to win the partition_point in the IDR-only secondary index,
including TrackId-1..4. The destination's decoder for the LEGACY
primary track (the one Twitch's transcoder anchors on) then received
a P-frame with no reference, producing visible pixel artefacts until
the next track-0 IDR ~2 s later. Fix: new `is_primary_video_idr`
classifier in `h264.rs` and a gate in `Ring::append` that only adds
the PRIMARY track's keyframes to `idr_index`. Multi-track ladder
IDRs still live in the main `index` (forwarded bit-faithfully to
Twitch IVS) - they just stop being cut candidates. Since OBS aligns
every ladder rung's IDR to the same encoder PTS, no cut points are
lost; we just stop landing on a rung where the legacy decoder has
no anchor. Six unit tests in `h264::tests` lock in the classifier
(legacy AVC keyframe accepted, legacy inter rejected, OneTrack
TrackId=0 accepted, OneTrack TrackId 1..4 rejected, Enhanced-RTMP
single-track P-frame rejected, truncated multi-track handled
gracefully). Three pre-existing buffer/controller tests were updated
to seed proper primary-IDR payloads via a new `primary_idr_payload`
helper - they previously used `[0u8; N]` which incidentally passed
through the old "any-track" index but is correctly rejected now.

**Dashboard title contrast.** `.ic-brand-mark` is now a solid warm
cream (`#f5efe1`) instead of the previous white -> 30%-accent
gradient. The bottom half of the letters was muddied to ~30%
lightness on most themes, which read as low-contrast against the
dark header.

**Passive update check.** New `src/update_check.rs` calls GitHub's
Releases API once per process lifetime (with a 10-minute cache to
avoid hammering on dashboard refreshes), parses `tag_name`, and
compares against the compiled-in `CARGO_PKG_VERSION`. A small "v0.1.4
available" pill appears in the dashboard header on load when a newer
release is published. Failures are silent - offline users and
GitHub rate-limit hits don't get an error toast, just no pill. The
SemVer-ish comparison correctly handles prerelease suffixes
(`0.1.3` beats `0.1.3-beta.7`) so users on a beta tag don't get an
"update available" prompt that points back at their current build.
Six unit tests in `update_check::tests` lock in the tag-name parser
and the version comparator.

## [0.1.2] - Stop-start session restart fix

**The delay bar would freeze at 0% after Stop Streaming + Start
Streaming in OBS.** Reported by a streamer testing v0.1.1 against
their Enhanced Broadcasting setup ("stream no EB, stop, turn on EB,
try to apply delay - bar doesn't fill"). Not actually EB-specific:
any stop-start cycle reproduces it.

Root cause: OBS's RTMP wire timestamps restart from ~0 on every
fresh stream session. `begin_publish` correctly cleared the
per-track seq-header caches and the cached onMetaData, but left
the ring buffer's indexed tags from the prior session in place.
The old tags sat at the front of the index with high ts_ms values
(e.g. 600,000 ms into a 10-minute prior stream); the new session's
tags landed at the back with low ts_ms values (e.g. 100 ms).
`buffer_fill_ms = latest.saturating_sub(oldest)` saturated to 0
forever, and `trim_older_than` could not rescue it - its cutoff
also saturated to 0 against the new session's small current_ts.

Fix: `Ring::clear()` wipes the index (and the IDR-only secondary
index) on every fresh `begin_publish`. The seq counter and disk
write cursor are deliberately preserved so consumer seqs held by
destinations stay valid - new tags get seqs above the old high-water
mark and reads naturally advance onto fresh data. The on-disk bytes
get overwritten as new tags land. A regression test in
`buffer_fill_recovers_after_publisher_session_restart` reproduces
the exact streamer-reported symptom and fails fast (buffer_fill_ms
returns 0) without the fix.

**CI runners pinned to `windows-2022`.** GitHub is redirecting the
`windows-latest` alias to `windows-2025-vs2026` on June 15, 2026,
which would change the MSVC toolchain and runtime DLL set the
shipped binary links against - a silent upgrade that could regress
users on older Windows builds. Five lines across `release.yml`,
`ci.yml`, and `codeql.yml`. Bumping to a newer runner is now an
intentional choice rather than an upstream surprise.

## [0.1.1] - First-run dashboard polish

Quality-of-life fixes spotted right after the v0.1.0 release went out.

**Tour bubble for "Wire OBS to InstantClone" now matches the actual
OBS tab.** The step still described the manual Custom-RTMP path
exclusively even though the tab itself leads with the one-click
"Register with OBS" service-injection button. Rewrote the bubble
copy: recommended path first (click Register, restart OBS, pick
InstantClone from the Service dropdown), Custom RTMP framed as the
fallback for older OBS / multi-RTMP plugins / non-OBS encoders.

**OBS tab no longer shows a stale registration state.** If you
registered through the first-run wizard and *then* opened the OBS
tab, the tab still rendered "Not registered yet" with a primary
"Register with OBS" button - because the tab's status only refreshed
at page init and after its own button click, never on tab activation.
`showTab()` now re-queries `/obs/register-status` whenever the OBS
tab becomes active, so the button correctly flips to "Unregister
from OBS" the moment you switch to the tab.

## [0.1.0] - Enhanced Broadcasting + VOD audio mode

Headline: Enhanced Broadcasting works end-to-end through the proxy.
OBS Multi-track "Auto" lights up the Twitch transcoded ladder
regardless of account tier, and non-Twitch destinations keep getting
a clean single-resolution stream.

**Enhanced Broadcasting to Twitch.** New `POST /obs/multitrack-config`
endpoint proxies OBS's request to Twitch's `GetClientConfiguration`
API: we swap the `authentication` field, capture the session-allocated
IVS ingest URL + auth token, and rewrite the response's
`url_template`s so OBS uploads back through us. The supervisor stores
the IVS URL as a per-destination override and routes egress there
instead of the configured `live.twitch.tv` (only the IVS edge runs
the EB transcoder). Failure modes (Twitch API timeout, transport
error, non-2xx response) each fall back to a static config and log a
discriminated reason. Webhook + EB proxy now share a `native-tls`
connector helper (`src/https.rs`) - silently broken Discord webhooks
got fixed as a side-effect.

**Per-track sequence-header cache.** OBS sends one OneTrack-format
SPS/PPS tag per ladder rung. The old single-slot cache stomped them
all to the last-received one, which Twitch Inspector surfaced as
resolution "x" for tracks 1..N and the stream silently died at the
TCP retransmit boundary (~60 s). Cache is now keyed on the TrackId
byte (`h264::seq_header_track_id`); `send_sequence_headers` iterates
every cached track for Twitch passthrough and selects TrackId 0 for
non-Twitch destinations.

**Non-Twitch ladder-tag drop.** Per-frame OneTrack tags with
`TrackId != 0` are filtered out of the non-Twitch egress in
`select_video_bytes`. Before this fix, OBS's 4-rung ladder produced 5
single-track tags per PTS on YouTube - decoders read that as a
multi-frame storm, the connection dropped ~12 s after handshake, and
the supervisor reconnected on a loop. The primary still flows
through as a legacy AVC tag.

**One-click OBS service registration.** The wizard's primary path
adds an "InstantClone" entry to OBS's Service dropdown with the
`multitrack_video_configuration_url` pointing at our proxy. Idempotent
+ self-healing: re-registering with a changed `web_port` refreshes
the URL; a corrupted or write-locked `services.json` surfaces
specific errors ("close OBS Studio first" / "file may be corrupted").
A `.bak` is always written before patching.

**Wizard rewrite.** Two steps now: "Step 1 · Connect OBS to
InstantClone" (Register-with-OBS button vs. Custom-RTMP card with
copy-server-URL) then "Step 2 · Where should we forward your stream?"
(existing platform/key form). The OBS card polls
`/obs/register-status` so the button reflects current registration
state.

**Hardening.**

- `begin_publish` clears `video_seq_headers`, `audio_seq_header`, and
  the `onMetaData` cache on a fresh publisher session. Previously a
  publisher A→B reconnect could leak EB seq-headers into a non-EB
  session and freeze Twitch's decoder. Mid-session caches still
  survive an egress supervisor restart (regression-tested).
- `mark_ingest_dead` clears every destination's `eb_override_url` so
  a subsequent non-EB stream doesn't land on a stale IVS endpoint.
- The dashboard `⚡ Enhanced Broadcasting` chip lights when multi-track
  is observed; the Twitch mobile-decoder cap pill auto-suppresses
  while EB is active (the ladder bypasses the cap).
- Per-tag `TAG_VIDEO` trace formatting is now gated behind
  `trace::is_enabled()`, saving ~24 KB/s of allocation churn on idle
  builds.
- Fresh `DestinationState`s initialise `consumer_seq` to `u64::MAX`
  so a destination registered mid-stream doesn't briefly pin the
  ring's trim to seq 0.

**Multi-track audio + VOD-audio mode.** Mirror of the video EB fix
on the audio side: `classify_audio_tag` now detects nested seq-headers
in multi-track audio packets, `audio_seq_header` becomes a
per-TrackId BTreeMap, `send_sequence_headers` re-emits every cached
track for passthrough destinations, and `select_audio_bytes` drops
OneTrack tags with TrackId != 0 on non-Twitch egress. The whole
delay machine handles two-audio-track Enhanced-RTMP streams without
losing decoder config on cuts or reconnects. Phase A in commit
`bef752b`.

**Two-mode VOD-audio toggle (opt-in, off by default).** Per-Twitch-
destination toggle in the editor; two modes:

- **VOD audio mode** -on publisher-connect we ourselves call Twitch's
  `GetClientConfiguration` with `vod_track_audio: true`, get back a
  session-allocated IVS URL with a VOD-audio slot, stash it on
  `eb_override_url`. The streamer picks Custom RTMP in OBS; we
  flip `EnableCustomServerVodTrack=true` in OBS's `global.ini` so
  the VOD Track checkbox unlocks. Trade-off: no EB transcoded
  ladder on this path.
- **Also enable Enhanced Broadcasting (EXPERIMENTAL)** -sub-toggle
  inside VOD-audio. Injects
  `multitrack_video_configuration_url: http://127.0.0.1:<port>/obs/multitrack-config`
  into the active OBS profile's `service.json` (with a `.bak`). With
  the injection in place, OBS's Custom RTMP service auto-fetches our
  multitrack-video config -EB and VOD audio both fire on the same
  session. Only applies to the **active** OBS profile; switching
  profiles in OBS disables the injection until you re-toggle. We
  warn the user explicitly in the toggle's disclosure body.

`reconcile_obs_vod_files` runs after every destination upsert /
delete / config reset and keeps `global.ini` + `service.json` in
sync with what the dashboard says. `GET /obs/register-status` now
also reports `vod_audio_flag`, `vod_eb_injected`, and
`active_profile` for the UI status line.

**Tests: 88 → 132.** New coverage for the per-track audio
seq-header cache, multi-track audio classification, TrackId-drop
selection for non-Twitch audio, INI read/write round-trips, and
service.json inject/strip round-trips. Phase A regression test in
`begin_publish_purges_cached_sequence_headers_from_prior_sessions`
extended to seed two audio tracks plus the video four-track ladder.

## [0.1.0-beta.6] - audit follow-through + live delay adjustment + the Twitch source-only mystery solved

Headline: a wire-spec audit closed the last meaningful protocol gap,
the dashboard learned to adjust delay on-the-fly, and a full afternoon
of alt-account testing finally disentangled why some streams went
Source-Only at high bitrate - turns out it was never InstantClone.

**RTMP Acknowledgement (BYTES_READ_REPORT) on both directions.** Adobe
spec §5.4.3 and librtmp's actual code both require a peer to send msg
type 3 every time bytes received cross the window-ack-size/10
threshold. We accepted incoming acks silently but never sent any.
The `ChunkReader` now counts every wire byte (chunk headers + extended
timestamps + payload), captures the peer's Window Ack Size from msg
type 5 (defaults to 2.5 MB until the peer overrides), and exposes
`take_pending_ack()` so the ingest server and egress reader-drain can
emit `BYTES_READ_REPORT` inline. At 6 Mbps that's about one 4-byte
message every 0.4 s - invisible perf cost, but lets strict RTMP
relays accept InstantClone as a well-behaved peer when it's used as
itself a re-publish source.

**AMF0 Strict Array decode.** The connect-properties bag we ship for
Twitch OBS-parity includes an Enhanced-RTMP `fourCcList`, which is
encoded as Strict Array (marker `0x0A`). Real RTMP servers handle
that marker fine - the published beta.5 binary streams correctly to
Twitch, YouTube, Kick - but the in-tree sink used for e2e CI shares
the same decoder, which only knew `0x00`-`0x08`. So the sink rejected
our own connect and the e2e job went red. Adds a
`StrictArray(Vec<Amf0>)` variant with a depth-bounded recursive
decoder; the public binary is unchanged.

**Enhanced-RTMP `PacketTypeMetadata` (=4) classified distinctly.** The
video classifier was implicitly treating PacketType=4 (mid-stream
HDR `colorInfo` updates) as an arbitrary non-seqheader packet. Adding
`is_metadata: bool` to `VideoTagInfo` lets the trace log distinguish
these from anomalous packets, and tightens `is_keyframe` to refuse
IDR-cut treatment on PacketType ∈ {0, 4} (neither carries slice data;
flagging them as IDR would invent a bogus cut point if the encoder
set FrameType=1 anyway).

**Capacity-aware UI, no more silent buffer-cap stalls.** The default
`buffer_mb` bumps 300 → 500. The System tab gains a live "X MB → max
Ys delay at 10 Mbps reference (currently ≈ Zs at N.N Mbps in)"
hint that updates as the user types. The cockpit's delay input and
profile chips refuse to arm a delay larger than the buffer can hold
at the current (or planning-default) bitrate, with an explicit "needs
≥ N MB" reason instead of the previous silent stall. Math accounts
for ~160 kbps audio, ~5 % RTMP framing overhead, and a 3 % safety
headroom.

**Live delay adjustment (re-arm + adjust-up + adjust-down).** The
controller had `arm_delay()` wired for live changes since day one,
but the cockpit hid it: the delay input was logically dropped in
armed / active states and the CTA only offered Activate / Cut. The
cockpit now treats a typed value that differs from the current
`armed_delay_ms` as the new target - replacing Activate with
"↻ Re-arm at Ns" while armed, or Cut delay with "↻ Adjust ↑/↓ to
Ns" while active. Profile chips and rows stay clickable in both
states with adaptive tooltips. A transient "Adjusting → rewinding to
Ns (currently X.Xs)…" sub-text shows during the brief window where
the controller is seeking to a larger delay than what's currently
being delivered.

**Twitch source-only / mobile-decoder warning.** A full afternoon of
testing on a no-Affiliate alt account established two things that
beta.4 had bundled into one bug:

- The transcoded quality ladder is *account-tier* gated, not
  bitrate-gated. Non-Affiliate accounts get "Transmuxed (Source-Only)"
  at any bitrate; Affiliate / Partner get the ladder.
- The viewer-side "Error #1000 / black screen with audio" symptom is
  a mobile-decoder ceiling, not a Twitch transcode issue. At ≤ 8 Mbps
  1080p60 H.264 Source-Only most mobile hardware decoders cope; above
  ~8 Mbps they start failing. Verified empirically on the alt - 8k
  Source-Only plays clean on phone and PC, 10k Source-Only reproduces
  the beta.4 viewer breakage.

A new header chip (`⚠ Twitch · mobile risk at N.N Mbps`) lights when
any Twitch destination is alive at > 8 Mbps and a click toast lays
out the tier-vs-bitrate distinction so users blame the right layer.
The Twitch entry in `/platforms` tip gets rewritten with the same
framing for destination-creation-time discovery. OBS's built-in
Twitch *preset* auto-caps via Twitch's API; OBS's "Custom server"
path skips that check, and InstantClone is necessarily a
Custom-server target - so the cap-skip behaviour is structural, not
a wire bug. The warning is the right intervention.

**Overlay number stops jittering in active phase.** The on-stream
overlay's seconds readout used to wobble 15.8 → 15.9 → 16.0 because
it was wired to `current_delay_ms`, which is recomputed each pump
tick from the slowest consumer's frame timestamp and doesn't land on
round boundaries. Switched to `target_delay_ms` (== armed in active
phase) - stable to the tenth-of-a-second the streamer actually
intended. Dashboard hero already did this.

**ChunkReader internal refactor.** The Acknowledgement work
introduced a temporary 9-element Option tuple for threading parsed
header fields between the read phase (holds &mut self) and the
state update phase (holds &mut streams). Replaced with a private
`ChunkHeader` enum returned by a `read_chunk_header` helper -
~130 fewer lines, no unused-binding suppressions, same wire
behaviour. Also dropped the speculative `tray.rs::update_tooltip`
shim that was carrying a `#[allow(dead_code)]` for hypothetical
future use.

### Known issues

- Long-session behaviour (multi-hour streams) unproven. Longest
  validated run is ~20 min.
- YouTube-via-restream worked in prior testing but hasn't been
  re-validated post-OBS-parity. Wire layer is unchanged so no reason
  to expect regression, but it's listed here for honesty.
- Twitch bandwidth-test mode does not route through the full
  transcoder, so the actual transcoder-lane decision can only be
  confirmed by a real (non-`?bandwidthtest=true`) stream - which the
  alt-account work in this release does cover.

## [0.1.0-beta.5] - full OBS parity on the wire + per-platform onboarding

Headline: InstantClone now looks indistinguishable from OBS to every
RTMP ingest it talks to, and the dashboard tells you where to find
your stream key and which platforms have hidden gotchas.

**Full OBS parity in the publish handshake.** The `connect` command
now carries the same property bag OBS does - `audioCodecs=3191`,
`videoCodecs=252`, `videoFunction=1`, `objectEncoding=0`,
`capabilities=239`, `fpad=false` - plus the Enhanced-RTMP
`fourCcList` (`avc1, hvc1, av01, vp09, mp4a, Opus, ac-3, ec-3, fLaC`)
so transcoder lanes know we can pass through HEVC / AV1 / Opus. This
is the real fix for the beta.4 known issue: Twitch was downgrading
streams above ~6 Mbps to Source-only because we hadn't declared codec
support, so the transcoder didn't pick the stream up. Other RTMP-layer
changes match OBS bit-for-bit: chunk size negotiated to 60 000,
1 MB `SO_SNDBUF` for big-bitrate headroom, and `FCUnpublish` sent
before `deleteStream` on graceful close.

**RTMP Ping Request / Response on both sides.** Some RTMP servers (OBS
itself when it's our peer; certain CDN edges) ping us periodically to
verify we're still consuming. We now parse User Control Message event
type 6 (Ping Request) on both the ingest and egress reader paths and
echo back event type 7 (Ping Response) with the original timestamp on
CSID 2. Without this, idle keepalives eventually fired but RTMP-layer
protocol expectations weren't being met.

**15-second publish timeout, end of the 60-second startup stall.**
`await_command_status` now bails after 15 s of no `onStatus` instead
of letting the dead-server case ride the TCP retransmit clock. First
publish after a network blip used to stall for ~60 s; the supervisor
now reconnects fast enough that the user sees one missed frame instead
of a minute of dead air.

**Wire-level trace becomes a UI toggle.** The advanced trace
(`./instantclone-trace.log`) used to require the `INSTANTCLONE_NO_TRACE`
env var to disable. There's now a checkbox in the System tab that
flips an atomic at runtime - no restart, persists to settings. Default
on for the beta so traces are shippable without flipping a flag.

**Per-platform stream-key help.** The wizard and destination form now
render a help block under the key input with a deep link to the
platform's dashboard page ("Twitch Creator Dashboard → Settings →
Stream → Primary Stream Key") and a one-line tip. Updates live when
you change the platform dropdown. The Kick tip is styled as a
warning: Kick runs on AWS IVS which silently drops streams with
B-frames enabled, and most OBS encoders default B-frames on. The
recommended-settings panel in the OBS tab now spells out exactly
which encoder switches to flip.

**Chat in OBS (browser dock builder).** New section in the OBS tab:
pick Twitch / YouTube / Kick / Trovo, paste your channel name (or, for
YouTube, the live broadcast video ID / watch URL), copy the URL,
add as an OBS Custom Browser Dock. No more leaving the app to find
the popout-chat URL pattern.

**Destinations tab graphics auto-update.** Saved-destination cards
were only updating their bitrate sparkline / alive pill on explicit
user actions. `applyState` now merges the live per-destination fields
from `/state` into the rendered list on every tick.

### Known issues

- None new since beta.4. The Twitch ≤ 6 Mbps workaround documented
  in beta.4 should no longer trigger for most users now that the
  codec hints are declared, but is left in place as a fallback in
  case any transcoder lane still misbehaves on a given stream.

## [0.1.0-beta.4] - overlays redesigned, dashboard quirks fixed, Twitch caveat documented

Headline: the overlay system gets a full pass and two real dashboard bugs
get killed.

**Overlays.** The 9-style grab-bag becomes a curated 6 with a shared design
language: minimal, corner, strip, focus, broadcast, ticker. Three
behaviours apply across all of them - overlay auto-dims to ~22% after 4 s
of idle/passthrough, the big delay number tweens between values instead
of snapping, and a brief accent halo blooms on every phase transition so
the moment of arm/activate/cut is felt rather than guessed at. The
`ticker` style actually scrolls now (it was a static bar pretending). The
`overlays/` folder is cleaned of the three stale standalone duplicates
(`minimal.html`, `corner.html`, `strip.html`) and gets a single
well-commented `custom-template.html` that documents the `/state` JSON
contract so you can fork your own.

**Destinations tab finally auto-updates.** The cards (bitrate sparkline,
alive pill, status text) were only refreshing on explicit user actions -
saving a form, switching tabs, or F5. The `/state` poll already carried
the live per-destination fields; `applyState` now merges them into the
cached list on every tick so the cards stay live.

**Discord webhook test endpoint stops lying.** It used to call the same
fire-and-forget path as the destination/ingest notifications, which
silently dropped empty-URL cases, was suppressed by the 2-second throttle
right after a destination-connect notification, and swallowed any HTTP or
TLS error from Discord. Result: "test fired" toast, nothing reaches
Discord, no way to diagnose. Replaced with an explicit synchronous path
that validates the URL, bypasses the throttle, and surfaces the real
outcome - empty URL, connection error, non-2xx HTTP from Discord (with
status), or timeout.

**Platform polish from beta.3 testing:**

- `flashVer` now reports `"FMLE/3.0 (compatible; FMSc/1.0)"` to match OBS
  exactly - some platforms gate transcode behaviour by this string.
- Wire-level egress trace to `./instantclone-trace.log` (opt-out via
  `INSTANTCLONE_NO_TRACE=1`) records every handshake event, AMF0
  command, sequence header, cut, and tag for offline diagnosis when
  something looks weird platform-side.
- Sequence headers are re-emitted on every cut now. The previous "Twitch
  caches them, don't re-emit" assumption was optimistic; some transcoder
  workers don't share that cache.
- Cut log format actually shows the new `output_ts_base` and
  `seq_header_gen` instead of `OLD→OLD+1`.
- Egress destinations close cleanly (`deleteStream`) when OBS goes away,
  and the supervisor refuses to respawn while ingest is dead so we don't
  burn TCP cycles to Twitch / YouTube while there's nothing to send.
- YouTube backup ingest URL now correctly appends `?backup=1` so
  YouTube's edge enables real fail-over instead of treating it as a
  duplicate primary.

### Known issues

- **Twitch streams above ~6000 Kbps lose the transcoded ladder.** Twitch
  produces transcoded qualities (720p60 / 480p / 360p / 160p) only for
  streams within its documented bitrate ceiling. Above that, viewers
  receive Source-only quality, which means PC viewers on slower
  connections hit `Error #1000` and mobile viewers see a black screen
  with audio still playing (the mobile hardware decoder can't handle the
  Source resolution / bitrate combo). InstantClone is a transparent
  pass-through and cannot re-encode without bundling ffmpeg or NVENC
  (dozens of MB, platform-specific GPU dependencies, defeats the
  "tiny binary" point). Workaround: set OBS to ≤ 6000 Kbps for guaranteed
  transcoded ladder. Twitch Partners can sometimes push higher with
  Auto-Transcode access. A tier-aware in-app warning chip is planned for
  a follow-up release.
- The on-disk overlay file paths (`/overlay/minimal.html` etc) that some
  early-beta users may have bookmarked are gone - use
  `/overlay?style=minimal` instead (same renderer, but newer, with the
  unified design language and behaviours described above).

## [0.1.0-beta.3] - first-run UX pass

The onboarding tour now actually fires on first launch: beta.2 had it
implemented but gated behind a check that the wizard silently sidestepped,
so first-run users never saw it. Moved the trigger into the
wizard-to-dashboard transition where it belongs.

Wizard now has a subtle "Not now - let me look around first" link for
people who want to poke the dashboard before committing to a destination.
`configured=false` stays on disk so the wizard returns next launch.

Tour copy is more honest about pre-stream state: OFFLINE is the first
listed delay-readout state with "(where you probably are right now)", and
the OBS step explicitly says the dashboard will read "not connected"
until OBS hits Start Streaming. Welcome card lands smoothly in the centre
with a 450ms spring entrance (beta.2 anchored it at the top-left of
50%/50% because of a transform conflict).

`instantclone.exe sink` from PowerShell prints its banner + live stats
again. Was silent in beta.2 because the release binary builds as
`windows_subsystem = "windows"` and the sink CLI's `println!`s wrote
into the void. Now attaches to the parent console (or allocates a fresh
one for double-click invocations) before dispatching.

CI: real end-to-end job - ffmpeg pushes a synthetic H.264 + AAC stream
into the proxy, sink confirms publish + IDR + audio frames on every push.
CodeQL workflow added (skipped while the repo is private; auto-runs once
it goes public).

Still not tested against real Twitch / YouTube / Kick ingests - same gap
as beta.1 / beta.2 between here and `v0.1.0`.

## [0.1.0-beta.2] - tag-on-fmt-clean rebuild

Same code as beta.1 from the user's point of view. beta.1 was tagged on
a pre-`cargo fmt` commit, so the strict CI gate rejected it and no
release artefact published. beta.2 is the same content built from the
fmt-clean commit. Use this if you grabbed nothing from the beta.1 release
page.

## [0.1.0-beta.1] - first public pre-release

End-to-end tested locally against the in-tree RTMP sink with `ffmpeg`
publishing a synthetic H.264 + AAC source: ingest, codec classification,
forwarding to destination, and the full `arm → activate → cut → disarm`
state machine all behave correctly.

**Not yet tested against real Twitch / YouTube / Kick ingests.** That's the
gap between `-beta.1` and the eventual `v0.1.0`. If you're a streamer
willing to try it on a low-stakes session and report back, the bug
template is in [Issues](https://github.com/Soulhackzlol/InstantClone/issues).

See `0.1.0` below for the full feature list.

## [0.1.0] - first public release

### Added

- Two-phase delay state machine: arm → preparing → ready → active → cut.
  Activation is instant on screen; cuts are IDR-aligned with monotonic
  timestamp rewriting so destination players don't glitch.
- Multi-destination egress. One OBS feed fans out to Twitch + YouTube +
  Kick + custom RTMP endpoints, each with its own enable toggle and per-
  destination bitrate / reconnects / cut counters.
- Disk-backed ring buffer (`./instantclone.buf`, default 300 MB ≈ 7 min
  at 6 Mbps). In-memory IDR index with O(log n) seek. Reset on every
  clean shutdown.
- Hand-rolled HTTP/1.1 web UI: full dashboard at `/`, compact OBS dock at
  `/dock`, themable browser-source overlays at `/overlay?style=…` (9 styles,
  5 languages: en, es, pt, fr, de).
- Server-Sent Events stream at `/events` for live state push (replaces
  polling). Polling fallback for clients that don't support SSE.
- Pre-gzipped HTML payload at build time (~115 KB source → ~25 KB gzipped).
  Build pipeline minifies + gzips via `flate2` as a build-only dep.
- HTTP API for Stream Deck / scripts: `POST /arm`, `/activate`, `/disarm`,
  `/stop`, `/delay`. CSRF guard on POSTs via Origin/Host comparison.
- Tray icon (Windows) with status header, conditional **Cut delay**,
  **Open dashboard / dock**, **Copy RTMP URL**, **Quit**. Hand-rolled `.ico`
  generated at build time. Runs with no console window
  (`#![windows_subsystem = "windows"]`).
- Port-conflict pre-flight: detects the owning PID + executable name via
  `GetExtendedTcpTable` + `QueryFullProcessImageNameW`, pops a native
  modal asking the user to switch to the next free port or quit, persists
  the choice.
- 86 unit tests covering the state machine, AMF0 codec + recursion guard,
  H.264 + Enhanced RTMP IDR detection, ring-buffer eviction with in-flight-
  read protection, port-conflict FFI roundtrip, HTTP parsing, CSRF policy,
  config form parsing + save/load round-trip, and `accepts_gzip` content
  negotiation.

### Notes

- Windows-only at this version. The code is mostly portable but the tray,
  port pre-flight, and process / RSS sampler have Windows-specific paths.
- No automated release pipeline yet. Build from source per the README.

[Unreleased]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.15...HEAD
[0.1.15]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.14...v0.1.15
[0.1.14]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.13...v0.1.14
[0.1.13]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.12...v0.1.13
[0.1.12]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.11...v0.1.12
[0.1.11]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.10...v0.1.11
[0.1.10]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.9...v0.1.10
[0.1.9]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/Soulhackzlol/InstantClone/compare/v0.1.0...v0.1.6
[0.1.0]: https://github.com/Soulhackzlol/InstantClone/releases/tag/v0.1.0
