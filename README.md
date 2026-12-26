<div align="center">

<sub><b>English</b> &nbsp;·&nbsp; <a href="README.es.md">Español</a></sub>

<br/>
<br/>

<img src="docs/preview.svg" alt="InstantClone, free open-source OBS stream delay and multistream (simulcast) RTMP proxy" width="100%"/>

<br/>

<a href="https://github.com/Soulhackzlol/InstantClone/releases/latest"><img alt="Download for Windows" src="https://img.shields.io/badge/Download%20for%20Windows-5ac8fa?style=for-the-badge&labelColor=11141a&logo=windows&logoColor=white"/></a>
<a href="https://github.com/Soulhackzlol/InstantClone/releases/latest"><img alt="Download for Linux" src="https://img.shields.io/badge/Download%20for%20Linux-1c2129?style=for-the-badge&labelColor=11141a&logo=linux&logoColor=white"/></a>


<a href="#quickstart"><img src="https://img.shields.io/badge/-Quickstart-1c2129?style=for-the-badge&labelColor=11141a"/></a>
<a href="#features"><img src="https://img.shields.io/badge/-Features-1c2129?style=for-the-badge&labelColor=11141a"/></a>
<a href="#how-it-works"><img src="https://img.shields.io/badge/-How%20it%20works-1c2129?style=for-the-badge&labelColor=11141a"/></a>
<a href="#http-control"><img src="https://img.shields.io/badge/-HTTP%20API-1c2129?style=for-the-badge&labelColor=11141a"/></a>

<br/>
<br/>

<sub><a href="https://youtu.be/MK02-bGvD8I"><b>▶ Watch the setup tutorial</b></a> &nbsp;·&nbsp; Spanish or English audio, with subtitles</sub>

<br/>
<br/>

<a href="https://github.com/Soulhackzlol/InstantClone/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/Soulhackzlol/InstantClone/ci.yml?branch=main&style=flat-square&label=ci&color=34c759&labelColor=11141a"/></a>
<a href="https://github.com/Soulhackzlol/InstantClone/releases"><img alt="release" src="https://img.shields.io/github/v/release/Soulhackzlol/InstantClone?include_prereleases&style=flat-square&color=5ac8fa&labelColor=11141a&display_name=tag&sort=semver"/></a>
<a href="LICENSE"><img alt="GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-d4d8e1?style=flat-square&labelColor=11141a"/></a>
<img alt="Windows and Linux" src="https://img.shields.io/badge/platform-windows%20%7C%20linux-7a7d8a?style=flat-square&labelColor=11141a"/>
<a href="https://alternativeto.net/software/instantclone/about/"><img alt="Listed on AlternativeTo" src="https://img.shields.io/badge/AlternativeTo-listed-5ac8fa?style=flat-square&labelColor=11141a&logo=alternativeto&logoColor=white"/></a>

</div>

<br/>

<div align="center">

### A zero-glitch stream delay for OBS.

One feed in. A buffered delay you **arm**, **activate**, and **cut** on the fly, fanned out to every platform at once. Free and open source.

</div>

<br/>

<div align="center">
<img src="docs/pipeline.svg" alt="One OBS feed enters InstantClone's disk-backed ring buffer, is held N seconds, then fans out to Twitch, YouTube, Kick and custom RTMP at once" width="100%"/>
</div>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Quickstart

<sub>First launch opens a short welcome (language and three quick choices) and a setup wizard that walks you through all of this. The steps below are the same thing by hand.</sub>

<table>
<tr>
<td valign="top" width="50%">

**1 · Run it**

```text
Windows:  download instantclone.exe → double-click.
          or: winget install Soulhackzlol.InstantClone, then run instantclone
Linux:    chmod +x instantclone-*-linux-x64 → run it.
Dashboard opens at http://127.0.0.1:7799
```

That's the whole install. On Windows a tray icon sits in the systray while it runs; right-click for the dashboard, dock, one-click **Cut**, or **Quit**. Closing the tab doesn't kill the proxy, only Quit does. Linux has no tray, so the dashboard is the whole control surface and Quit and Restart live in its System → About tab.

