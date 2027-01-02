use super::Result;
use crate::session::Control;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fd::OwnedFd,
    io::Errno,
    net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType},
};
use serde::de::DeserializeOwned;
use std::{
    io::{Read, Write},
    os::unix::{io::AsRawFd, net::UnixStream},
    time::{Duration, Instant},
};

const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_HEADER: usize = 16 * 1024;
const INVALID: &str = "Invalid or incomplete engine HTTP response.";
const UNAVAILABLE: &str =
    "The local engine is unavailable. Check the service and socket permissions.";

pub(super) struct Client<'a> {
    socket: &'a OwnedFd,
    control: &'a Control,
    deadline: Instant,
    guard: &'a dyn Fn() -> Result<()>,
}

impl<'a> Client<'a> {
    pub fn new(
        socket: &'a OwnedFd,
        control: &'a Control,
        timeout: Duration,
        guard: &'a dyn Fn() -> Result<()>,
    ) -> Self {
        Self {
            socket,
            control,
            deadline: Instant::now() + timeout,
            guard,
        }
    }

    pub fn check(&self) -> Result<()> {
        self.control.checkpoint(false)?;
        if Instant::now() >= self.deadline {
            return Err("The inventory request timed out.".into());
        }
        Ok(())
    }

    fn wait(&self, stream: &UnixStream, flags: PollFlags) -> Result<()> {
        let mut fds = [PollFd::new(stream, flags)];
        loop {
            self.check()?;
            match poll(
                &mut fds,
                Some(&Timespec {
                    tv_sec: 0,
                    tv_nsec: 50_000_000,
                }),
            ) {
                Ok(0) | Err(Errno::INTR) => continue,
                Ok(_) => return Ok(()),
                Err(_) => return Err(UNAVAILABLE.into()),
            }
        }
    }

    fn connect(&self) -> Result<UnixStream> {
        self.check()?;
        // Pin the approved socket. A replacement at the original path cannot
        // redirect this request to a different listener.
        let address = SocketAddrUnix::new(format!("/proc/self/fd/{}", self.socket.as_raw_fd()))
            .map_err(|_| UNAVAILABLE)?;
        let fd = net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
            None,
        )
        .map_err(|_| UNAVAILABLE)?;
        (self.guard)()?;
        self.check()?;
        let result = net::connect(&fd, &address);
        let stream = UnixStream::from(fd);
        match result {
            Ok(()) => Ok(stream),
            Err(Errno::INPROGRESS) => {
                self.wait(&stream, PollFlags::OUT)?;
                if stream.take_error().map_err(|_| UNAVAILABLE)?.is_some() {
                    return Err(UNAVAILABLE.into());
                }
                Ok(stream)
            }
            Err(_) => Err(UNAVAILABLE.into()),
        }
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let mut stream = self.connect()?;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
        );
        let mut pending = request.as_bytes();
        while !pending.is_empty() {
            self.wait(&stream, PollFlags::OUT)?;
            match stream.write(pending) {
                Ok(0) => return Err(UNAVAILABLE.into()),
                Ok(n) => pending = &pending[n..],
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => return Err(UNAVAILABLE.into()),
            }
        }
        let mut bytes = Vec::new();
        let mut buffer = [0; 16384];
        let mut header = None;
        loop {
            self.wait(&stream, PollFlags::IN)?;
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => bytes.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => return Err(UNAVAILABLE.into()),
            }
            if bytes.len() > MAX_BODY + MAX_HEADER {
                return Err("The engine response exceeded the 8 MiB limit.".into());
            }
            if header.is_none() {
                if let Some(pos) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    if pos > MAX_HEADER {
                        return Err(INVALID.into());
                    }
                    header = Some((pos + 4, framing(&bytes[..pos])?));
                } else if bytes.len() > MAX_HEADER {
                    return Err(INVALID.into());
                }
            }
            if let Some((offset, Framing::Length(n))) = header
                && bytes.len() >= offset + n
            {
                break;
            }
        }
        let (offset, framing) = header.ok_or(INVALID)?;
        let body = &bytes[offset..];
        let decoded;
        let json = match framing {
            Framing::Length(n) if body.len() == n => body,
            Framing::Close if body.len() <= MAX_BODY => body,
            Framing::Chunks => {
                decoded = self.chunks(body)?;
                &decoded
            }
            _ => return Err(INVALID.into()),
        };
        self.check()?;
        serde_json::from_slice(json)
            .map_err(|_| "Unsupported or incomplete engine inventory format.".into())
    }

    fn chunks(&self, mut bytes: &[u8]) -> Result<Vec<u8>> {
        let mut body = Vec::new();
        loop {
            self.check()?;
            let end = bytes.windows(2).position(|w| w == b"\r\n").ok_or(INVALID)?;
            let length = std::str::from_utf8(&bytes[..end]).map_err(|_| INVALID)?;
            let n = usize::from_str_radix(length.split(';').next().unwrap_or_default(), 16)
                .map_err(|_| INVALID)?;
            bytes = &bytes[end + 2..];
            if n > MAX_BODY - body.len() || bytes.len() < n + 2 || &bytes[n..n + 2] != b"\r\n" {
                return Err(INVALID.into());
            }
            if n == 0 {
                return Ok(body);
            }
            body.extend_from_slice(&bytes[..n]);
            bytes = &bytes[n + 2..];
        }
    }
}

#[derive(Clone, Copy)]
enum Framing {
    Length(usize),
    Chunks,
    Close,
}

fn framing(header: &[u8]) -> Result<Framing> {
    let text = std::str::from_utf8(header).map_err(|_| INVALID)?;
    let mut lines = text.split("\r\n");
    let mut status = lines.next().ok_or(INVALID)?.split_whitespace();
    if !matches!(status.next(), Some("HTTP/1.1" | "HTTP/1.0")) {
        return Err(INVALID.into());
    }
    match status.next() {
        Some("200") => (),
        Some("401" | "403") => return Err("The engine denied access to inventory.".into()),
        Some("400" | "404" | "405" | "501") => {
            return Err("This engine API is incompatible or unavailable.".into());
        }
        _ => return Err(UNAVAILABLE.into()),
    }
    let mut framing = Framing::Close;
    for line in lines {
        let (key, value) = line.split_once(':').ok_or(INVALID)?;
        let value = value.trim();
        if key.eq_ignore_ascii_case("content-length")
            || key.eq_ignore_ascii_case("transfer-encoding")
        {
            if !matches!(framing, Framing::Close) {
                return Err(INVALID.into());
            }
            if key.eq_ignore_ascii_case("content-length") {
                let n = value.parse::<usize>().map_err(|_| INVALID)?;
                if n > MAX_BODY {
                    return Err("The engine response exceeded the 8 MiB limit.".into());
                }
                framing = Framing::Length(n);
            } else if value.eq_ignore_ascii_case("chunked") {
                framing = Framing::Chunks;
            } else {
                return Err(INVALID.into());
            }
        }
    }
    Ok(framing)
}
