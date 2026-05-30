//! Anonymous Twitch IRC ingest task.
//!
//! Connects over TLS WebSocket as an anonymous (`justinfan`) user, joins the
//! channel, and forwards parsed chat + connection state to the render loop.
//! Reconnection and re-join are handled internally by `twitch-irc`.

use tokio::sync::mpsc::UnboundedSender;
use twitch_irc::login::StaticLoginCredentials;
use twitch_irc::message::ServerMessage;
use twitch_irc::transport::websocket::SecureWSTransport;
use twitch_irc::{ClientConfig, TwitchIRCClient};

use crate::event::{AppEvent, ConnState};
use crate::message::{sanitize, ChatMessage};

/// Spawn the ingest task. `tx` is the shared event channel; if the render loop
/// drops the receiver, the task stops on the next send error.
pub fn spawn(channel: String, me: Option<String>, tx: UnboundedSender<AppEvent>) {
    tokio::spawn(async move {
        // `ClientConfig::default()` logs in anonymously (justinfan); read-only,
        // no OAuth. The transport is TLS WebSocket via the rustls feature.
        let config = ClientConfig::default();
        let (mut incoming, client) =
            TwitchIRCClient::<SecureWSTransport, StaticLoginCredentials>::new(config);

        if let Err(e) = client.join(channel.clone()) {
            let _ = tx.send(AppEvent::Notice(format!("join failed: {e}")));
            return;
        }
        let _ = tx.send(AppEvent::Conn(ConnState::Connecting));

        let me = me.as_deref();
        // twitch-irc exposes no explicit "connected" event; the first received
        // message means the connection is live.
        let mut announced = false;

        while let Some(message) = incoming.recv().await {
            if !announced {
                let _ = tx.send(AppEvent::Conn(ConnState::Connected));
                announced = true;
            }
            // A RECONNECT means the server is about to drop the connection; the
            // next received message re-confirms "connected", so reset the latch.
            // This is the one stateful concern, kept out of the pure `classify`.
            if matches!(message, ServerMessage::Reconnect(_)) {
                announced = false;
            }
            if let Some(event) = classify(message, &channel, me)
                && tx.send(event).is_err()
            {
                return; // render loop dropped the receiver: stop ingesting
            }
        }

        let _ = tx.send(AppEvent::Conn(ConnState::Disconnected));
    });
}

/// Map one server message to an app event, or `None` for messages we ignore.
///
/// Split out from the ingest loop so the routing rules (channel filter, NOTICE
/// sanitization, which variants are surfaced) are unit-testable without a live
/// connection. Pure and synchronous: the only stateful concern, the "connected"
/// latch, stays in the loop.
fn classify(message: ServerMessage, channel: &str, me: Option<&str>) -> Option<AppEvent> {
    match message {
        ServerMessage::Privmsg(msg) if msg.channel_login == channel => {
            Some(AppEvent::Chat(Box::new(ChatMessage::from_privmsg(msg, me))))
        }
        ServerMessage::Reconnect(_) => Some(AppEvent::Conn(ConnState::Reconnecting)),
        ServerMessage::Notice(n) => {
            // Server-origin text rendered to the terminal: strip control chars at
            // the ingest boundary like all network input (W2).
            Some(AppEvent::Notice(sanitize(&n.message_text)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::classify;
    use crate::event::{AppEvent, ConnState};
    use twitch_irc::message::{IRCMessage, ServerMessage};

    fn server_msg(raw: &str) -> ServerMessage {
        ServerMessage::try_from(IRCMessage::parse(raw).unwrap()).unwrap()
    }

    // Canonical PRIVMSG line from the twitch-irc test suite, parameterized by
    // channel and message text. Every tag required by `PrivmsgMessage::try_from`
    // (room-id, user-id, display-name, color, emotes, tmi-sent-ts, id, badges)
    // is present, so parsing succeeds. `\`-newline joins it into one IRC line.
    fn privmsg(channel: &str, text: &str) -> String {
        format!(
            "@badge-info=;badges=;color=#0000FF;display-name=JuN1oRRRR;emotes=;\
             flags=;id=e9d998c3-36f1-430f-89ec-6b887c28af36;mod=0;room-id=11148817;\
             subscriber=0;tmi-sent-ts=1594545155039;turbo=0;user-id=29803735;\
             user-type= :jun1orrrr!jun1orrrr@jun1orrrr.tmi.twitch.tv \
             PRIVMSG #{channel} :{text}"
        )
    }

    #[test]
    fn privmsg_on_joined_channel_becomes_chat() {
        let m = server_msg(&privmsg("pajlada", "dank cam"));
        assert!(matches!(
            classify(m, "pajlada", None),
            Some(AppEvent::Chat(_))
        ));
    }

    #[test]
    fn privmsg_on_other_channel_is_ignored() {
        let m = server_msg(&privmsg("someoneelse", "hi"));
        assert!(classify(m, "pajlada", None).is_none());
    }

    #[test]
    fn notice_is_surfaced_as_a_sanitized_notice() {
        let m = server_msg("@msg-id=msg_banned :tmi.twitch.tv NOTICE #forsen :banned");
        match classify(m, "pajlada", None) {
            Some(AppEvent::Notice(s)) => assert_eq!(s, "banned"),
            other => panic!("expected Notice, got {other:?}"),
        }
    }

    #[test]
    fn unhandled_commands_are_ignored() {
        let m = server_msg(":tmi.twitch.tv PING");
        assert!(classify(m, "pajlada", None).is_none());
    }

    #[test]
    fn reconnect_maps_to_reconnecting() {
        let m = server_msg(":tmi.twitch.tv RECONNECT");
        assert!(matches!(
            classify(m, "pajlada", None),
            Some(AppEvent::Conn(ConnState::Reconnecting))
        ));
    }
}