<sub>First launch, Windows SmartScreen may say "unknown publisher" because the build isn't code-signed yet. Click **More info → Run anyway**, or check it against the `SHA256SUMS.txt` on the release. If an antivirus flags it, it's a false positive: [what happened with 0.2.0 and what changed](https://s1moscs.dev/instantclone/blog/windows-defender-false-positive).</sub>

</td>
<td valign="top" width="50%">

**2 · Point OBS at it**

Close OBS and click **Register with OBS** in the dashboard's **OBS** tab (setup offers it too). OBS's current profile now streams to InstantClone, key included: open OBS and press **Start Streaming**. Your old stream settings are kept, and **Unregister** puts them back.

**Multi-track via InstantClone** works on Auto out of the box. Your real platform keys go into the **Destinations** tab, not OBS. Streaming to Twitch? Setup's **Get my key from Twitch** fills it in with one approval.

<sub>OBS never opened yet, or prefer to pick it yourself? In <b>Settings → Stream</b> choose Service <b>InstantClone</b>, any key (<code>main</code>). Manual: Service <b>Custom</b>, Server <code>rtmp://localhost:1935/live</code>, Key <code>main</code>. On Streamlabs Desktop, connect it from the same tab instead.</sub>

</td>
</tr>
</table>

**3 · Arm, activate, cut**

<div align="center">
<img src="docs/states.svg" alt="Three steps to a stream delay: Arm fills the buffer while you stay live, Activate goes delayed with zero glitch, Cut snaps back to live" width="100%"/>
</div>

<table>
<tr><td align="center" width="40"><b>1</b></td><td>Type a delay (e.g. <kbd>15</kbd>s) and hit <b>Arm</b>. The buffer pre-fills from the live feed without touching what's going out.</td></tr>
<tr><td align="center"><b>2</b></td><td>When it reads <code>ARMED</code>, hit <b>Activate</b>. Viewers jump back to a keyframe at least that old and see those seconds once more, then stay that far behind. No reconnect, no glitch.</td></tr>
<tr><td align="center"><b>3</b></td><td><b>Cut</b> to snap back to live any time, or <b>&#9201; Cut after this airs</b> to auto-cut the moment your reaction reaches viewers. No counting the delay in your head.</td></tr>
</table>

> [!IMPORTANT]
> Windows Firewall prompts on first launch because the proxy listens on <code>:1935</code> (RTMP) and <code>:7799</code> (web). Allow it on **Private networks** only.

> [!NOTE]
> Windows 10/11 and Linux (x86-64, from 2022 on: Ubuntu 22.04, Debian 12, Fedora, Arch and others) are supported. On Linux it runs headless on a VPS or on an Ubuntu desktop; the browser dashboard is the control surface (there is no native tray). macOS is not supported yet.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Why

I wanted a delay buffer for my own stream and went looking. The polished option I found was [InstantDelay](https://instant-delay.com/), which is paid. I'd rather have something I could rebuild from scratch, understand end-to-end, and adapt to my setup, so I wrote this instead.

Once it existed, the parts I'd actually wanted ended up in it: a real two-phase arm/activate (so the moment you go live with delay is **zero glitch** on the destination player), several destinations at once (so it doubles as a free multistream / simulcast tool, a self-hosted alternative to Restream), an OBS browser-dock, and a stats overlay you can drop in as a browser-source.

<sub>InstantClone is an independent project, not affiliated with or endorsed by InstantDelay or its developers.</sub>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Features

<table>
<tr>
<td valign="top" width="50%">

**🎯 Multistream to every platform**
Simulcast one OBS feed to Twitch, YouTube, Kick, and custom RTMP at once, a free self-hosted alternative to Restream. Toggle each independently, watch per-destination bitrate live. A **Test destination** streams to a tiny receiver on your PC so you can rehearse arm/activate/cut with no key and nothing leaving your machine.

</td>
<td valign="top" width="50%">

**⏱ Scheduled safe cut**
**Cut after this airs** marks the live edge and auto-cuts once it has reached viewers on every destination. Perfect for match-end reactions without doing delay math in your head.

</td>
</tr>
<tr>
<td valign="top">

**📱 Vertical (9:16) for free**
In OBS, turn on **Enhanced Broadcasting** (**Multi-track via InstantClone** on the InstantClone service) and pick your vertical canvas (for example Aitum Vertical) under **Additional canvas**, then set any non-Twitch destination's format to **Vertical**. InstantClone sends that 9:16 canvas to TikTok, YouTube Shorts, or Kick mobile, with or without a Twitch destination. Switch the Vertical destination on before you start streaming: without Twitch, the vertical track is only encoded while one is on. Streaming to Twitch too? Twitch **Dual Format** provides the same canvas.

</td>
<td valign="top">

**🎚 VOD audio + copyright-safe routing**
Keep music live but out of the recording. A short guide in the dashboard adds a second audio track (a bundled OBS script, three steps); then per destination pick an **Audio track**, Twitch keeps **Both**, send the clean **Track 2** to YouTube to dodge copyright, or **Track 1** to Kick.

</td>
</tr>
<tr>
<td valign="top">

**📡 Enhanced Broadcasting passthrough**
When OBS goes multi-track "Auto", InstantClone proxies Twitch's config, routes to the session IVS endpoint, and forwards every per-track SPS/PPS bit-faithfully so the transcode ladder lights up. Non-Twitch destinations get a clean flattened single track.

</td>
<td valign="top">

**🔒 RTMPS sending (Kick + any `rtmps://`)**
The connection upgrades to TLS for `rtmps://` URLs, reusing the Windows schannel already linked, so no second TLS stack. Kick is a paste-your-Server-URL platform in the wizard, with the `/app` path added automatically.

</td>
</tr>
<tr>
<td valign="top">

**🎛 OBS dock + no-code overlays**
A 280×340 control dock lives inside OBS so you're not alt-tabbing mid-match. The **Overlay** tab is a Studio: pick a ready-made stats overlay, copy its URL, drop it into OBS as a browser-source, or redesign it live.

</td>
<td valign="top">

**⚡ Live delay adjustment**
Re-arm or nudge the delay up/down without disarming first, with one typed value and an **Adjust** button. Capacity-aware: it refuses a delay the buffer can't hold and tells you exactly how many MB it needs.

</td>
</tr>
<tr>
<td valign="top">

**⌨ Global hotkeys**
Bind delay on/off, arm, activate, cut, **cut after this airs**, and ending crash protection to a key combo that fires while a fullscreen game holds focus. Every binding needs a modifier so nothing trips mid-match, a combo another app already owns is flagged on the row instead of failing silently, and a refused action reaches you as a tray balloon.

</td>
<td valign="top">

**🎹 MIDI pads and decks**
Map the same actions to a pad or knob, learned by pressing the control rather than typing a note number. Each mapping remembers which device it came from, so two controllers can drive different actions even when they send the same note, and you can narrow which device InstantClone listens to.

</td>
</tr>
<tr>
<td valign="top">

**🎬 Streamlabs Desktop**
Connect it once from the **OBS** tab and keep going live from Streamlabs' own **Go Live** button, signed in with Twitch. Enhanced Broadcasting and the Twitch VOD Track keep working, and what goes out is up to you: YouTube, Kick, any RTMP, with or without a Twitch destination.

</td>
<td valign="top">

**🌍 English and Spanish, always up to date**
The dashboard, the OBS dock and the sign-in page speak English and Spanish: pick one on first launch or in **System → General**. Every page follows changes by itself, from another window, the dock or the API, with no F5. The Logs tab and Windows' own dialogs and tray stay in English.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**🛡 Crash protection**
If OBS crashes or freezes, every destination stays live on a reconnect screen (eleven styles that move, your colours and text) with silent audio, for up to 5 minutes. OBS coming back resumes on the same connection at its first keyframe, Enhanced Broadcasting included: each track gets its own screen and OBS is handed the same Twitch session. HEVC and AV1 tracks hold their last frame. End it early from the dashboard, the OBS dock, the tray, a hotkey or a MIDI pad.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**⏪ Delay transition** <sub>experimental</sub>
Turning a delay on or raising it sends viewers back in time, so they would see the last seconds twice. Turn this on in **System → Extras** and they get a one-second screen instead ("Going back in time"), in the same styles as crash protection, with its own colours and words. An optional catch-up screen covers the delay going down or off. H.264 and 8-bit HEVC; AV1 and 10-bit HEVC jump as before.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**🧩 Integrations**
InstantClone talks to Discord, Twitch chat, your phone, OBS and your own tools. It can start on follows, subs, gifted subs, bits, raids, channel point rewards and ad breaks, and on OBS recording, replays or a muted mic. One click adds a crash alert, on-stream Twitch alerts, a `!delay` command, mod controls, a highlight button that clips what viewers actually saw, a Discord card that writes your stream's timeline, YouTube chapters, an on-air light and more, and a step builder covers the rest, down to OBS scenes, filters, recording and hotkeys, and smart lights and plugs on your network (WiZ, LIFX, Govee, Yeelight, Kasa, Shelly, WLED) with no hub. Something not working? Every integration's menu has **Report a problem**.

</td>
</tr>
<tr>
<td valign="top">

**📲 Phone deck**
Your phone becomes a control deck, over your own Wi-Fi, with no app to install. Switch it on in **Integrations**, scan the code (or type the address and a 6-digit code if your camera shows the link as text), and pick a ready-made deck. Keys run your integrations and the delay; add scenes, a mixer, counters, goals, timers, chat and events, on tabs you arrange. Move, resize and restyle every key on the phone or on your PC, with undo.

</td>
<td valign="top">

**🎛 Stream Deck plugin** <sub>experimental</sub>
A plugin for Elgato Stream Deck and Ajazz / Mirabox Stream Dock, installed from **Integrations** in one click. Keys for delay on/off, cut now and any integration, in five themes. On the same PC it finds InstantClone by itself, whatever the port or password.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**💬 Every chat in one place**
Your Twitch chat and the Kick, YouTube and TikTok chats of the places you stream to, in one view: in an OBS dock, a popout window, on stream, and on the phone deck. No login needed for the others, and extra chats (a friend's, a co-stream) join by pasting a link. Emotes show as pictures, 7TV, BetterTTV and FrankerFaceZ included, with an icon for each platform and for mods, VIPs and subs. Chat commands can run on every chat, or only the ones you pick. Turn it into a chat overlay on the Overlay tab, Chat page: its style, how messages come and go, and what happens when a mod deletes one. Tap a message to show it big on stream, or let chat vote by typing a number.

</td>
</tr>
</table>

> [!TIP]
> **One-click OBS registration.** The setup wizard can add an "InstantClone" entry to OBS's Service dropdown for you (writes `services.json` with a `.bak` first). It only writes while OBS is closed, because OBS rewrites its service list when it quits; after a port change, an entry left out of date updates by itself once OBS closes.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## How it works

<table>
<tr>
<td valign="top" width="50%">

**Two-phase by design.** You **arm** a buffer (a target size in seconds). InstantClone pre-fills it from the live OBS feed without touching what's going out. Once it's full you hit **Activate**, and the switch to delayed is instant on screen: the player just jumps from the live edge to the keyframe at least N seconds back, so viewers are never closer to live than you set. Those last seconds play once more, which is what going back in time means (the experimental **Delay transition** covers them with a one-second screen).

</td>
<td valign="top" width="50%">

**Cutting is the same trick in reverse.** You hit **Cut**, InstantClone lines up on the nearest keyframe near the live edge, fixes the timestamps so they keep counting forward smoothly, and resumes. What hadn't aired yet is skipped. No reconnect, no black frame, no glitch.

</td>
</tr>
</table>

> [!NOTE]
> The delay buffer lives on disk and resets every time you close the app, so nothing piles up between sessions. Ask for more delay than it can hold and the app tells you exactly what it needs instead of stalling.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## HTTP control

<table>
<tr>
<td valign="top" width="62%">

| | Endpoint | Body | What it does |
|:---|---|---|---|
| <kbd>POST</kbd> | `/arm` | `ms=15000` | Start filling a 15 s buffer, up to 1 hour (`ms=3600000`). Not live yet. <code>409</code> while OBS isn't streaming or once the buffer can't hold it. |
| <kbd>POST</kbd> | `/activate` | | Activate the armed delay. <code>409</code> if not ready. |
| <kbd>POST</kbd> | `/disarm` | | Cancel arming, drop the buffer without going live. |
| <kbd>POST</kbd> | `/stop` | | Cut back to live (same as the **Cut** button). |
| <kbd>POST</kbd> | `/cut-after` | | Mark the live edge; auto-cut once it airs everywhere. |
| <kbd>POST</kbd> | `/cut-after/cancel` | | Drop a pending scheduled cut. |
| <kbd>POST</kbd> | `/delay` | `ms=NNN` | One-shot: arm, auto-activate as soon as ready. |
| <kbd>POST</kbd> | `/crash-protection/end` | | End the reconnect screen now: every destination ends. |
| <kbd>GET</kbd> | `/state` | | One-shot JSON snapshot. |
| <kbd>GET</kbd> | `/overlay-state`, `/overlay-events` | | The same as `/state` and `/events`, trimmed to what an overlay may show. No password needed, so use these in a browser source. |
| <kbd>GET</kbd> | `/events` | | Server-sent stream of state JSON. Push-only. |

</td>
<td valign="top" width="38%">

<br/>

**Stream Deck recipe**

The easiest way is the plugin: **Integrations → Stream Deck → Install**. Without it (or for Bitfocus Companion), in **Integrations**, add one that starts with **A button** and does a **Delay action**, then press **Make an address**. Use that address in Stream Deck's **Website** action with **GET request in background** on, or as an HTTP request in Bitfocus Companion. It works with a dashboard password too, so keep it secret.

A plugin that can POST can call the API directly:

```text
URL:    http://127.0.0.1:7799/arm
Method: POST
Body:   ms=15000
```

</td>
</tr>
</table>

<details>
<summary>Sample <code>/state</code> response</summary>

```json
{
  "phase": "active",
  "armed_delay_ms": 15000,
  "current_delay_ms": 15040,
  "buffer_fill_ms": 15000,
  "ingest_alive": true,
  "egress_alive": true,
  "destinations_alive": 2,
  "destinations_total": 3,
  "stats": { "tags_sent": 184302, "bytes_sent": 1338294104, "cuts": 1, "bitrate_kbps": 6020 }
}
```

</details>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Under the hood

<details>
<summary><b>RTMP + Enhanced Broadcasting internals</b></summary>

<br/>

- **Full OBS-parity RTMP handshake.** `connect` carries the same codec-capability bag librtmp ships (`audioCodecs=3191`, `videoCodecs=252`, `videoFunction=1`), the Enhanced-RTMP `fourCcList` (AVC / HEVC / AV1 / VP9 / Opus / AC-3 / FLAC), `Set Chunk Size` before connect, `FCUnpublish → deleteStream` on shutdown, and RTMP Acknowledgement (BYTES_READ_REPORT) at the peer-declared window/10 threshold on both ingest and egress.
- **Enhanced Broadcasting passthrough to Twitch.** When OBS hits multi-track "Auto" we proxy Twitch's `GetClientConfiguration`, route egress to the session-allocated IVS endpoint, and forward every per-track SPS/PPS bit-faithfully so the transcoded ladder lights up regardless of account tier. Non-Twitch destinations get the horizontal primary track by default; ladder tags with `TrackId != 0` are dropped to avoid the multi-frame-per-PTS storm that crashes YouTube's decoder. EB cuts land on the primary track's IDR (not whichever ladder rung's keyframe wins the `partition_point`) so the destination decoder always has its anchor.
- **Vertical (9:16) canvas selection.** The vertical canvas is identified by decoding each track's SPS for orientation (portrait, largest area) rather than trusting Twitch's private session JSON, and it self-heals as the vertical canvas comes and goes.
- **Twitch VOD audio, unlocked on the InstantClone service.** OBS hardcodes its VOD Track to the service literally named "Twitch" (`ServiceSupportsVodTrack == {"Twitch"}`), so it's locked on the InstantClone service. A tiny bundled OBS script (`optional-vod-unlocker.lua`, downloaded from the dashboard) attaches the same second audio encoder OBS's own VOD Track would, without the gate. Its wire-format reader matches OBS's `flv_packet_audio_ex` byte-for-byte (`AudioPacketType` in byte 0, `TrackId` at byte 6). OBS 32.2+ needs the script; older OBS can still use the built-in VOD Track checkbox (we write `EnableCustomServerVodTrack` to OBS 32's `user.ini`, falling back to `global.ini`).
- **Per-destination audio routing.** Non-selected tracks are dropped and the chosen one is flattened to a standard single-track tag (AAC rewritten to legacy `0xAF`), mirroring the video-side `flatten_multitrack_video`. If the chosen track isn't being sent, it falls back to the live track rather than going silent.

</details>

<details>
<summary><b>Buffer, build, and test coverage</b></summary>

<br/>

<table>
<tr><td><b>RAM, idle</b></td><td align="right"><code>~2.5 MB</code></td><td width="24"></td><td><b>RAM, 1080p60 + delay</b></td><td align="right"><code>~3.7 MB</code></td><td width="24"></td><td><b>Runtime deps</b></td><td align="right"><code>tokio, bytes, ureq</code></td><td width="24"></td><td><b>Tests</b></td><td align="right"><code>1,200+</code></td></tr>
</table>

<sub>RAM is Task Manager's memory column for v0.2.3 on Windows 11: the median of 5 runs, a 6 Mbps test stream, a 15 s delay and one local destination, with no dashboard open. With 25 integrations, four pages open, crash protection and the delay transition on, it is about 6 MB. Each time it draws one of those two screens for your stream, it uses about 30 MB for a few seconds, at the lowest CPU priority.</sub>

**Buffer.** Disk-backed by default (`./instantclone.buf`; a new install starts at 300 MB, less on a nearly full disk: about 6 min 30 s at 6 Mbps, 3 min 50 s at 10 Mbps), kept off RAM because it can run to hundreds of MB. The only thing in RAM is its index, about 2 MB for 10 minutes at 60 fps. The file resets on every clean shutdown, so nothing accumulates between sessions, and every way of arming (dashboard, dock, API, hotkeys, MIDI, chat) refuses a delay the buffer can't hold once OBS's bitrate is measured, and says what size it needs. Delays go up to 1 hour; the buffer size decides how much of that you can use (a 15 min delay at 6 Mbps needs about 690 MB).

**Build.** Rust 1.89+ stable. No npm, no submodules, no platform SDKs.

```powershell
git clone <repo>
cd instantclone
cargo build --release
.\target\release\instantclone.exe
```

The dashboard HTML is minified at build time by `build.rs` and embedded into the binary as plain text (no gzip: compressed blobs make antivirus scanners read the exe as packed). The optional VOD-unlocker OBS script is embedded too and handed to the browser as a Save-As download, so it always matches the running binary and needs no network.

**Sync disk I/O on the ring-append hot path, by choice.** The buffered write lands in the OS page cache in microseconds and the kernel flushes in the background, so the page cache is already the async buffer; the index and the bytes advance under one lock so a reader never sees a tag whose bytes aren't on disk yet.

**Tests.** `cargo test --release` covers the state machine (`arm → preparing → ready → active → cut`), AVC + Enhanced-RTMP IDR detection, AMF0 (including Strict Array + recursion guard), settings round-trip, ring-buffer eviction with in-flight-read protection, HTTP parsing, CSRF policy, port pre-flight, content negotiation, Enhanced Broadcasting per-track seq-header cache + TrackId-aware tag selection, multi-track audio + per-destination routing, SPS orientation parsing for vertical selection, the Enhanced Broadcasting config built from OBS's canvases and GPU encoders, the OBS `services.json` patcher, the update-check parser, the hand-rolled SHA-256 (NIST vectors), the RTMP chunk-stream reader/writer, the scheduled safe-cut state machine, the hotkey and MIDI binding tables (including the device that tells two controllers apart), crash protection (crash vs. stop vs. freeze detection, the lossless reconnect-screen encoder checked against ffmpeg, per-track framing for Enhanced Broadcasting, silent AAC), the integrations engine (steps, templates, recipes, chat, Discord cards, on-stream alerts, the stream timeline, OBS actions and events, Twitch EventSub), and the self-update download + checksum-verify + exe swap. **1,200+ tests, all green.** The pages have their own: `node --test web/tests/*.test.mjs`, nothing to install. Some check a page's logic by itself, and one fails when a text in the app has no Spanish. The `live-` ones open the built app in Chrome, use its controls the way a hand would, and check that each one does what it says and is still set after a restart.

</details>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Status

**Daily-driver ready on Windows.** I use it on my own streams, and a growing group of streamers now run it daily too. CI runs fmt + clippy (`-D warnings`) + 1,200+ tests on every push, and a tagged commit auto-builds and publishes a release with a `SHA256SUMS.txt` alongside (no code-signing certificate yet, so the OS may warn on first launch).

**What's rough, honestly**

- **No native tray on Linux.** Windows has a system-tray icon; on Linux the control surface is the web dashboard (Quit and Restart live in its System → About tab). macOS isn't supported yet.
- **Transcoded ladder isn't guaranteed without EB.** Only Twitch Partners get a transcode slot every time; everyone else stays Source-Only, where some hardware decoders fail above ~8 Mbps (Twitch's allocation behaviour, not the proxy). For a guaranteed ladder use Enhanced Broadcasting; otherwise keep bitrate near ~6000 Kbps.
- **Hand-rolled HTTP server.** Smaller binary than `hyper`, but I own the entire HTTP surface. Worth re-evaluating if it grows.

