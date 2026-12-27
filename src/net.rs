//! 和服务端上的手机服务说话。只连 Tailscale 里的地址，所以不用 HTTPS；每次请求开一个线程、一条连接。
use futures::channel::oneshot;
use serde_json::Value;
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpStream, ToSocketAddrs}, time::{Duration, Instant}};

/// code 是 0 表示没连上，其他是服务返回的状态码
#[derive(Clone, Debug, PartialEq)]
pub struct Fail { pub code: u16, pub text: String }
impl Fail { fn lost() -> Self { Fail { code: 0, text: "连不上服务，请检查服务状态或 Tailscale 连接".into() } } }
#[derive(Clone, Default)]
pub struct To { pub owner: crate::Agent, pub host: String, pub key: String }
const MOST: u64 = 200 << 20;

/// 只允许 Tailscale 里的地址，免得把消息发到外面；local 只在测试时打开
pub fn clean_host(raw: &str, local: bool) -> Option<String> {
    let s = raw.trim().to_lowercase();
    let s = s.strip_prefix("http://").unwrap_or(&s).trim_end_matches('/');
    let (h, p) = s.split_once(':').unwrap_or((s, "8790"));
    if h.is_empty() || !h.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-') || !(2..=5).contains(&p.len()) || !p.bytes().all(|c| c.is_ascii_digit()) { return None; }
    let port: u16 = p.parse().ok()?;
    let ip = h.parse::<std::net::Ipv4Addr>().ok().map(|a| a.octets());
    (ip.is_some_and(|a| a[0] == 100 && (64..128).contains(&a[1])) || h.len() > 7 && h.ends_with(".ts.net") || local && h == "127.0.0.1").then(|| format!("{h}:{port}"))
}
pub fn quote(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
pub fn uuid() -> String {
    let mut b = [0u8; 16];
    // SAFETY: 指针和长度对应同一个数组
    if unsafe { libc::getentropy(b.as_mut_ptr().cast(), 16) } != 0 { b = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()).to_le_bytes() }
    b[6] = b[6] & 15 | 64; b[8] = b[8] & 63 | 128;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

type Reader = BufReader<TcpStream>;
struct Head { code: u16, size: Option<u64>, pieces: bool, rate: u32, r: Reader }
fn bad(s: &str) -> std::io::Error { std::io::Error::new(std::io::ErrorKind::InvalidData, s.to_string()) }
fn line(r: &mut Reader) -> std::io::Result<String> { let mut b = vec![]; r.by_ref().take(16_384).read_until(b'\n', &mut b)?; Ok(String::from_utf8_lossy(&b).trim_end().to_string()) }
/// 分块传来的下一块有多长，0 是传完了
fn piece(r: &mut Reader) -> std::io::Result<u64> { u64::from_str_radix(line(r)?.split(';').next().unwrap_or("").trim(), 16).map_err(|_| bad("分块不对")) }
fn begin(to: &To, method: &str, path: &str, body: &[u8], wait: u64) -> std::io::Result<Head> {
    let end = Instant::now() + Duration::from_secs(8);
    let mut last = bad("没有地址");
    let mut c = None;
    for a in to.host.to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, end.saturating_duration_since(Instant::now()).max(Duration::from_millis(200))) { Ok(s) => { c = Some(s); break } Err(e) => last = e }
    }
    let Some(mut c) = c else { return Err(last) };
    c.set_read_timeout(Some(Duration::from_secs(wait)))?;
    c.set_write_timeout(Some(Duration::from_secs(20)))?;
    let auth = if to.key.is_empty() { String::new() } else { format!("Authorization: Bearer {}\r\n", to.key) };
    let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    c.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{auth}{kind}Content-Length: {}\r\n\r\n", to.host, body.len()).as_bytes())?;
    c.write_all(body)?;
    let mut r = BufReader::new(c);
    let code = line(&mut r)?.split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or_else(|| bad("不是 HTTP"))?;
    let (mut size, mut pieces, mut rate) = (None, false, 0);
    for _ in 0..100 {
        let l = line(&mut r)?;
        if l.is_empty() { break; }
        let Some((k, v)) = l.split_once(':') else { continue };
        if k.eq_ignore_ascii_case("content-length") { size = v.trim().parse::<u64>().ok() }
        if k.eq_ignore_ascii_case("x-rate") { rate = v.trim().parse().unwrap_or(0) }
        if k.eq_ignore_ascii_case("transfer-encoding") && v.to_lowercase().contains("chunked") { pieces = true }
    }
    Ok(Head { code, size, pieces, rate, r })
}
fn talk(to: &To, method: &str, path: &str, body: &[u8], wait: u64) -> std::io::Result<(u16, Vec<u8>)> {
    let Head { code, size, pieces, mut r, .. } = begin(to, method, path, body, wait)?;
    let mut out = vec![];
    if pieces {
        loop {
            let n = piece(&mut r)?;
            if n == 0 { break; }
            if out.len() as u64 + n > MOST { return Err(bad("太大")); }
            if r.by_ref().take(n).read_to_end(&mut out)? as u64 != n { return Err(bad("断了")); }
            line(&mut r)?;
        }
    } else {
        if size.is_some_and(|n| n > MOST) { return Err(bad("太大")); }
        let n = r.take(size.unwrap_or(MOST)).read_to_end(&mut out)? as u64;
        if size.is_some_and(|s| s != n) { return Err(bad("断了")); }
    }
    Ok((code, out))
}
fn call(to: &To, method: &str, path: &str, body: Option<Value>, wait: u64) -> Result<Vec<u8>, Fail> {
    raw(to, method, path, &body.map_or(vec![], |b| b.to_string().into_bytes()), wait)
}
fn raw(to: &To, method: &str, path: &str, body: &[u8], wait: u64) -> Result<Vec<u8>, Fail> {
    let (code, out) = talk(to, method, path, body, wait).map_err(|_| Fail::lost())?;
    if (200..300).contains(&code) { return Ok(out); }
    let text = serde_json::from_slice::<Value>(&out).ok().and_then(|v| v["error"].as_str().map(str::to_string)).unwrap_or_else(|| format!("服务端返回了 {code}"));
    Err(Fail { code, text })
}
/// 朗读：声音边合成边传，收到一块写一块。出错时第一个值说明是不是已经开始写了
pub fn pour(to: &To, path: String, out: &mut impl Write) -> Result<(), (bool, Fail)> {
    let lost = |on: bool| move |_: std::io::Error| (on, Fail::lost());
    let mut h = begin(to, "GET", &route(path, to.owner.claude()), &[], 130).map_err(lost(false))?;
    if h.code != 200 || !h.pieces || h.rate == 0 {
        let mut b = vec![]; h.r.take(h.size.unwrap_or(0).min(65_536)).read_to_end(&mut b).ok();
        let text = serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["error"].as_str().map(str::to_string)).unwrap_or_else(|| "服务端现在念不了".into());
        return Err((false, Fail { code: h.code, text }));
    }
    if out.write_all(&[&b"S"[..], &h.rate.to_be_bytes()].concat()).is_err() { return Ok(()); }
    loop {
        let n = piece(&mut h.r).map_err(lost(true))?;
        if n == 0 { return Ok(()); }
        if n > 16 << 20 { return Err((true, Fail::lost())); }
        let mut b = vec![0; n as usize];
        h.r.read_exact(&mut b).map_err(lost(true))?;
        line(&mut h.r).map_err(lost(true))?;
        if out.write_all(&b).is_err() { return Ok(()); } // 按了停止，放声音的程序已经关了
    }
}
pub async fn bytes(to: To, path: String, wait: u64) -> Result<Vec<u8>, Fail> { away(move || call(&to, "GET", &path, None, wait)).await.unwrap_or(Err(Fail::lost())) }
async fn away<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let (tx, rx) = oneshot::channel();
    std::thread::Builder::new().spawn(move || tx.send(f()).ok()).ok()?;
    rx.await.ok()
}
/// body 是 None 就用 GET
// Chat endpoints belong to one assistant. Keep files, pairing, shared memory,
// agenda, activity, reviews and specifically requested citations on the common API.
fn route(path: String, claude: bool) -> String {
    let endpoint = path.split('?').next().unwrap_or_default();
    if claude && matches!(endpoint, "/v1/sync"|"/v1/older"|"/v1/send"|"/v1/stop"|"/v1/decide"|
        "/v1/open"|"/v1/rename"|"/v1/conversations"|"/v1/days"|"/v1/day"|"/v1/stars"|
        "/v1/star"|"/v1/find"|"/v1/say") { path.replacen("/v1/", "/v1/claude/", 1) } else { path }
}

