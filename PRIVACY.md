# InstantClone privacy policy

Last updated: 13 December 2026. Applies to every version of InstantClone, the desktop app published at https://github.com/Soulhackzlol/InstantClone. Older versions do a subset of what is described here.

## The short version

- InstantClone runs on your PC. It has no servers, no accounts of its own, no analytics and no telemetry.
- The people who make InstantClone never receive your data: not your stream, not your keys, not your Twitch login, not your viewers' data.
- What it keeps, it keeps in files on your PC. What it sends, it sends only to the services you set up yourself (your streaming platforms, Twitch, Discord, and so on), and only to do what you asked.
- You can delete all of it at any time by deleting its files.

## What InstantClone keeps on your PC

All of these live in the folder next to `instantclone.exe` (the folder you run it from), unless noted.

| File | What is in it |
|---|---|
| `instantclone.config.json` | Your settings, including your destinations' server addresses and **stream keys**, the Discord webhook and phone (ntfy) addresses you enter, your goals and timers, the optional dashboard password (stored only as a salted PBKDF2 hash), and the access keys for the OBS dock and for OBS's connection to InstantClone. |
| `instantclone.integrations-data.json` | Only if you use Integrations: your **Twitch login tokens** (access and refresh tokens, for your account and an optional bot account), plus what your integrations keep between streams: counters, saved texts, goal and timer progress, how often each integration ran, per-viewer values you created (such as points, keyed by the viewer's Twitch login name; a value of 0 is not stored), and when a viewer last used a command with a long cooldown. |
| `alerts-media/` | Sounds and pictures you upload for alerts. |
| `instantclone.buf` | The delay buffer: the last few minutes of your own stream, so it can be played back with a delay. It is deleted when InstantClone closes normally. After a crash it stays until the next start reuses it. |
| `instantclone-crash.log` | Written only if the app crashes. Secrets are removed and web addresses are cut back to their host name before anything is written. |
| `instantclone-trace.log` | Off by default. Only written if you switch on detailed diagnostics (System, Advanced diagnostics). |

InstantClone also changes a few things outside that folder, all of them on your PC:

- It adds the InstantClone service to OBS's settings (and removes it when you unregister). If you switch on the Twitch VOD track, it also sets the flag in OBS's `global.ini` that shows that option.
- If you connect Streamlabs, it adds InstantClone to Streamlabs' list of streaming services while connected.
- It can put a shortcut on your desktop that starts InstantClone and OBS together, if you ask for one.
- It can add itself to Windows startup if you switch that on.
- A winget install records its version in your Windows user's list of installed apps.

Kept **in memory only**, and gone when the app closes: the activity log (the last 1,500 lines), the last few minutes of chat (used by the "chat activity" trigger and "wait for chat" steps), the stream timeline, and the events list in the OBS dock.

**How it is protected.** These files are protected by your Windows user account, the same way OBS keeps its own stream key: they are not encrypted, so treat them like a password and do not share them or post screenshots of them. The dashboard only listens on your own PC (`127.0.0.1`) unless you choose to open it to your network, and it can require a password. Diagnostics you copy from the Logs tab, and the crash log, have the secrets from your settings removed (stream keys, webhooks, access keys and the password hash), and web addresses cut back to their host name. Your Twitch login tokens are never written to the log.

**How long it is kept.** Until you change or delete it. Nothing expires on its own, apart from the buffer (deleted when the app closes normally), the in-memory items above, and Twitch tokens, which Twitch itself expires if they are not used for 30 days.

## What InstantClone sends, and where

InstantClone only connects to a service when you set it up or ask for it.

- **Your streaming destinations** (Twitch, YouTube, Kick, Restream or any server you add): your stream, with the stream key you entered, so the platform can put it live. Each platform's own privacy policy applies to what it receives.
- **Twitch**, if you connect a Twitch account in Integrations. You log in on twitch.tv with Twitch's device code flow, so InstantClone never sees your password. It then uses Twitch's APIs to read your chat, follows, subscriptions, bits, channel point redemptions, raids and ad breaks, and to do what your integrations ask: post in chat, make clips and stream markers, change the title, manage channel point rewards, and run moderation commands (timeouts, bans, shoutouts, announcements) you set up. These are the permissions it asks for: `chat:read chat:edit channel:manage:broadcast clips:edit moderator:read:followers channel:read:subscriptions bits:read channel:read:redemptions channel:manage:redemptions channel:read:ads moderator:manage:banned_users moderator:manage:shoutouts moderator:manage:announcements` (a bot account only gets `chat:read chat:edit`). Logging out in InstantClone revokes the token at Twitch and deletes it from your PC. You can also remove InstantClone at https://www.twitch.tv/settings/connections at any time.
- **Twitch, for your stream key**, if you click "Get my key from Twitch" on a Twitch destination. You log in the same way, and InstantClone also asks for `channel:read:stream_key` so it can read your key from Twitch's API and fill it in. If Integrations already has your account, that extra login is revoked straight after; otherwise it becomes your Integrations login.
- **Twitch's Enhanced Broadcasting service**, when you stream to Twitch with Enhanced Broadcasting or the VOD track on. OBS (or Streamlabs) asks Twitch which encoder settings to use, and InstantClone passes that request on to Twitch (`ingest.twitch.tv`) and the answer back. The request is the one OBS would send to Twitch without InstantClone: it includes your stream key and your PC's graphics card, CPU and OBS details. Without a Twitch destination, InstantClone answers OBS itself and nothing is sent.
- **Discord**, if you add a Discord webhook: the messages your integrations or alerts send, posted to that webhook.
- **ntfy**, if you connect your phone: the notifications you set up, sent to the ntfy topic you chose (ntfy.sh by default, or your own server).
- **Web addresses you add** to a "web request" step, including the ready-made ones that use decapi.me (stream uptime, follow count, account age, current game): the request that step describes.
- **Devices on your PC or local network**, if you use them: OBS's WebSocket server, MIDI devices, and smart lights (WiZ, LIFX, Govee, Yeelight, Kasa, Shelly, WLED). "Find lights on my network" looks for lights on your local network. None of this leaves your network.
- **GitHub**, to check for updates: shortly after start and then once a day, InstantClone asks GitHub's public API what the latest release is. "Update now" downloads the new version and its checksum from GitHub. No data about you or your PC is sent beyond what any web request carries (your IP address, and the app's name and version). You can switch the check off in System, About.
- **Google Fonts and jsDelivr**: the alerts page and overlays you add to OBS load a font from Google Fonts when you pick one that is not a system font, and the test destination's player page loads its video player from jsDelivr. As with any web page, those services see the request.