> [!WARNING]
> This is a hobby project I use myself, not a vendor product. If you stream paid esports, validate it against your own pipeline before trusting it on a tournament night.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## FAQ

<details>
<summary><b>Does streaming to several platforms lower my quality?</b></summary>

<br/>

No. InstantClone forwards the exact encoded feed from OBS to each destination without re-encoding, so every platform gets the same quality OBS produced. What it does use is **upload bandwidth**: each destination receives the full bitrate, so three destinations need roughly three times the upload. The dashboard shows an "Upload bottleneck" warning and suggests keeping your OBS bitrate under ~80% of your upload.

</details>

<details>
<summary><b>Is the delay applied to every platform at once?</b></summary>

<br/>

Yes. The buffer sits before the fan-out, so every destination plays from the same delayed position. Arm, activate, and cut affect all of them together.

</details>

<details>
<summary><b>How much delay can I set?</b></summary>

<br/>

As much as the buffer holds, up to 1 hour. A new install's 300 MB file is about 6 and a half minutes at 6 Mbps (less at higher bitrates). You can make it bigger; the dashboard refuses a delay the buffer can't hold and tells you exactly how many MB it needs, so it never stalls silently.

</details>

<details>
<summary><b>Does it re-encode or touch my video?</b></summary>

<br/>

