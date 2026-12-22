use std::{
    io::{self, Read, Write},
    net::{
        IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs,
    },
    sync::OnceLock,
    thread,
    time::Duration,
};

use url::{Host, Url};

use crate::error::AppError;

static PROXY_PORT: OnceLock<Result<u16, String>> = OnceLock::new();

pub fn validate_url(raw: &str) -> Result<Url, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.starts_with('-') {
        return Err(AppError::InvalidUrl);
    }

    let url = Url::parse(trimmed).map_err(|_| AppError::InvalidUrl)?;
    match url.scheme() {
        "http" | "https" => {}
        _ => return Err(AppError::InvalidUrl),
    }

    if url.host().is_none() {
        return Err(AppError::InvalidUrl);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::InvalidUrl);
    }

    if url
        .host_str()
        .is_some_and(|host| host.ends_with('.'))
    {
        return Err(AppError::PrivateHost);
    }

    match url.host() {
        Some(Host::Ipv4(value)) => {
            if is_private(&IpAddr::V4(value)) {
                return Err(AppError::PrivateHost);
            }
        }
        Some(Host::Ipv6(value)) => {
            if is_private(&IpAddr::V6(value)) {
                return Err(AppError::PrivateHost);
            }
        }
        Some(Host::Domain(domain)) => {
            let host = domain.to_ascii_lowercase();
            if host.is_empty()
                || host == "localhost"
                || host.ends_with(".localhost")
                || host.ends_with(".local")
                || host.ends_with(".internal")
            {
                return Err(AppError::PrivateHost);
            }
        }
        None => return Err(AppError::InvalidUrl),
    }

    Ok(url)
}

/// Validate a link and resolve DNS, rejecting any private/special-use address.
/// yt-dlp is additionally pointed at the local filtering proxy so every
/// redirect is checked at connect time.
pub async fn validate_public_url(raw: &str) -> Result<Url, AppError> {
    let url = validate_url(raw)?;
    if let Some(Host::Domain(domain)) = url.host() {
        let port = url.port_or_known_default().unwrap_or(443);
        let addresses = tokio::net::lookup_host((domain, port))
            .await
            .map_err(|_| AppError::Probe("Could not resolve that host.".to_string()))?;
        let mut saw_any = false;
        for address in addresses {
            saw_any = true;
            if is_private(&address.ip()) {
                return Err(AppError::PrivateHost);
            }
        }
        if !saw_any {
            return Err(AppError::Probe("Could not resolve that host.".to_string()));
        }
    }
    Ok(url)
}

pub fn is_private(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(value) => is_private_v4(*value),
        IpAddr::V6(value) => {
            if let Some(mapped) = value.to_ipv4_mapped() {
                return is_private_v4(mapped);
            }
            let segments = value.segments();
            if value.is_loopback()
                || value.is_unspecified()
                || (segments[0] & 0xfe00) == 0xfc00
                || (segments[0] & 0xffc0) == 0xfe80
                || (segments[0] & 0xff00) == 0xff00
                || (segments[0] == 0x0100 && segments[1] == 0 && segments[2] == 0 && segments[3] == 0)
                || (segments[0] == 0x2001 && segments[1] == 0x0000)
                || (segments[0] == 0x2001 && segments[1] == 0x0db8)
                || (segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2] == 0x0001)
            {
                return true;
            }
            // IPv4-compatible IPv6 (::a.b.c.d), excluding :: and ::1.
            if segments[0..6].iter().all(|segment| *segment == 0) {
                let embedded = Ipv4Addr::new(
                    (segments[6] >> 8) as u8,
                    segments[6] as u8,
                    (segments[7] >> 8) as u8,
                    segments[7] as u8,
                );
                return is_private_v4(embedded);
            }
            if segments[0] == 0x2002 {
                let embedded = Ipv4Addr::new(
                    (segments[1] >> 8) as u8,
                    segments[1] as u8,
                    (segments[2] >> 8) as u8,
                    segments[2] as u8,
                );
                return is_private_v4(embedded);
            }
            // NAT64 embedded IPv4 (well-known prefix 64:ff9b::/96).
            if segments[0] == 0x0064
                && segments[1] == 0xff9b
                && segments[2..6].iter().all(|segment| *segment == 0)
            {
                let embedded = Ipv4Addr::new(
                    (segments[6] >> 8) as u8,
                    segments[6] as u8,
                    (segments[7] >> 8) as u8,
                    segments[7] as u8,
                );
                return is_private_v4(embedded);
            }
            false
        }
    }
}