#[test]
fn assistant_routes() {
    for path in ["sync","older","send","stop","decide","open","rename","conversations","days","day","stars","star","find","say"] {
        let p = format!("/v1/{path}?conv=123");
        assert_eq!(route(p.clone(), false), p);
        assert_eq!(route(p, true), format!("/v1/claude/{path}?conv=123"));
    }
    for name in ["home","activity","agenda","files","file","tasks","todo","memory","peer","coach","background/stop","claude/send"] {
        let p = format!("/v1/{name}?q=/v1/sync");
        assert_eq!(route(p.clone(), true), p);
    }
}

pub async fn json(to: To, path: String, body: Option<Value>, wait: u64) -> Result<Value, Fail> {
    let path = route(path, to.owner.claude());
    away(move || call(&to, if body.is_some() { "POST" } else { "GET" }, &path, body, wait).and_then(|b| serde_json::from_slice(&b).map_err(|_| Fail::lost()))).await.unwrap_or(Err(Fail::lost()))
}

/// 传到哪了；Done 是服务端上的名字和位置
#[derive(Debug, PartialEq)]
pub enum Up { At(u64, u64), Done(String, String), Bad(String) }
pub const LARGEST: u64 = 100 << 20;
/// 每次传 1 MB，断了从服务端已收到的位置接着传；不要接收的那头，就等于不传了
pub fn upload(to: To, id: String, file: std::path::PathBuf, name: String, piece: usize) -> futures::channel::mpsc::UnboundedReceiver<Up> {
    let (out, got) = futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        let (mut file, mut name, mut spare) = (file, name, None);
        // 苹果的 HEIC 照片她看不了，先用系统自带的 sips 变成 JPG
        if let Some((a, b)) = name.rsplit_once('.') && matches!(b.to_lowercase().as_str(), "heic" | "heif") {
            let t = std::env::temp_dir().join(format!("{id}.jpg"));
            let ok = std::process::Command::new("/usr/bin/sips").args(["-s", "format", "jpeg"]).arg(&file).arg("--out").arg(&t).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
            if ok { name = format!("{a}.jpg"); file = t.clone(); spare = Some(t) }
        }
        let r = push(&to, &id, &file, &name, piece, |at, all| out.unbounded_send(Up::At(at, all)).is_ok());
        if let Some(t) = spare { std::fs::remove_file(t).ok(); }
        if let Some(r) = r { out.unbounded_send(r).ok(); }
    });
    got
}
fn push(to: &To, id: &str, file: &std::path::Path, name: &str, piece: usize, tell: impl Fn(u64, u64) -> bool) -> Option<Up> {
    use std::io::{Seek, SeekFrom};
    let bad = |s: &str| Some(Up::Bad(s.into()));
    let Ok(mut f) = std::fs::File::open(file) else { return bad("读不到这个文件") };
    let all = f.metadata().map_or(0, |m| m.len());
    if all == 0 { return bad("是空文件"); }
    if all > LARGEST { return bad("超过 100 MB，传不了"); }
    let (mut at, mut tries) = (None, 0);
    loop {
        let step = (|| {
            let from = match at { Some(n) => n, None => serde_json::from_slice::<Value>(&raw(to, "GET", &format!("/v1/upload/{id}"), &[], 20)?).ok().and_then(|v| v["received"].as_u64()).ok_or(Fail::lost())? };
            let mut b = vec![0; piece.min(all.saturating_sub(from) as usize)];
            if f.seek(SeekFrom::Start(from)).and_then(|_| f.read_exact(&mut b)).is_err() { return Err(Fail { code: 1, text: "文件在传的时候变了，再试一次".into() }); }
            let v: Value = serde_json::from_slice(&raw(to, "PUT", &format!("/v1/upload/{id}?name={}&size={all}&offset={from}", quote(name)), &b, 40)?).map_err(|_| Fail::lost())?;
            Ok((v["received"].as_u64().unwrap_or(from), v["file"].is_object().then(|| (v["file"]["name"].as_str().unwrap_or(name).to_string(), v["file"]["path"].as_str().unwrap_or("").to_string()))))
        })();
        match step {
            Ok((_, Some((n, p)))) if !p.is_empty() => return Some(Up::Done(n, p)),
            Ok((n, _)) => { if at == Some(n) { return bad("没传上去，再试一次"); } at = Some(n); tries = 0; if !tell(n, all) { return None; } }
            Err(e) if e.code != 0 && e.code != 409 => return Some(Up::Bad(e.text)),
            Err(e) => { tries += 1; if tries > 5 { return Some(Up::Bad(e.text)); } at = None; if !tell(0, all) { return None; } std::thread::sleep(Duration::from_millis(300 * tries)) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn only_tailscale() {
        assert_eq!(clean_host(" http://100.100.1.2:8790/ ", false).as_deref(), Some("100.100.1.2:8790"));
        assert_eq!(clean_host("Mini.tail1.ts.net", false).as_deref(), Some("mini.tail1.ts.net:8790"));
        for s in ["100.200.1.2", "192.168.1.2", "example.com", "100.100.1.2@evil.com", "evil.com/100.100.1.2", "127.0.0.1", "", ".ts.net", "100.100.1.2:99999", "a:b:c", "100.100.1"] { assert_eq!(clean_host(s, false), None, "{s}"); }
        assert!(clean_host("127.0.0.1:8799", true).is_some());
    }
    #[test]
    fn small_things() { assert_eq!(quote("成绩 a/b.pdf"), "%E6%88%90%E7%BB%A9%20a%2Fb.pdf"); let u = uuid(); assert_eq!((u.len(), u.as_bytes()[14]), (36, b'4')); assert_ne!(u, uuid()); }
    fn serve(reply: &'static str) -> To {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || { let (mut c, _) = l.accept().unwrap(); let mut b = [0; 4096]; let _ = c.read(&mut b); c.write_all(reply.as_bytes()).unwrap() });
        To { owner: crate::Agent::Kimi, host, key: "k".into() }
    }
    #[test]
    fn reads_replies() {
        let get = |r| call(&serve(r), "GET", "/", None, 5);
        assert_eq!(get("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").unwrap(), b"{}");
        assert_eq!(get("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").unwrap(), b"abcde");
        assert_eq!(get("HTTP/1.1 401 No\r\ncontent-length: 17\r\n\r\n{\"error\": \"nope\"}"), Err(Fail { code: 401, text: "nope".into() }));
        assert_eq!(get("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{}").unwrap_err().code, 0); // 断在半路不算成功
        assert_eq!(get("垃圾").unwrap_err().code, 0);
    }
    /// 假的 mini：第二块断一次线，看会不会从收到的地方接着传
    #[test]
    fn uploads_in_pieces() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap(); let to = To { owner: crate::Agent::Kimi, host: l.local_addr().unwrap().to_string(), key: "k".into() };
        let seen = std::thread::spawn(move || {
            let (mut have, mut cut) = (vec![], false);
            loop {
                let (c, _) = l.accept().unwrap(); let mut r = BufReader::new(c); let (mut head, mut n) = (String::new(), 0);
                loop { let mut x = String::new(); r.read_line(&mut x).unwrap(); if x.trim().is_empty() { break; } if let Some(v) = x.to_lowercase().strip_prefix("content-length:") { n = v.trim().parse().unwrap() } head += &x }
                let mut b = vec![0; n]; r.read_exact(&mut b).unwrap();
                if head.starts_with("PUT") {
                    if have.len() == 4 && !cut { cut = true; have.extend(&b[..2]); continue; } // 只收到半块就断了
                    assert!(head.contains(&format!("offset={}", have.len())) && head.contains("name=%E5%9B%BE.txt&size=10"), "{head}"); have.extend(b);
                }
                let j = if have.len() == 10 { r#"{"received":10,"file":{"name":"图.txt","path":"收件箱/手机/图.txt"}}"#.to_string() } else { format!("{{\"received\":{}}}", have.len()) };
                write!(r.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{j}", j.len()).unwrap();
                if have.len() == 10 { return have; }
            }
        });
        let p = std::env::temp_dir().join(format!("kimi-up-{}", std::process::id())); std::fs::write(&p, b"0123456789").unwrap();
        assert_eq!(push(&to, "x", &p, "图.txt", 4, |_, _| true), Some(Up::Done("图.txt".into(), "收件箱/手机/图.txt".into())));
        assert_eq!(seen.join().unwrap(), b"0123456789");
        std::fs::write(&p, b"").unwrap(); assert_eq!(push(&to, "x", &p, "a", 4, |_, _| true), Some(Up::Bad("是空文件".into())));
        std::fs::remove_file(p).ok();
    }
    #[test]
    fn speech_stream() {
        use std::net::TcpListener;
        let ask = |reply: &'static [u8], owner: crate::Agent| {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let to = To { owner, host: l.local_addr().unwrap().to_string(), key: "k".into() };
            let seen = std::thread::spawn(move || {
                let (c, _) = l.accept().unwrap(); let mut r = BufReader::new(c); let mut first = String::new(); r.read_line(&mut first).unwrap();
                loop { let mut x = String::new(); r.read_line(&mut x).unwrap(); if x.trim().is_empty() { break } }
                r.get_mut().write_all(reply).unwrap(); first
            });
            let mut out = vec![]; let r = pour(&to, "/v1/say?conv=a&id=2".into(), &mut out);
            (r, out, seen.join().unwrap())
        };
        let ok = b"HTTP/1.1 200 OK\r\nX-Rate: 24000\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n\r\n\x01\x02\r\n2\r\nab\r\n0\r\n\r\n";
        let (r, out, path) = ask(ok, crate::Agent::Claude);
        assert_eq!((r, out), (Ok(()), b"S\0\0\x5d\xc0\r\n\x01\x02ab".to_vec()));
        assert!(path.starts_with("GET /v1/claude/say?conv=a&id=2 "));
        assert!(ask(ok, crate::Agent::Kimi).2.starts_with("GET /v1/say?"));
        let (r, out, _) = ask(b"HTTP/1.1 200 OK\r\nX-Rate: 24000\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n9\r\nab", crate::Agent::Kimi);
        assert_eq!((r.unwrap_err().0, out.len()), (true, 7));
        let (r, out, _) = ask("HTTP/1.1 409 X\r\nContent-Length: 18\r\n\r\n{\"error\":\"没有\"}".as_bytes(), crate::Agent::Kimi);
        assert_eq!((r, out.len()), (Err((false, Fail { code: 409, text: "没有".into() })), 0));
    }
}