Nothing is sent to the people who make InstantClone. There is no usage tracking, no crash reporting and no install counter.

## Your viewers

If you use Integrations, InstantClone processes your viewers' public Twitch information as Twitch delivers it to you: their login and display name, chat messages, and events such as follows, subs and bits. Chat is held in memory for a few minutes. What is kept longer is only what you build integrations to keep (per-viewer values and command cooldowns, by login name), on your PC. You are in control of that data and can delete it (see below).

## Deleting your data

- To remove one thing: change or clear it in the dashboard (remove a destination, log out of Twitch, delete a counter or a viewer value).
- To remove everything: unregister InstantClone in its OBS tab (this puts your old OBS stream settings back), close it, and delete the folder that holds `instantclone.exe` and the files listed above. With winget, `winget uninstall Soulhackzlol.InstantClone` removes the app but leaves your settings files in its package folder, so delete that folder too if you want them gone.
- To cut off Twitch access without opening InstantClone: https://www.twitch.tv/settings/connections.

## Children

InstantClone is a tool for streamers and is not directed at children under 13.

## Changes

This policy lives in the InstantClone repository, so every change is public in its history: https://github.com/Soulhackzlol/InstantClone/commits/main/PRIVACY.md

## Contact

Questions about this policy: open an issue at https://github.com/Soulhackzlol/InstantClone/issues. To report a security problem privately, see [SECURITY.md](SECURITY.md).
