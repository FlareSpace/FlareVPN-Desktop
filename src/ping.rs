use std::net::{TcpStream, ToSocketAddrs};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::{future::Either, StreamExt as _};

use crate::http::ReqwestClient;
use crate::model::Profile;
use crate::settings::AppSettings;
use crate::tunnel::{Event, Tunnel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PingOutcome {
    Latency(u64),
    Timeout,
    NoAddress,
    Failed,
}

pub fn tcp_ping(host: &str, port: u16, timeout: Duration) -> PingOutcome {
    if host.trim().is_empty() || port == 0 {
        return PingOutcome::NoAddress;
    }

    let Ok(addresses) = (host, port).to_socket_addrs() else {
        return PingOutcome::Failed;
    };

    let deadline = Instant::now() + timeout;
    let mut attempted = false;

    for address in addresses {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }

        attempted = true;
        let started = Instant::now();
        match TcpStream::connect_timeout(&address, remaining) {
            Ok(_) => {
                let latency = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
                return PingOutcome::Latency(latency);
            }
            Err(_) => continue,
        }
    }

    if !attempted || Instant::now() >= deadline {
        PingOutcome::Timeout
    } else {
        PingOutcome::Failed
    }
}

/// ICMP echo via the system `ping` binary. `timeout` is rounded to whole
/// seconds because every `ping` implementation takes `-W`/`-w` in seconds or
/// milliseconds with one-second granularity.
pub fn icmp_ping(host: &str, timeout: Duration) -> PingOutcome {
    if host.trim().is_empty() {
        return PingOutcome::NoAddress;
    }

    let seconds = (timeout.as_secs_f32().ceil() as u64).max(1);

    let mut command = Command::new("ping");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    command.env("LC_ALL", "C");
    let host = host.trim();
    if host.starts_with('-') || host.starts_with('/') {
        return PingOutcome::NoAddress;
    }

    if cfg!(target_os = "windows") {
        command
            .args(["-n", "1", "-w"])
            .arg((seconds * 1000).to_string());
    } else if cfg!(target_os = "macos") {
        command
            .args(["-c", "1", "-W"])
            .arg((seconds * 1000).to_string());
    } else {
        command.args(["-c", "1", "-W"]).arg(seconds.to_string());
    }
    command.arg(host);

    let Ok(output) = command.output() else {
        return PingOutcome::Failed;
    };

    if !output.status.success() && output.stdout.is_empty() {
        // Unreachable host: ping exits non-zero after the attempts.
        return PingOutcome::Timeout;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    match parse_ping_latency(&stdout) {
        Some(latency) => PingOutcome::Latency(latency),
        None => PingOutcome::Failed,
    }
}

/// Extraction of the first `time=xx.x ms` value from `ping` output. Handles both
/// the Linux (`time=23.4 ms`) and Windows (`time=23ms`) spellings.
fn parse_ping_latency(output: &str) -> Option<u64> {
    for token in output.split_whitespace() {
        let Some(rest) = token
            .strip_prefix("time=")
            .or_else(|| token.strip_prefix("time<"))
        else {
            continue;
        };

        let digits: String = rest
            .chars()
            .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
            .collect();
        return digits.parse::<f64>().ok().map(|ms| ms.round() as u64);
    }

    output.lines().find_map(|line| {
        let (reply, _) = line.split_once("TTL=")?;
        let time = reply.split_whitespace().last()?.rsplit(['=', '<']).next()?;
        let digits = time.get(..time.bytes().take_while(u8::is_ascii_digit).count())?;
        digits.parse().ok()
    })
}

pub async fn proxy_ping(
    profile: &Profile,
    settings: &AppSettings,
    url: &str,
    timeout: Duration,
    executor: gpui::BackgroundExecutor,
) -> PingOutcome {
    let started = Instant::now();
    let (probe, mut events, port) = match Tunnel::start_probe(profile.clone(), settings.clone()) {
        Ok(session) => session,
        Err(error) => {
            crate::diagnostics::log_warn(
                "ping",
                &format!("probe start failed for '{}': {error:#}", profile.name),
            );
            return PingOutcome::Failed;
        }
    };
    let outcome = match futures::future::select(events.next(), executor.timer(timeout)).await {
        Either::Left((Some(Event::Started(_)), _)) => match ReqwestClient::through_socks(port) {
            Ok(client) => {
                let remaining = timeout.saturating_sub(started.elapsed());
                http_ping(Arc::new(client), executor.clone(), url, remaining).await
            }
            Err(error) => {
                crate::diagnostics::log_warn(
                    "ping",
                    &format!("socks client failed for '{}': {error}", profile.name),
                );
                PingOutcome::Failed
            }
        },
        Either::Left((Some(Event::Exited(Some(error))), _)) => {
            crate::diagnostics::log_warn(
                "ping",
                &format!("probe exited for '{}': {error}", profile.name),
            );
            PingOutcome::Failed
        }
        Either::Left(_) => PingOutcome::Failed,
        Either::Right(_) => PingOutcome::Timeout,
    };
    probe.stop();
    executor.spawn(async move { drop(probe) }).detach();
    outcome
}

async fn http_ping(
    client: Arc<dyn gpui::http_client::HttpClient>,
    executor: gpui::BackgroundExecutor,
    url: &str,
    timeout: Duration,
) -> PingOutcome {
    use gpui::http_client::{AsyncBody, HttpRequestExt as _, RedirectPolicy};

    let request = gpui::http_client::Request::builder()
        .method("GET")
        .uri(url)
        .header("User-Agent", crate::model::USER_AGENT.to_string())
        .follow_redirects(RedirectPolicy::FollowAll)
        .body(AsyncBody::empty());

    let Ok(request) = request else {
        return PingOutcome::Failed;
    };

    let started = Instant::now();
    let result = futures::future::select(
        Box::pin(async move {
            let response = client
                .send(request)
                .await
                .map_err(|_| PingOutcome::Failed)?;
            if !response.status().is_success() {
                return Err(PingOutcome::Failed);
            }
            let mut sink = Vec::new();
            futures::AsyncReadExt::read_to_end(&mut response.into_body(), &mut sink)
                .await
                .map_err(|_| PingOutcome::Failed)?;
            Ok::<(), PingOutcome>(())
        }),
        Box::pin(executor.timer(timeout)),
    )
    .await;

    match result {
        futures::future::Either::Left((Ok(_), _)) => {
            let latency = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
            PingOutcome::Latency(latency)
        }
        futures::future::Either::Left((Err(outcome), _)) => outcome,
        futures::future::Either::Right(_) => PingOutcome::Timeout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings_a_listening_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();

        std::thread::spawn(move || {
            let _ = listener.accept();
        });

        match tcp_ping("127.0.0.1", port, Duration::from_secs(2)) {
            PingOutcome::Latency(latency) => assert!(latency < 2000),
            other => panic!("expected latency, got {other:?}"),
        }
    }

    #[test]
    fn rejects_missing_address() {
        assert_eq!(
            tcp_ping("", 0, Duration::from_millis(10)),
            PingOutcome::NoAddress
        );
        assert_eq!(
            icmp_ping("", Duration::from_secs(1)),
            PingOutcome::NoAddress
        );
    }

    #[test]
    fn parses_ping_output() {
        let linux = "PING example.com (93.184.216.34): 56 data bytes\n\
                     64 bytes from 93.184.216.34: icmp_seq=0 ttl=56 time=23.412 ms";
        assert_eq!(parse_ping_latency(linux), Some(23));

        let windows = "Reply from 1.2.3.4: bytes=32 time=42ms TTL=118";
        assert_eq!(parse_ping_latency(windows), Some(42));
        assert_eq!(
            parse_ping_latency("Ответ от 1.2.3.4: число байт=32 время<1мс TTL=118"),
            Some(1)
        );

        assert_eq!(parse_ping_latency("no latency here"), None);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn proxy_ping_sends_the_request_through_the_profile() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let upstream = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut hello = [0; 3];
            stream.read_exact(&mut hello).unwrap();
            assert_eq!(hello, [5, 1, 0]);
            stream.write_all(&[5, 0]).unwrap();

            let mut connect = [0; 5];
            stream.read_exact(&mut connect).unwrap();
            assert_eq!(&connect[..4], &[5, 1, 0, 3]);
            let mut target = vec![0; connect[4] as usize + 2];
            stream.read_exact(&mut target).unwrap();
            assert_eq!(&target[..target.len() - 2], b"probe.example");
            stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).unwrap();

            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line, "GET /ping HTTP/1.1\r\n");
            while line != "\r\n" {
                line.clear();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            }
            stream
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .unwrap();
        });

        let profile = Profile {
            uri: format!("socks://{address}"),
            ..Default::default()
        };
        let executor = gpui::BackgroundExecutor::new(Arc::new(gpui::TestDispatcher::new(0)));
        let outcome = futures::executor::block_on(proxy_ping(
            &profile,
            &AppSettings::default(),
            "http://probe.example/ping",
            Duration::from_secs(5),
            executor,
        ));
        assert!(matches!(outcome, PingOutcome::Latency(_)), "{outcome:?}");
        upstream.join().unwrap();
    }
}