No. OBS's video and audio go out as OBS encoded them. Only their containers get rewritten, when a destination takes one track out of several; the picture and the audio samples are untouched. The one thing InstantClone encodes itself is the crash protection reconnect screen, which only airs while OBS is gone.

</details>

<details>
<summary><b>Where do my real stream keys go?</b></summary>

<br/>

In InstantClone's **Destinations** tab, never in OBS. OBS only ever points at InstantClone with one service and a throwaway key; InstantClone holds each platform's real key and fans your feed out to them. So your keys live in one place, and you toggle destinations on and off without touching OBS.

**Your keys never leave your PC.** InstantClone has no servers of its own and no telemetry: keys are stored locally on your machine and only ever sent to the platform ingest servers you choose to stream to. Running the app sends us nothing, we never see your keys, your stream, or anything else. It's open source, so you can verify that yourself.

</details>

<details>
<summary><b>My antivirus flagged it. Is it safe?</b></summary>

<br/>

Yes. Every release is built by GitHub Actions from this repository's code, with a `SHA256SUMS.txt` to check your download against. Because the exe isn't code-signed, some engines judge it by its looks: 0.2.0 was flagged that way, and 0.2.1 stopped doing the things that looked suspicious (hidden command windows, a "packed" exe) without removing a feature. If yours still flags a release, [open an issue](https://github.com/Soulhackzlol/InstantClone/issues/new/choose) and I'll report it as a false positive. The whole story is [on the blog](https://s1moscs.dev/instantclone/blog/windows-defender-false-positive).

</details>

<details>
<summary><b>Can I control the delay with a hotkey or a MIDI controller?</b></summary>

<br/>

Yes, both. Six actions bind to a global keyboard shortcut, a MIDI pad or knob, or both, in **System → Controls**: delay on/off, arm, activate, cut to live, **cut after this airs**, and ending crash protection. Hotkeys fire while a fullscreen game holds focus, so you never alt-tab mid-match, and every binding needs a modifier (Ctrl, Alt, Shift or Win) so a stray keypress can't trip a delay action. MIDI mappings are learned by pressing the control rather than typing a note number, and each one remembers which device it came from, so two controllers can drive different actions. Windows only for now.

</details>

<details>
<summary><b>Does it work with Streamlabs Desktop?</b></summary>

<br/>

Yes. Connect it once from the **OBS** tab (or during setup), sign Streamlabs in with Twitch and go live from its **Go Live** button. You don't change anything inside Streamlabs. If it's signed in with another platform, the dashboard says so.

</details>

<details>
<summary><b>Does it work with StreamElements?</b></summary>

<br/>

Yes. SE.Live is a plugin inside OBS, so you connect OBS as usual and your StreamElements overlays and alerts stay where they are. Leave SE.Live's own **Multistreaming** off, since InstantClone already does that part. SE.Live support is new, so if something looks off, [open an issue](https://github.com/Soulhackzlol/InstantClone/issues).

</details>

<details>
<summary><b>Does it run on macOS or Linux?</b></summary>

<br/>

Windows 10/11 and **Linux (x86-64)** both run it. On Linux it works headless on a VPS or on an Ubuntu desktop, driven by the browser dashboard (there is no native tray, so Quit and Restart live in the dashboard's System → About tab). For a network-exposed setup, turn on the optional dashboard password and pair it with TLS via a reverse proxy. macOS isn't supported yet.

</details>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Connect

<p>
<a href="https://twitch.tv/s1moscs"><img alt="Twitch @s1moscs" src="https://img.shields.io/badge/Twitch-%40s1moscs-9146FF?style=flat-square&logo=twitch&logoColor=white&labelColor=11141a"/></a>
&nbsp;<a href="https://x.com/s1moscs"><img alt="X @s1moscs" src="https://img.shields.io/badge/X-%40s1moscs-000000?style=flat-square&logo=x&logoColor=white&labelColor=11141a"/></a>
&nbsp;<a href="https://youtube.com/@s1moscs"><img alt="YouTube @s1moscs" src="https://img.shields.io/badge/YouTube-%40s1moscs-FF0000?style=flat-square&logo=youtube&logoColor=white&labelColor=11141a"/></a>
&nbsp;<a href="https://discord.com/users/s1moscs"><img alt="Discord @s1moscs" src="https://img.shields.io/badge/Discord-%40s1moscs-5865F2?style=flat-square&logo=discord&logoColor=white&labelColor=11141a"/></a>
</p>

Catch me streaming while building this, or just chat about the project. Bug reports and feature ideas → [Issues](https://github.com/Soulhackzlol/InstantClone/issues) and [Discussions](https://github.com/Soulhackzlol/InstantClone/discussions).

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## License

[GPL-3.0](LICENSE). Use it, modify it, run it on whatever stream you like. If you distribute a modified version (including a "Pro" fork, a bundled installer, or a paid front-end), your source has to ship under the same license, publicly. I built this as a free alternative because I wanted one for myself; GPL is what keeps forks free too.

Built by [s1moscs](https://s1moscs.dev).