fn is_private_v4(value: Ipv4Addr) -> bool {
    let octets = value.octets();
    value.is_loopback()
        || value.is_unspecified()
        || value.is_broadcast()
        || value.is_multicast()
        || octets[0] == 0
        || octets[0] >= 240
        || octets[0] == 10
        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 168)
        || (octets[0] == 169 && octets[1] == 254)
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
        || (octets[0] == 192 && octets[1] == 88 && octets[2] == 99)
}

/// Return the localhost proxy URL used for all yt-dlp traffic. The proxy
/// validates every CONNECT target and plain HTTP host at connect time, so
/// redirects and DNS rebinding cannot bypass the private-network filter.
pub fn proxy_url() -> Result<String, AppError> {
    let port = PROXY_PORT
        .get_or_init(|| start_proxy().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|message| AppError::Engine(format!("Local network guard unavailable: {message}")))?;
    Ok(format!("http://127.0.0.1:{port}"))
}

fn start_proxy() -> io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::Builder::new()
        .name("audioharbor-net-guard".to_string())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                thread::spawn(move || {
                    let _ = handle_client(stream);
                });
            }
        })?;
    Ok(port)
}

fn handle_client(mut client: TcpStream) -> io::Result<()> {
    let headers = read_headers(&mut client)?;
    let text = String::from_utf8_lossy(&headers);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let version = parts.next().unwrap_or("HTTP/1.1");

    if method.is_empty() || target.is_empty() {
        return write_proxy_error(&mut client, 400, "Bad Request");
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        let Some((host, port)) = parse_authority(target) else {
            return write_proxy_error(&mut client, 400, "Bad Request");
        };
        let Ok(addresses) = resolve_public_addrs(&host, port) else {
            return write_proxy_error(&mut client, 403, "Forbidden");
        };
        let Some(upstream) = connect_first(&addresses) else {
            return write_proxy_error(&mut client, 502, "Bad Gateway");
        };
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
        client.flush()?;
        tunnel(client, upstream)
    } else {
        let Ok(url) = validate_url(target) else {
            return write_proxy_error(&mut client, 403, "Forbidden");
        };
        if url.scheme() != "http" {
            return write_proxy_error(&mut client, 403, "Forbidden");
        }
        let Some(host) = url.host_str().map(str::to_string) else {
            return write_proxy_error(&mut client, 400, "Bad Request");
        };
        let port = url.port_or_known_default().unwrap_or(80);
        let Ok(addresses) = resolve_public_addrs(&host, port) else {
            return write_proxy_error(&mut client, 403, "Forbidden");
        };
        let Some(mut upstream) = connect_first(&addresses) else {
            return write_proxy_error(&mut client, 502, "Bad Gateway");
        };
        let mut origin = url.path().to_string();
        if origin.is_empty() {
            origin.push('/');
        }
        if let Some(query) = url.query() {
            origin.push('?');
            origin.push_str(query);
        }
        let remainder = headers
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|index| index + 4)
            .unwrap_or(headers.len());
        let mut request = format!("{method} {origin} {version}\r\n").into_bytes();
        request.extend_from_slice(&headers[remainder..]);
        upstream.write_all(&request)?;
        upstream.flush()?;
        tunnel(client, upstream)
    }
}

fn read_headers(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut buffer = Vec::with_capacity(1024);
    let mut byte = [0u8; 1];
    while buffer.len() < 16_384 {
        let read = stream.read(&mut byte)?;
        if read == 0 {
            break;
        }
        buffer.push(byte[0]);
        if buffer.ends_with(b"\r\n\r\n") {
            return Ok(buffer);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "incomplete proxy request headers",
    ))
}

fn parse_authority(authority: &str) -> Option<(String, u16)> {
    if authority.contains('@') || authority.is_empty() {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = tail
            .strip_prefix(':')
            .map(|value| value.parse::<u16>().ok())
            .unwrap_or(Some(443))?;
        return (!host.is_empty() && port > 0).then(|| (host.to_string(), port));
    }
    let (host, port) = authority.rsplit_once(':').unwrap_or((authority, "443"));
    let port = port.parse::<u16>().ok()?;
    (!host.is_empty() && port > 0 && !host.contains(':')).then(|| (host.to_string(), port))
}

fn resolve_public_addrs(host: &str, port: u16) -> Result<Vec<SocketAddr>, ()> {
    if host.is_empty() || host.ends_with('.') {
        return Err(());
    }
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return Err(());
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        if is_private(&ip) {
            return Err(());
        }
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|_| ())?
        .collect();
    if addresses.is_empty() || addresses.iter().any(|address| is_private(&address.ip())) {
        return Err(());
    }
    Ok(addresses)
}

fn connect_first(addresses: &[SocketAddr]) -> Option<TcpStream> {
    for address in addresses {
        if let Ok(stream) = TcpStream::connect_timeout(address, Duration::from_secs(5)) {
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(None);
            return Some(stream);
        }
    }
    None
}

