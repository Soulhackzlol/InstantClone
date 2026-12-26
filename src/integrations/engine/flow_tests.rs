//! The engine as the app runs it, minus the network: chat lines, OBS news
//! and platform events go in, and what is checked is which integrations
//! ran. The helpers each rule is made of have their own tests next door;
//! these catch a rule that is right but never asked, or asked wrongly.

use super::super::chats::config::{Policy, Who};
use super::super::chats::Heard;
use super::super::store::TwitchAccount;
use super::*;
use crate::test_support::TestDir;

struct Rig {
    engine: Engine,
    _news: (mpsc::Receiver<Input>, mpsc::Receiver<obsws::Command>),
    /// Apart from `dir`: a run still ending keeps its ring open.
    _ring: TestDir,
    dir: TestDir,
}

/// One integration per trigger, each pinning a line when it runs. `extra`
/// is JSON added to the integration (`"cooldown_ms":60000,`).
fn integration(id: &str, extra: &str, trigger: &str) -> Integration {
    let text = format!(
        r#"{{"id":"{id}","name":"{id}",{extra}"handlers":[{{"trigger":{trigger},
        "steps":[{{"type":"pin","params":{{"text":"{{user}} said {{args}}"}}}}]}}]}}"#
    );
    Integration::from_json(&json::parse(&text).expect("test JSON")).expect("an integration")
}

