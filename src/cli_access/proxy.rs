//! A bounded text-completion capability. No generic URL, header or upstream API passthrough.
use super::{Duration, Instant, Read, Result, Write, Zeroizing};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use std::{
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};
const PATH: &str = "/v1/chat/completions";
const MODEL: &str = "gpt-4.1-mini";
const DENIED: &str = "Proxy request refused.";
const LIMIT: usize = 32 * 1024;
struct Lease {
    key: Option<Zeroizing<String>>,
    until: Instant,
    remaining: u8,
    generation: u64,
}
impl Lease {
    fn live(&self) -> bool {
        self.key.is_some()
            && self.remaining > 0
            && Instant::now() < self.until
            && self.generation == crate::privacy::lock_generation()
    }
    fn claim(&mut self) -> Result<Zeroizing<String>> {
        if !self.live() {
            return Err(DENIED);
        }
        self.remaining -= 1;
        Ok(self.key.as_ref().unwrap().clone())
    }
}
pub(crate) struct Grant(Arc<Mutex<Lease>>);
impl Drop for Grant {
    fn drop(&mut self) {
        if let Ok(mut l) = self.0.lock() {
            l.key.take();
        }
    }
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Message {
    role: String,
    content: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chat {
    model: String,
    messages: Vec<Message>,
    #[serde(default)]
    stream: bool,
    max_completion_tokens: Option<u16>,
}
fn payload(raw: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let c: Chat = serde_json::from_slice(raw).map_err(|_| DENIED)?;
    let max = c.max_completion_tokens.unwrap_or(512);
    if c.model != MODEL
        || c.stream
        || !(1..=512).contains(&max)
        || !(1..=32).contains(&c.messages.len())
        || c.messages.iter().any(|m| {
            !matches!(
                m.role.as_str(),
                "system" | "user" | "assistant" | "developer"
            ) || m.content.is_empty()
        })
    {
        return Err(DENIED);
    }
    serde_json::to_vec(&serde_json::json!({"model":MODEL,"messages":c.messages,"max_completion_tokens":max,"store":false})).map(Zeroizing::new).map_err(|_| DENIED)
}
fn read_request(s: &mut TcpStream, host: &str, bearer: &str) -> Result<Zeroizing<Vec<u8>>> {
    let until = Instant::now() + Duration::from_secs(3);
    let mut data = Zeroizing::new(Vec::new());
    let mut buf = Zeroizing::new([0u8; 2048]);
    let mut more = |s: &mut TcpStream, data: &mut Vec<u8>| -> Result<()> {
        let left = until.checked_duration_since(Instant::now()).ok_or(DENIED)?;
        s.set_read_timeout(Some(left)).map_err(|_| DENIED)?;
        let n = s.read(&mut buf[..]).map_err(|_| DENIED)?;
        if n == 0 {
            return Err(DENIED);
        }
        data.extend_from_slice(&buf[..n]);
        Ok(())
    };
    let end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if data.len() >= 8192 {
            return Err(DENIED);
        }
        more(s, &mut data)?
    };
    if end > 8192 {
        return Err(DENIED);
    }
    let mut headers = [httparse::EMPTY_HEADER; 48];
    let mut req = httparse::Request::new(&mut headers);
    if req.parse(&data[..end]).map_err(|_| DENIED)? != httparse::Status::Complete(end)
        || req.method != Some("POST")
        || req.path != Some(PATH)
        || req.version != Some(1)
    {
        return Err(DENIED);
    }
    let one = |name: &str| {
        let mut it = req
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name));
        let h = it.next().ok_or(DENIED)?;
        if it.next().is_some() {
            return Err(DENIED);
        }
        Ok(h.value)
    };
    if one("host")? != host.as_bytes()
        || one("authorization")? != bearer.as_bytes()
        || !one("content-type")?.eq_ignore_ascii_case(b"application/json")
        || req.headers.iter().any(|h| {
            [
                "transfer-encoding",
                "content-encoding",
                "origin",
                "upgrade",
                "expect",
            ]
            .iter()
            .any(|n| h.name.eq_ignore_ascii_case(n))
        })
    {
        return Err(DENIED);
    }
    let len = std::str::from_utf8(one("content-length")?)
        .map_err(|_| DENIED)?
        .parse::<usize>()
        .map_err(|_| DENIED)?;
    if !(1..=LIMIT).contains(&len) {
        return Err(DENIED);
    }
    while data.len() < end + len {
        more(s, &mut data)?
    }
    if data.len() != end + len {
        return Err(DENIED);
    }
    payload(&data[end..])
}
fn forward(key: &str, body: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let mut r = agent
        .post("https://api.openai.com/v1/chat/completions")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .send(body)
        .map_err(|_| DENIED)?;
    if r.status().as_u16() != 200 {
        return Err(DENIED);
    }
    let bytes = Zeroizing::new(
        r.body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_to_vec()
            .map_err(|_| DENIED)?,
    );
    if serde_json::from_slice::<serde_json::Value>(&bytes).is_err() {
        return Err(DENIED);
    }
    Ok(bytes)
}
pub(super) fn start(key: &str, generation: u64) -> Result<(Grant, u16, Zeroizing<String>)> {
    if !key.starts_with("sk-") || key.len() > 512 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Expected an OpenAI API key field (sk-…).");
    }
    serve(key, generation, forward)
}
fn serve(
    key: &str,
    generation: u64,
    upstream: impl Fn(&str, &[u8]) -> Result<Zeroizing<Vec<u8>>> + Send + 'static,
) -> Result<(Grant, u16, Zeroizing<String>)> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|_| DENIED)?;
    listener.set_nonblocking(true).map_err(|_| DENIED)?;
    let port = listener.local_addr().map_err(|_| DENIED)?.port();
    let host = format!("127.0.0.1:{port}");
    let mut seed = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut seed[..]);
    let token = Zeroizing::new(data_encoding::HEXLOWER.encode(seed.as_ref()));
    let bearer = Zeroizing::new(format!("Bearer {}", token.as_str()));
    let lease = Arc::new(Mutex::new(Lease {
        key: Some(Zeroizing::new(key.into())),
        until: Instant::now() + Duration::from_secs(300),
        remaining: 8,
        generation,
    }));
    let grant = Grant(lease.clone());
    thread::Builder::new().name("upass-local-api".into()).spawn(move||{
        while lease.lock().is_ok_and(|l|l.live()) {
            let mut s=match listener.accept(){Ok((s,_))=>s,Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>{thread::sleep(Duration::from_millis(50));continue},Err(_)=>break};
            if s.set_nonblocking(false).is_err() || s.set_write_timeout(Some(Duration::from_secs(2))).is_err(){continue}
            let response=read_request(&mut s,&host,&bearer).and_then(|body|{
                let key=lease.lock().map_err(|_|DENIED)?.claim()?; upstream(&key,&body).map_err(|_|"upstream")
            });
            let (status,data)=match &response {Ok(v)=>("200 OK",v.as_slice()),Err(e) if *e == "upstream"=>("502 Bad Gateway",b"{}".as_slice()),Err(_)=>("403 Forbidden",b"{}".as_slice())};
            let _=write!(s,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",data.len()).and_then(|_|s.write_all(data));
        }
        if let Ok(mut l)=lease.lock(){l.key.take();}
    }).map_err(|_|DENIED)?;
    Ok((grant, port, token))
}

#[cfg(test)]
mod tests;