fn tunnel(client: TcpStream, upstream: TcpStream) -> io::Result<()> {
    let mut client_read = client.try_clone()?;
    let mut client_write = client;
    let mut upstream_read = upstream.try_clone()?;
    let mut upstream_write = upstream;
    let upload = thread::spawn(move || {
        let _ = io::copy(&mut client_read, &mut upstream_write);
        let _ = upstream_write.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut upstream_read, &mut client_write);
    let _ = client_write.shutdown(Shutdown::Write);
    let _ = upload.join();
    Ok(())
}

fn write_proxy_error(stream: &mut TcpStream, status: u16, reason: &str) -> io::Result<()> {
    let body = format!("{status} {reason}");
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_http_schemes() {
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("ftp://example.com/a").is_err());
    }

    #[test]
    fn rejects_local_and_private_hosts_and_bypasses() {
        for url in [
            "http://localhost:8080/a",
            "http://localhost.:8080/a",
            "http://127.0.0.1/a",
            "http://10.0.0.4/a",
            "http://192.168.1.1/a",
            "http://172.16.0.1/a",
            "http://169.254.1.1/a",
            "http://[::1]/a",
            "http://printer.local/a",
            "http://printer.local./a",
            "http://[::ffff:127.0.0.1]/a",
            "http://[64:ff9b::7f00:1]/a",
            "http://[2002:7f00:1::]/a",
            "http://[ff02::1]/a",
            "http://[2001:db8::1]/a",
            "http://[::127.0.0.1]/a",
        ] {
            assert!(validate_url(url).is_err(), "should reject {url}");
        }
    }

    #[test]
    fn accepts_public_links() {
        assert!(validate_url("https://www.youtube.com/watch?v=abc123").is_ok());
        assert!(validate_url("https://soundcloud.com/artist/track").is_ok());
    }

    #[test]
    fn rejects_leading_dash_and_credentials() {
        assert!(validate_url("-https://example.com").is_err());
        assert!(validate_url("https://user:pass@example.com/a").is_err());
    }

    #[test]
    fn classifies_special_use_addresses() {
        for address in [
            "127.0.0.1",
            "10.1.2.3",
            "172.31.0.1",
            "192.168.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "::1",
            "::",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:a00:1::",
            "fc00::1",
            "fe80::1",
            "ff02::1",
            "2001:db8::1",
            "2001::1",
        ] {
            let ip: IpAddr = address.parse().unwrap();
            assert!(is_private(&ip), "should classify {address} as private");
        }
        for address in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            let ip: IpAddr = address.parse().unwrap();
            assert!(!is_private(&ip), "should classify {address} as public");
        }
    }

    #[test]
    fn parses_proxy_authorities() {
        assert_eq!(
            parse_authority("example.com:443"),
            Some(("example.com".to_string(), 443))
        );
        assert_eq!(
            parse_authority("[2606:4700::1111]:8443"),
            Some(("2606:4700::1111".to_string(), 8443))
        );
        assert_eq!(parse_authority("example.com"), Some(("example.com".to_string(), 443)));
        assert_eq!(parse_authority("user@example.com:443"), None);
        assert_eq!(parse_authority("example.com:0"), None);
    }

    #[test]
    fn proxy_rejects_private_connect_targets() {
        let proxy = proxy_url().unwrap();
        let address = proxy
            .strip_prefix("http://")
            .unwrap()
            .parse::<SocketAddr>()
            .unwrap();
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
            .write_all(b"CONNECT 127.0.0.1:80 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut response = Vec::new();
        let mut chunk = [0u8; 128];
        loop {
            let count = stream.read(&mut chunk).unwrap();
            if count == 0 {
                break;
            }
            response.extend_from_slice(&chunk[..count]);
            if response.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let text = String::from_utf8_lossy(&response);
        assert!(text.starts_with("HTTP/1.1 403"), "got {text}");
    }
    #[test]
    #[ignore = "requires internet access"]
    fn proxy_tunnels_a_public_connect() {
        let proxy = proxy_url().unwrap();
        let address = proxy
            .strip_prefix("http://")
            .unwrap()
            .parse::<SocketAddr>()
            .unwrap();
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
            .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
            .unwrap();
        let mut response = Vec::new();
        let mut chunk = [0u8; 128];
        loop {
            let count = stream.read(&mut chunk).unwrap();
            if count == 0 {
                break;
            }
            response.extend_from_slice(&chunk[..count]);
            if response.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let text = String::from_utf8_lossy(&response);
        assert!(text.starts_with("HTTP/1.1 200"), "got {text}");
    }

}
