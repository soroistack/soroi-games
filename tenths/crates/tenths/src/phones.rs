//! Lets phones on the same network join: serves them one page and listens to their buttons over a WebSocket. It runs
//! from the moment somebody asks for the code, and then until the game closes.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tenths_sim::Input;

const PORT: u16 = 2420;
/// More than anybody needs. It keeps a broken phone from filling the memory.
const MOST: u32 = 32;

/// What a phone says. The number is its connection.
pub enum Call {
    Hello { line: u32, token: String, name: String },
    /// Where its thumbs are. The last number is its own clock, for the answer.
    Wheel(u32, Input, u64),
    /// Nothing new, but it is still there.
    Here(u32, u64),
    /// The large button is 0, the small one 1.
    Tap(u32, u8),
    /// An arrow or a button on the page that leads the menus, by its number in `remote`.
    Press(u8),
    /// The car it wants and how that looks, as `Livery::write` puts it.
    Look(u32, usize, String),
    Gone(u32),
}

type Lines = Arc<Mutex<HashMap<u32, (Sender<String>, TcpStream)>>>;

pub struct Phones {
    /// What the phones open.
    pub address: String,
    port: u16,
    calls: Mutex<Receiver<Call>>,
    lines: Lines,
    closed: Arc<AtomicBool>,
}

pub const CAN_JOIN: bool = !cfg!(target_arch = "wasm32");