fn command(id: &str, options: &str) -> Integration {
    let trigger = format!(r#"{{"type":"chat_command","command":"!{id}"{options}}}"#);
    integration(id, "", &trigger)
}

fn said(login: &str, text: &str) -> ChatMessage {
    ChatMessage {
        user_login: login.to_string(),
        display_name: login.to_string(),
        text: text.to_string(),
        ..ChatMessage::default()
    }
}

fn heard(platform: &'static str, policy: Option<Policy>, msg: ChatMessage) -> Heard {
    Heard {
        platform,
        channel: "luna".to_string(),
        policy: policy.map(Arc::new),
        news: ChatNews::Said(msg),
    }
}

fn destination(kind: EventKind) -> Event {
    Event::new(kind)
        .with("destination", "Kick")
        .with("platform", "kick")
}

impl Rig {
    fn new(integrations: Vec<Integration>) -> Rig {
        Rig::in_dir(TestDir::new("ic-engine-flow"), integrations)
    }

    fn in_dir(dir: TestDir, integrations: Vec<Integration>) -> Rig {
        let ring_dir = TestDir::new("ic-engine-ring");
        let ring = crate::buffer::DiskRing::create(&ring_dir.join("ring.buf"), 1 << 20).unwrap();
        let ctrl = Arc::new(Controller::new(Arc::new(ring), 0));
        let store = Arc::new(Store::open(dir.path()));
        let (chat, _) = mpsc::channel(1);
        let (events, _) = mpsc::channel(1);
        let twitch = Twitch::new(store.clone(), (chat, events), Box::new(|_| {}), "");
        let (tx, inputs) = mpsc::channel(QUEUE);
        let (obs_tx, obs) = mpsc::channel(1);
        let handle = Arc::new(Handle::new(tx, Arc::new(twitch), store.clone(), obs_tx));
        let host = Arc::new(RealHost::new(ctrl.clone(), &handle));
        let mut engine = Engine::new(handle, host, store, ctrl, watch::channel(false).0);
        let mut settings = Settings::defaults();
        settings.integrations = integrations;
        engine.apply_settings(&settings);
        Rig {
            engine,
            _news: (inputs, obs),
            _ring: ring_dir,
            dir,
        }
    }

    /// The same data folder after InstantClone restarts.
    fn restarted(self) -> Rig {
        self.engine.store.save().expect("saved");
        let integrations = self.engine.integrations.iter();
        let integrations = integrations.map(|i| (**i).clone()).collect();
        Rig::in_dir(self.dir, integrations)
    }

    fn say(&mut self, login: &str, text: &str) {
        self.engine.chat(said(login, text));
    }

    fn stream_starts(&mut self) {
        self.engine.event(Event::new(EventKind::ObsConnected));
    }

    /// How many times `id` ran. Counted as a run starts, so nothing has to
    /// be waited for to say that one didn't.
    fn runs(&self, id: &str) -> u64 {
        self.engine.store.uses.lock().get(id).copied().unwrap_or(0)
    }

    /// The first `count` finished runs, as `(integration, status)`.
    async fn finished(&self, count: usize) -> Vec<(String, &'static str)> {
        for _ in 0..500 {
            if self.engine.handle.activity.lock().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let activity = self.engine.handle.activity.lock();
        let of = |r: &Record| (r.integration_id.clone(), r.status);
        activity.iter().map(of).collect()
    }
}

#[tokio::test]
async fn a_command_runs_with_what_the_viewer_typed() {
    let mut rig = Rig::new(vec![command("so", r#","aliases":["!shoutout"]"#)]);
    rig.say("ana", "hey, try !so nat");
    assert_eq!(rig.runs("so"), 0, "a command comes first");

    rig.say("ana", "  !SO nat now ");

    assert_eq!(rig.finished(1).await, [("so".to_string(), "ok")]);
    let pins = rig.engine.handle.pins.to_json();
    assert_eq!(
        pins.as_array().unwrap()[0].str_or("text", ""),
        "ana said nat now"
    );
    rig.say("ana", "!shoutout nat");
    assert_eq!(rig.runs("so"), 2, "by its other name too");
}

#[tokio::test]
async fn a_command_only_answers_the_roles_it_is_for() {
    let mut rig = Rig::new(vec![command("ban", r#","roles":{"mods":true}"#)]);
    let vip = ChatMessage {
        is_vip: true,
        is_sub: true,
        ..said("vip", "!ban")
    };
    let moderator = ChatMessage {
        is_mod: true,
        ..said("mod", "!ban")
    };
    let streamer = ChatMessage {
        is_broadcaster: true,
        ..said("me", "!ban")
    };
    for (msg, runs) in [
        (said("ana", "!ban"), 0),
        (vip, 0),
        (moderator, 1),
        (streamer, 2),
    ] {
        let who = msg.user_login.clone();
        rig.engine.chat(msg);
        assert_eq!(rig.runs("ban"), runs, "after {who}");
    }
}

#[tokio::test]
async fn what_is_switched_off_never_runs() {
    let mut off = command("a", "");
    off.enabled = false;
    let mut handler_off = command("b", "");
    handler_off.handlers[0].enabled = false;
    let mut rig = Rig::new(vec![off, handler_off]);
    rig.say("ana", "!a");
    rig.say("ana", "!b");
    assert_eq!((rig.runs("a"), rig.runs("b")), (0, 0));
}

/// Twitch's `ana` and Kick's `ana` are two people: one's wait is not the
/// other's.
#[tokio::test]
async fn a_viewers_wait_is_their_own_on_each_platform() {
    let mut rig = Rig::new(vec![command("daily", r#","user_cooldown_ms":3600000"#)]);
    rig.say("ana", "!daily");
    rig.say("ana", "!daily");
    assert_eq!(rig.runs("daily"), 1, "still waiting");
    rig.say("bo", "!daily");
    assert_eq!(rig.runs("daily"), 2, "somebody else");
    rig.engine.heard(heard("kick", None, said("ana", "!daily")));
    assert_eq!(rig.runs("daily"), 3, "another ana, on Kick");

    let mut rig = rig.restarted();
    rig.say("ana", "!daily");
    assert_eq!(rig.runs("daily"), 3, "a restart doesn't end the wait");
    rig.say("cy", "!daily");
    assert_eq!(rig.runs("daily"), 4);
}

#[tokio::test]
async fn our_own_bot_and_a_partners_chat_set_nothing_off() {
    let mut rig = Rig::new(vec![command("so", "")]);
    rig.engine.store.accounts.lock().bot = Some(TwitchAccount {
        login: "NatBot".to_string(),
        ..TwitchAccount::default()
    });
    rig.say("natbot", "!so ana");
    let partner = ChatMessage {
        from_shared_chat: true,
        ..said("ana", "!so")
    };
    rig.engine.chat(partner.clone());
    rig.engine.heard(heard("twitch", None, partner.clone()));
    assert_eq!(rig.runs("so"), 0, "in neither of the streamer's channels");

    rig.engine.shared_chat = true;
    rig.engine.chat(partner.clone());
    assert_eq!(rig.runs("so"), 1, "once the streamer says partners count");
    rig.engine.heard(heard("twitch", None, partner));
    assert_eq!(rig.runs("so"), 2, "in the second channel too");
}

/// Someone else's chat, followed on the side: only what the streamer
/// allowed there runs, and only as commands.
#[tokio::test]
async fn an_extra_chat_runs_only_what_it_is_allowed_to() {
    let any = r#"{"type":"chat_message","pattern":"!so","mode":"contains"}"#;
    let mut rig = Rig::new(vec![
        command("so", ""),
        command("clip", ""),
        command("mine", r#","roles":{}"#),
        integration("any", "", any),
    ]);
    let mods_may_so = || {
        Some(Policy {
            who: Who::Mods,
            people: Vec::new(),
            commands: vec!["!so".to_string()],
        })
    };
    let their_owner = |text: &str| ChatMessage {
        is_broadcaster: true,
        ..said("luna", text)
    };
    rig.engine
        .heard(heard("twitch", mods_may_so(), said("ana", "!so")));
    assert_eq!(rig.runs("so"), 0, "a viewer there");
    for text in ["!so", "!clip", "!mine"] {
        rig.engine
            .heard(heard("twitch", mods_may_so(), their_owner(text)));
    }
    let ran = ["so", "clip", "mine", "any"].map(|id| rig.runs(id));
    assert_eq!(
        ran,
        [1, 0, 0, 0],
        "their owner is a mod here, not the streamer"
    );
}

/// The streamer's other Twitch channel is a chat of its own: a trigger can
/// be for one of them, or for all of Twitch.
#[tokio::test]
async fn a_trigger_can_be_for_one_of_the_streamers_channels() {
    let within = |id: &str, chats: &str| command(id, &format!(r#","platforms":[{chats}]"#));
    let mut rig = Rig::new(vec![
        within("every", ""),
        within("twitch", r#""twitch""#),
        within("mine", r#""twitch:""#),
        within("second", r#""twitch:luna""#),
        within("kick", r#""kick","twitch:else""#),
    ]);
    let ids = ["every", "twitch", "mine", "second", "kick"];
    let ran = |rig: &Rig| ids.map(|id| rig.runs(id));
    for id in ids {
        rig.say("ana", &format!("!{id}"));
    }
    assert_eq!(ran(&rig), [1, 1, 1, 0, 0]);
    for id in ids {
        rig.engine
            .heard(heard("twitch", None, said("ana", &format!("!{id}"))));
    }
    assert_eq!(ran(&rig), [2, 2, 1, 1, 0]);

    let lines = rig.engine.handle.chat_log.to_json_after(0, 10);
    let channel = |at: usize| lines.as_array().unwrap()[at].str_or("channel", "");
    assert_eq!((channel(0), channel(5)), ("", "luna"));
}

/// Kick, YouTube and TikTok tell what happens in their chat: it runs what
/// waits for it, with or without words in it, and only for your own chat.
#[tokio::test]
async fn what_happens_in_the_other_chats_runs_integrations() {
    let on = |event: &str, filters: &str| {
        format!(r#"{{"type":"event","event":"{event}","filters":{{{filters}}}}}"#)
    };
    let mut rig = Rig::new(vec![
        integration("gift", "", &on("chats_gift", r#""min_count":"3""#)),
        integration("tiktok", "", &on("chats_gift", r#""platform":"tiktok""#)),
        integration("paid", "", &on("chats_paid", "")),
    ]);
    let with = |kind: &'static str, count: u64, text: &str| ChatMessage {
        event: Some(ChatEvent {
            kind,
            count,
            ..ChatEvent::default()
        }),
        ..said("nat", text)
    };
    let happened = |platform, policy, msg| Heard {
        news: ChatNews::Happened(msg),
        ..heard(platform, policy, said("", ""))
    };
    rig.engine
        .heard(happened("kick", None, with("gift", 2, "")));
    assert_eq!(rig.runs("gift"), 0, "fewer than it asks for");
    rig.engine
        .heard(happened("kick", None, with("gift", 5, "")));
    let theirs = Policy {
        who: Who::Everyone,
        people: Vec::new(),
        commands: Vec::new(),
    };
    rig.engine
        .heard(happened("kick", Some(theirs), with("gift", 5, "")));
    // A Super Chat with words is a message too.
    rig.engine
        .heard(heard("youtube", None, with("paid", 0, "love it")));
    let ran = ["gift", "tiktok", "paid"].map(|id| rig.runs(id));
    assert_eq!(ran, [1, 0, 1]);
}

#[tokio::test]
async fn a_cooldown_and_quiet_hours_hold_back_every_viewer() {
    let trigger = |id: &str| format!(r#"{{"type":"chat_command","command":"!{id}"}}"#);
    let mut asleep = integration("asleep", "", &trigger("asleep"));
    asleep.quiet = Some(model::QuietHours {
        from: 0,
        to: 24 * 60,
    });
    let once = integration("once", r#""cooldown_ms":60000,"#, &trigger("once"));
    let mut rig = Rig::new(vec![asleep, once]);
    for login in ["ana", "bo"] {
        rig.say(login, "!asleep");
        rig.say(login, "!once");
    }
    assert_eq!((rig.runs("asleep"), rig.runs("once")), (0, 1));
}

/// One message per outage and one per return, however often the engine
/// looks: a platform that is down for ten minutes is not ten alerts.
#[tokio::test]
async fn a_destination_alert_fires_once_per_outage() {
    let on = |event: &str, wait: &str| {
        format!(r#"{{"type":"event","event":"{event}","filters":{{"{wait}":"1e-12"}}}}"#)
    };
    let mut rig = Rig::new(vec![
        integration("down", "", &on("destination_still_down", "after_s")),
        integration("steady", "", &on("destination_steady", "for_min")),
    ]);
    let look_twice = |rig: &mut Rig| {
        rig.engine.watch_destinations();
        rig.engine.watch_destinations();
        (rig.runs("down"), rig.runs("steady"))
    };
    rig.stream_starts();
    rig.engine.event(destination(EventKind::DestinationLive));
    assert_eq!(look_twice(&mut rig), (0, 0), "it never dropped");
    for outage in 1..=2 {
        rig.engine.event(destination(EventKind::DestinationDropped));
        assert_eq!(look_twice(&mut rig), (outage, outage - 1), "down");
        rig.engine.event(destination(EventKind::DestinationLive));
        assert_eq!(look_twice(&mut rig), (outage, outage), "back");
    }
}

/// OBS already sits on a scene when it connects, and a connection that
/// blinks comes back to the same one: neither is a switch.
#[tokio::test]
async fn only_a_real_scene_switch_counts() {
    let trigger = r#"{"type":"scene","scene":"BRB","settle_ms":0}"#;
    let mut rig = Rig::new(vec![integration("brb", "", trigger)]);
    let obs = |rig: &mut Rig, news: ObsNews| {
        rig.engine.scene(news);
        rig.engine.settle_scenes();
        rig.runs("brb")
    };
    let brb = || "BRB".to_string();
    assert_eq!(
        obs(&mut rig, ObsNews::Current(brb())),
        0,
        "was there already"
    );
    assert_eq!(obs(&mut rig, ObsNews::Switched("Game".into())), 0);
    assert_eq!(obs(&mut rig, ObsNews::Switched(brb())), 1);
    assert_eq!(
        obs(&mut rig, ObsNews::Current(String::new())),
        1,
        "OBS gone"
    );
    assert_eq!(obs(&mut rig, ObsNews::Current(brb())), 1, "and back");
}

#[tokio::test]
async fn a_button_that_needs_a_stream_waits_for_one() {
    let key = |only_live: bool| {
        format!(r#"{{"type":"shortcut","hotkey":"Ctrl+Alt+K","only_live":{only_live}}}"#)
    };
    let mut rig = Rig::new(vec![
        integration("always", "", &key(false)),
        integration("live", "", &key(true)),
    ]);
    rig.engine.shortcut(Shortcut::Hotkey, "Ctrl+Alt+J");
    rig.engine.shortcut(Shortcut::Midi, "Ctrl+Alt+K");
    assert_eq!(rig.runs("always"), 0, "another key, or a pad");
    rig.engine.shortcut(Shortcut::Hotkey, "Ctrl+Alt+K");
    assert_eq!((rig.runs("always"), rig.runs("live")), (1, 0));
}

/// Two integrations pressed too soon, over and over: one line each in the
/// log, and the failing count the card warns with stays as it was.
#[tokio::test]
async fn presses_turned_away_neither_fill_the_log_nor_hide_a_failure() {
    let key = |id: &str| {
        let trigger = r#"{"type":"shortcut","hotkey":"F9"}"#;
        integration(id, r#""cooldown_ms":60000,"#, trigger)
    };
    let mut broken = key("broken");
    broken.handlers[0].steps[0]
        .params
        .insert("for".to_string(), "soon".to_string());
    let mut rig = Rig::new(vec![broken, key("fine")]);
    rig.engine.shortcut(Shortcut::Hotkey, "F9");
    rig.finished(2).await;

    for _ in 0..5 {
        rig.engine.shortcut(Shortcut::Hotkey, "F9");
    }

    let log = rig.finished(4).await;
    let count = |id: &str, status| log.iter().filter(|r| r.0 == id && r.1 == status).count();
    assert_eq!(count("broken", "cooldown"), 1);
    assert_eq!(count("fine", "cooldown"), 1);
    assert_eq!(log.len(), 4, "{log:?}");
    let stats = rig.engine.handle.stats_json();
    let failing = |id: &str| stats.get(id).map(|s| s.u64_or("failing", 9));
    assert_eq!((failing("broken"), failing("fine")), (Some(1), Some(0)));
}

/// A "Write to a file" step makes the folder, then adds a line or starts
/// the file over, as asked.
#[tokio::test]
async fn a_file_step_adds_a_line_or_starts_over() {
    use super::super::host::Host;
    let rig = Rig::new(Vec::new());
    let path = rig.dir.join("notes").join("clips.txt");
    let write = |text: &str, add: bool| {
        let host = &rig.engine.host;
        host.file(path.to_str().unwrap(), text, add).unwrap();
        std::fs::read_to_string(&path).unwrap()
    };
    assert_eq!(write("one", true), "one\n");
    assert_eq!(write("two", true), "one\ntwo\n");
    assert_eq!(write("three", false), "three");
}
