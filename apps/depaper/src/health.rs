//! The health check of the container: a request to the running server.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::time::Duration;

use anyhow::{Context, bail};
use depaper_config::Listen;

/// The image gives the check ten seconds.
const LIMIT: Duration = Duration::from_secs(8);

/// Asks the server on the configured port, and fails if it does not work.
pub fn check(listen: Listen) -> anyhow::Result<()> {
    let address = match listen.address {
        // It means all addresses of the container.
        address if address.is_unspecified() => IpAddr::from(Ipv4Addr::LOCALHOST),
        address => address,
    };
    let server = (address, listen.port).into();
    let mut stream = TcpStream::connect_timeout(&server, LIMIT)
        .with_context(|| format!("no server listens on {server}"))?;
    stream.set_read_timeout(Some(LIMIT))?;
    stream.set_write_timeout(Some(LIMIT))?;
    // `localhost` is an allowed name in every configuration.
    let request = "GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    stream.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    let answer_problem = || format!("{server} does not answer");
    stream
        .take(10_000)
        .read_to_end(&mut answer)
        .with_context(answer_problem)?;
    if !answer.starts_with(b"HTTP/1.1 200 ") {
        let line = answer.split(|&byte| byte == b'\r').next();
        let line = String::from_utf8_lossy(line.unwrap_or_default());
        bail!("the server is not healthy: {line:?}");
    }
    Ok(())
}
