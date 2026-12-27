//! The way to the host: straight, or through the HTTP proxy the environment
//! names, as `ureq` takes for every other request. An agent's sandbox may let
//! nothing out by another way.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ureq::http::Uri;
use ureq::{Proxy, ProxyProtocol};

/// A proxy's whole answer to CONNECT is a few lines.
const ANSWER: usize = 16 * 1024;

fn dial(host: &str, port: u16, limit: Duration) -> io::Result<TcpStream> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    let host = host.trim_matches(['[', ']']);
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, limit) {
            Ok(stream) => {
                stream.set_read_timeout(Some(limit))?;
                stream.set_write_timeout(Some(limit))?;
                return Ok(stream);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Ask the proxy for a tunnel to `place`, and read its answer to the end and
/// no further: the next byte is the host's.
fn tunnel(stream: &mut TcpStream, proxy: &Proxy, place: &str) -> io::Result<()> {
    let user = proxy.username().map(|name| {
        let word = format!("{name}:{}", proxy.password().unwrap_or_default());
        format!("Proxy-Authorization: Basic {}\r\n", STANDARD.encode(word))
    });
    let user = user.unwrap_or_default();
    let request = format!("CONNECT {place} HTTP/1.1\r\nHost: {place}\r\n{user}\r\n");
    stream.write_all(request.as_bytes())?;
    let (mut answer, mut byte) = (Vec::new(), [0]);
    while !answer.ends_with(b"\r\n\r\n") {
        if answer.len() == ANSWER {
            return Err(io::Error::other("the proxy's answer is too long"));
        }
        stream.read_exact(&mut byte)?;
        answer.push(byte[0]);
    }
    let answer = String::from_utf8_lossy(&answer);
    let status = answer.split_whitespace().nth(1).unwrap_or_default();
    if status.len() == 3 && status.starts_with('2') {
        return Ok(());
    }
    Err(io::Error::other("the proxy refused the connection"))
}

fn through(uri: &Uri, proxy: Option<&Proxy>, limit: Duration) -> io::Result<TcpStream> {
    let (host, port) = (uri.host().unwrap_or_default(), uri.port_u16());
    let port = port.unwrap_or(443);
    let proxy = proxy.filter(|one| one.protocol() == ProxyProtocol::Http && !one.is_no_proxy(uri));
    let Some(proxy) = proxy else {
        return dial(host, port, limit);
    };
    let mut stream = dial(proxy.host(), proxy.port(), limit)?;
    tunnel(&mut stream, proxy, &format!("{host}:{port}"))?;
    Ok(stream)
}

/// A connection to `uri`'s host, waiting at most `limit` for each step.
pub fn reach(uri: &Uri, limit: Duration) -> io::Result<TcpStream> {
    through(uri, Proxy::try_from_env().as_ref(), limit)
}

#[cfg(test)]
mod tests {
    use super::through;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;
    use ureq::Proxy;

    fn asked(answer: &'static str, user: &str) -> (std::io::Result<String>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let proxy = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut heard, mut piece) = (Vec::new(), [0; 512]);
            while !heard.ends_with(b"\r\n\r\n") {
                let count = stream.read(&mut piece).unwrap();
                heard.extend_from_slice(&piece[..count]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(heard).unwrap()
        });
        let named = Proxy::new(&format!("http://{user}{at}")).unwrap();
        let uri = "wss://chat.example/listen".parse().unwrap();
        let reached = through(&uri, Some(&named), Duration::from_secs(5)).map(|mut stream| {
            let mut rest = String::new();
            stream.read_to_string(&mut rest).unwrap();
            rest
        });
        (reached, proxy.join().unwrap())
    }

    #[test]
    fn a_tunnel_starts_where_the_proxys_answer_ends() {
        let (rest, asked_for) = asked("HTTP/1.1 200 OK\r\nVia: x\r\n\r\nthe host", "");
        assert_eq!(rest.unwrap(), "the host");
        assert_eq!(
            asked_for,
            "CONNECT chat.example:443 HTTP/1.1\r\nHost: chat.example:443\r\n\r\n"
        );
    }

    #[test]
    fn a_proxy_hears_its_user_and_may_refuse() {
        let (rest, asked_for) = asked("HTTP/1.1 403 Forbidden\r\n\r\n", "ada:pw@");
        assert!(rest.is_err());
        assert!(asked_for.contains("Proxy-Authorization: Basic YWRhOnB3\r\n"));
    }
}
