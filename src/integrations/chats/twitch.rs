//! Another channel's Twitch chat (an extra chat), read without logging in.
//!
//! Twitch lets anyone read chat as a `justinfan` guest; the streamer's own
//! chat keeps its logged-in connection in `twitch::irc`.

use super::{Sink, Stop};
use crate::integrations::twitch::irc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

const HOST: &str = "irc.chat.twitch.tv";
const PORT: u16 = 6697;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Twitch pings every five minutes or so.
const QUIET: Duration = Duration::from_secs(360);

pub(super) async fn read(sink: &Sink) -> Stop {
    match follow(sink).await {
        Ok(()) => Stop::Failed("Twitch closed the chat".to_string()),
        Err(why) => Stop::Failed(why),
    }
}

async fn follow(sink: &Sink) -> Result<(), String> {
    let lost = |e: std::io::Error| format!("lost Twitch chat: {e}");
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((HOST, PORT)))
        .await
        .map_err(|_| "Twitch chat didn't answer".to_string())?
        .map_err(lost)?;
    let connector = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let connector = tokio_native_tls::TlsConnector::from(connector);
    let tls = tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(HOST, tcp))
        .await
        .map_err(|_| "Twitch chat didn't finish connecting".to_string())?
        .map_err(|e| format!("couldn't reach Twitch chat securely: {e}"))?;
    let (reader, mut writer) = tokio::io::split(tls);
    let mut lines = BufReader::new(reader).lines();
    let mut guest = [0u8; 2];
    crate::crypto::os_random(&mut guest);
    let hello = format!(
        "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nNICK justinfan{}\r\nJOIN #{}\r\n",
        10_000 + u16::from_le_bytes(guest) % 50_000,
        sink.channel
    );
    writer.write_all(hello.as_bytes()).await.map_err(lost)?;
    loop {
        let line = tokio::time::timeout(QUIET, lines.next_line())
            .await
            .map_err(|_| "Twitch chat went quiet".to_string())?
            .map_err(lost)?
            .ok_or("Twitch closed the chat")?;
        let msg = irc::parse_line(&line);
        match msg.command {
            "PING" => {
                let pong = format!("PONG :{}\r\n", msg.trailing);
                writer.write_all(pong.as_bytes()).await.map_err(lost)?;
            }
            "JOIN" => sink.reading(),
            "RECONNECT" => return Ok(()),
            "PRIVMSG" => {
                if let Some(chat) = irc::chat_message(&msg) {
                    sink.heard(chat);
                }
            }
            _ => {}
        }
    }
}
