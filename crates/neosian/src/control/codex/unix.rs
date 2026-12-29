//! The way to Codex's server: a WebSocket over a socket file that only this user
//! can reach.

use std::io;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use tungstenite::client::client_with_config;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

use crate::control::rpc::Wire;

/// How long the server may take to answer the first word, or to take one.
const PATIENCE: Duration = Duration::from_secs(10);

pub struct Unix(WebSocket<UnixStream>);

impl Unix {
    pub fn join(stream: UnixStream) -> io::Result<Self> {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        // It is Codex on this computer, and a long session is told in one message.
        let config = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let joined = client_with_config("ws://localhost/", stream, Some(config));
        let (socket, _) = joined.map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Self(socket))
    }
}

impl Wire for Unix {
    fn send(&mut self, message: &str) -> io::Result<()> {
        self.0
            .send(Message::text(message))
            .map_err(io::Error::other)
    }

    fn next(&mut self, longest: Duration) -> io::Result<Option<String>> {
        self.0.get_ref().set_read_timeout(Some(longest))?;
        match self.0.read() {
            Ok(Message::Text(text)) => Ok(Some(text.to_string())),
            Ok(Message::Close(_)) => Err(io::ErrorKind::ConnectionAborted.into()),
            Ok(_) => Ok(None),
            Err(Error::Io(error))
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }
}
