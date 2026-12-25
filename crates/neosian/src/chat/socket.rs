//! The connection a session listens on: a WebSocket to the host's own
//! origin, over the same verified TLS as every other request.

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use tungstenite::client::{ClientRequestBuilder, client_with_config};
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::{Error, HandshakeError, Message, WebSocket};

type Stream = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

const CONNECT: Duration = Duration::from_secs(15);
/// How long one look at the connection waits before the caller's turn.
const LOOK: Duration = Duration::from_millis(500);
const FRAME: usize = 64 * 1024;

pub enum Heard {
    Text(String),
    Nothing,
    /// The host ended it: its code and reason.
    Closed(u16, String),
}

pub enum Refusal {
    /// The host answered the handshake with this status.
    Status(u16),
    /// No connection; it may work later.
    Unreachable,
}

pub struct Socket(WebSocket<Stream>);

/// The host's trust, as `remote::tls` builds it for every request.
fn trust() -> io::Result<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    match std::env::var_os("SSL_CERT_FILE").filter(|path| !path.is_empty()) {
        None => roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
        Some(path) => {
            for one in CertificateDer::pem_file_iter(path).map_err(io::Error::other)? {
                roots
                    .add(one.map_err(io::Error::other)?)
                    .map_err(io::Error::other)?;
            }
        }
    }
    Ok(rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth())
}

fn dial(host: &str, port: u16) -> io::Result<TcpStream> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

impl Socket {
    /// Listen on `endpoint`, the host's HTTPS chat address.
    pub fn open(endpoint: &str, token: &str) -> Result<Self, Refusal> {
        let gone = |_: io::Error| Refusal::Unreachable;
        let url = format!("{endpoint}/listen").replacen("https://", "wss://", 1);
        let uri: ureq::http::Uri = url.parse().map_err(|_| Refusal::Unreachable)?;
        let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
        let name = ServerName::try_from(host.to_owned()).map_err(|_| Refusal::Unreachable)?;
        let stream = dial(host, uri.port_u16().unwrap_or(443)).map_err(gone)?;
        stream.set_read_timeout(Some(CONNECT)).map_err(gone)?;
        stream.set_write_timeout(Some(CONNECT)).map_err(gone)?;
        let trust = Arc::new(trust().map_err(gone)?);
        let session =
            rustls::ClientConnection::new(trust, name).map_err(|_| Refusal::Unreachable)?;
        let request =
            ClientRequestBuilder::new(uri).with_header("Authorization", format!("Bearer {token}"));
        let config = WebSocketConfig::default()
            .max_message_size(Some(FRAME))
            .max_frame_size(Some(FRAME));
        let stream = rustls::StreamOwned::new(session, stream);
        match client_with_config(request, stream, Some(config)) {
            Ok((socket, _)) => {
                let tcp = &socket.get_ref().sock;
                tcp.set_read_timeout(Some(LOOK)).map_err(gone)?;
                Ok(Self(socket))
            }
            Err(HandshakeError::Failure(Error::Http(answer))) => {
                Err(Refusal::Status(answer.status().as_u16()))
            }
            Err(_) => Err(Refusal::Unreachable),
        }
    }

    pub fn say(&mut self, frame: &serde_json::Value) -> Result<(), Refusal> {
        self.0
            .send(Message::text(frame.to_string()))
            .map_err(|_| Refusal::Unreachable)
    }

    /// The next frame, or nothing after a short look.
    pub fn hear(&mut self) -> Result<Heard, Refusal> {
        match self.0.read() {
            Ok(Message::Text(text)) => Ok(Heard::Text(text.to_string())),
            Ok(Message::Close(frame)) => Ok(ended(frame)),
            Ok(_) => Ok(Heard::Nothing),
            Err(Error::Io(error))
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(Heard::Nothing)
            }
            Err(_) => Err(Refusal::Unreachable),
        }
    }

    pub fn close(mut self) {
        let _ = self.0.close(None);
        let _ = self.0.flush();
    }
}

fn ended(frame: Option<CloseFrame>) -> Heard {
    match frame {
        Some(frame) => Heard::Closed(frame.code.into(), frame.reason.to_string()),
        None => Heard::Closed(1000, String::new()),
    }
}