impl Phones {
    pub fn open() -> io::Result<Phones> {
        let listener = (PORT..PORT + 10)
            .find_map(|port| TcpListener::bind(("0.0.0.0", port)).ok())
            .ok_or_else(|| io::Error::other("no free port"))?;
        let port = listener.local_addr()?.port();
        let (send, calls) = channel();
        let lines = Lines::default();
        let closed = Arc::new(AtomicBool::new(false));
        let phones = Phones {
            address: address(port),
            port,
            calls: Mutex::new(calls),
            lines: lines.clone(),
            closed: closed.clone(),
        };
        crate::threads::spawn(move || {
            let open = Arc::new(AtomicU32::new(0));
            for (line, stream) in (0..).zip(listener.incoming()) {
                if closed.load(Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                if open.fetch_add(1, Relaxed) >= MOST {
                    open.fetch_sub(1, Relaxed);
                    continue;
                }
                let (send, lines, open) = (send.clone(), lines.clone(), open.clone());
                crate::threads::spawn(move || {
                    // A phone that hangs up in the middle is nothing to report.
                    let _ = answer(stream, line, &send, &lines);
                    if lines.lock().unwrap().remove(&line).is_some() {
                        let _ = send.send(Call::Gone(line));
                    }
                    open.fetch_sub(1, Relaxed);
                });
            }
        });
        Ok(phones)
    }

    pub fn calls(&mut self) -> Vec<Call> {
        self.calls.get_mut().unwrap().try_iter().collect()
    }

    /// The network may come or change while the players wait.
    pub fn find_address(&mut self) {
        self.address = address(self.port);
    }

    pub fn tell(&self, line: u32, words: String) {
        if let Some((send, _)) = self.lines.lock().unwrap().get(&line) {
            let _ = send.send(words);
        }
    }
}

impl Drop for Phones {
    fn drop(&mut self) {
        self.closed.store(true, Relaxed);
        for (_, stream) in self.lines.lock().unwrap().values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        // Wakes the thread that waits for the next phone, so it sees that it is over.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// The address this computer has on its network. Nothing is sent to the address asked for.
fn address(port: u16) -> String {
    let ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map_or("127.0.0.1".into(), |a| a.ip().to_string());
    format!("http://{ip}:{port}")
}

fn answer(mut stream: TcpStream, line: u32, send: &Sender<Call>, lines: &Lines) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
        // Some browsers try https first. A quick no makes them open the page at once.
        if head.len() > 8000 || head[0] == 0x16 {
            return Ok(());
        }
    }
    let head = String::from_utf8_lossy(&head);
    let field = |name: &str| {
        head.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    let (kind, body): (&str, &[u8]) = match head.split(' ').nth(1).unwrap_or_default() {
        "/" => ("text/html; charset=utf-8", include_bytes!("phone.html")),
        "/font" => ("font/ttf", include_bytes!("../assets/Geist-SemiBold.ttf")),
        "/awake" => ("video/mp4", include_bytes!("../assets/awake.mp4")),
        "/join" => {
            // Other websites must not steer.
            let ours = field("Host").map(|h| format!("http://{h}"));
            if let Some(key) = field("Sec-WebSocket-Key").filter(|_| field("Origin").map(String::from) == ours) {
                write!(
                    stream,
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                    accept(key)
                )?;
                return listen(stream, line, send, lines);
            }
            return stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        _ => {
            return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn listen(mut stream: TcpStream, line: u32, send: &Sender<Call>, lines: &Lines) -> io::Result<()> {
    // A phone says something at least twice a second, so this much silence means it is locked or gone.
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let (say, said) = channel::<String>();
    lines.lock().unwrap().insert(line, (say, stream.try_clone()?));
    let mut out = stream.try_clone()?;
    crate::threads::spawn(move || {
        for words in said {
            let mut frame = vec![0x81];
            match words.len() {
                n @ 0..126 => frame.push(n as u8),
                n => {
                    frame.push(126);
                    frame.extend((n as u16).to_be_bytes());
                }
            }
            frame.extend(words.as_bytes());
            if out.write_all(&frame).is_err() {
                break;
            }
        }
        let _ = out.shutdown(Shutdown::Both);
    });
    loop {
        let mut head = [0; 2];
        stream.read_exact(&mut head)?;
        let mut size = (head[1] & 127) as usize;
        if size == 126 {
            let mut long = [0; 2];
            stream.read_exact(&mut long)?;
            size = u16::from_be_bytes(long) as usize;
        }
        // Phones only send a few words, always whole and masked.
        if head[1] < 128 || size > 500 {
            return Ok(());
        }
        let mut mask = [0; 4];
        stream.read_exact(&mut mask)?;
        let mut body = vec![0; size];
        stream.read_exact(&mut body)?;
        for (i, b) in body.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
        match head[0] {
            0x81 => {
                if let Some(call) = parse(line, &String::from_utf8_lossy(&body)) {
                    let _ = send.send(call);
                }
            }
            0x88 => return Ok(()),
            _ => {}
        }
    }
}

fn parse(line: u32, words: &str) -> Option<Call> {
    let mut words = words.split('\t');
    Some(match words.next()? {
        "hello" => {
            let token = words.next().filter(|t| t.len() >= 16)?.to_string();
            let name: String = words.next()?.chars().filter(|c| !c.is_control()).take(10).collect();
            let name = name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            Call::Hello { line, token, name }
        }
        "wheel" => {
            let steer = words.next()?.parse::<i32>().ok()?.clamp(-127, 127) as i8;
            let held: u8 = words.next()?.parse().ok()?;
            let input = Input { steer, gas: held & 1 != 0, brake: held & 2 != 0, respawn: held & 4 != 0 };
            Call::Wheel(line, input, words.next()?.parse().ok()?)
        }
        "here" => Call::Here(line, words.next()?.parse().ok()?),
        "tap" => Call::Tap(line, words.next()?.parse().ok()?),
        "press" => Call::Press(words.next()?.parse().ok()?),
        "look" => Call::Look(line, words.next()?.parse().ok()?, words.next()?.into()),
        _ => return None,
    })
}

/// The proof a WebSocket asks for: SHA-1 of the key and a fixed text, in base64.
fn accept(key: &str) -> String {
    let mut text = format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").into_bytes();
    let bits = text.len() as u64 * 8;
    text.push(0x80);
    while text.len() % 64 != 56 {
        text.push(0);
    }
    text.extend(bits.to_be_bytes());
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    for block in text.chunks(64) {
        let mut w: Vec<u32> = block.chunks(4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).collect();
        for i in 16..80 {
            w.push((w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1));
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..20 => (b & c | !b & d, 0x5A827999),
                20..40 => (b ^ c ^ d, 0x6ED9EBA1),
                40..60 => (b & c | b & d | c & d, 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = h.iter().flat_map(|v| v.to_be_bytes()).collect();
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let v = three.iter().fold(0u32, |v, b| v << 8 | *b as u32) << (8 * (3 - three.len()));
        for i in 0..4 {
            out.push(if i <= three.len() { LETTERS[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A phone for tests, with a real connection.
    pub struct FakePhone(TcpStream);

    impl FakePhone {
        pub fn join(phones: &Phones, token: &str, name: &str) -> FakePhone {
            let mut stream = TcpStream::connect(("127.0.0.1", phones.port)).unwrap();
            stream.set_nodelay(true).unwrap();
            write!(stream, "GET /join HTTP/1.1\r\nHost: tenths\r\nOrigin: http://tenths\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                head.push(byte[0]);
            }
            // The example from the WebSocket standard.
            assert!(String::from_utf8(head).unwrap().contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
            let mut phone = FakePhone(stream);
            phone.say(&format!("hello\t{token}\t{name}"));
            phone
        }

        pub fn say(&mut self, words: &str) {
            let mask = [7u8, 99, 180, 21];
            let mut frame = vec![0x81, 0x80 | words.len() as u8];
            frame.extend(mask);
            frame.extend(words.bytes().enumerate().map(|(i, b)| b ^ mask[i % 4]));
            self.0.write_all(&frame).unwrap();
        }

        pub fn wheel(&mut self, input: Input) {
            let held = input.gas as u8 | (input.brake as u8) << 1 | (input.respawn as u8) << 2;
            self.say(&format!("wheel\t{}\t{held}\t0", input.steer));
        }
    }

    #[test]
    fn other_websites_cannot_steer() {
        let phones = Phones::open().unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", phones.port)).unwrap();
        write!(stream, "GET /join HTTP/1.1\r\nHost: tenths\r\nOrigin: http://elsewhere\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
        let mut said = String::new();
        stream.read_to_string(&mut said).unwrap();
        assert!(said.starts_with("HTTP/1.1 403"), "{said}");
    }
}
