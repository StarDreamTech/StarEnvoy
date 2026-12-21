// A single short-lived WebSocket for an explicitly paired extension tab.
// The extension accepts fixed job commands only, never JavaScript or a URL to open.
use crate::{
    browser::page_result,
    engine::{Event, Page},
    model::Options,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::ErrorKind,
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    Message, WebSocket, accept_hdr_with_config,
    handshake::server::{ErrorResponse, Request, Response},
    protocol::WebSocketConfig,
};
use url::Url;

// Derived from the extension's public manifest key, independent of the install directory.
const ORIGIN: &str = "chrome-extension://hiciejiidpnfmjalfldpbnjblgcccobe";
const WAIT: Duration = Duration::from_secs(180);
const MAX_SIZE: usize = 4 * 1024 * 1024;

pub struct Personal {
    socket: WebSocket<TcpStream>,
    id: u64,
    contact: bool,
}

fn accept(stream: TcpStream, host: &str, path: &str) -> Option<WebSocket<TcpStream>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    let guard = |req: &Request, response: Response| {
        let headers = req.headers();
        if headers.get("Origin").is_some_and(|v| v == ORIGIN)
            && headers.get("Host").is_some_and(|v| v == host)
            && req.uri().path() == path
            && req.uri().query().is_none()
        {
            Ok(response)
        } else {
            let mut rejected = ErrorResponse::new(None);
            *rejected.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            Err(rejected)
        }
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_SIZE))
        .max_frame_size(Some(MAX_SIZE));
    accept_hdr_with_config(stream, guard, Some(config)).ok()
}

impl Personal {
    pub fn pair(opt: &Options, stop: &AtomicBool, emit: &dyn Fn(Event)) -> Result<Self> {
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("无法在本机建立星使扩展连接")?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let pin = rand::random_range(100_000..=999_999);
        let path = format!("/starenvoy/v1/{pin}");
        emit(Event::Pairing(format!("{:05}-{pin}", addr.port())));
        let start = Instant::now();
        let mut attempts = 0;
        let mut socket = loop {
            ensure!(!stop.load(Ordering::SeqCst), "用户已停止");
            ensure!(start.elapsed() < WAIT, "配对码已过期，请重新开始任务");
            match listener.accept() {
                Ok((stream, _)) => {
                    if let Some(socket) = accept(stream, &addr.to_string(), &path) {
                        break socket;
                    }
                    attempts += 1;
                    ensure!(attempts < 5, "配对失败次数过多，请重新开始任务");
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(75))
                }
                Err(e) => return Err(e.into()),
            }
        };
        drop(listener);
        ensure!(!stop.load(Ordering::SeqCst), "用户已停止");
        ensure!(start.elapsed() < WAIT, "配对码已过期，请重新开始任务");
        socket
            .get_mut()
            .set_read_timeout(Some(Duration::from_secs(8)))?;
        let mut page = Self {
            socket,
            id: 0,
            contact: opt.auto_contact,
        };
        let hello = json!({"action":"hello","search":{"query":opt.query,"city":opt.city_code()},
            "contacts":if opt.auto_contact { opt.max_contacts } else { 0 },
            "interval":opt.contact_interval});
        ensure!(page.exchange(hello)? == true, "浏览器未确认本次任务");
        emit(Event::Status("常用浏览器已连接，正在核对岗位列表…".into()));
        Ok(page)
    }

    fn exchange(&mut self, mut command: Value) -> Result<Value> {
        self.id += 1;
        command["id"] = json!(self.id);
        self.socket
            .send(Message::Text(command.to_string().into()))
            .context("与常用浏览器的连接已断开")?;
        let start = Instant::now();
        loop {
            ensure!(
                start.elapsed() < Duration::from_secs(10),
                "星使扩展响应超时"
            );
            match self
                .socket
                .read()
                .context("星使扩展未响应，请检查原标签页")?
            {
                Message::Text(text) if text == "ping" => continue,
                Message::Text(text) => {
                    let reply: Value = serde_json::from_str(&text)?;
                    ensure!(reply["id"] == self.id, "星使扩展回复顺序异常，已停止任务");
                    return page_result(reply);
                }
                Message::Ping(_) | Message::Pong(_) => continue,
                _ => bail!("已断开常用浏览器，请保持 BOSS 搜索页处于选中状态"),
            }
        }
    }
}

impl Page for Personal {
    fn navigate(&mut self, _: &Url) -> Result<()> {
        bail!("常用浏览器模式只读取你选中的搜索页")
    }

    fn action(&mut self, command: Value) -> Result<Value> {
        match command["action"].as_str() {
            Some("cards" | "scroll" | "select" | "detail") => (),
            Some("contact" | "outcome") if self.contact => (),
            _ => bail!("本次配对没有授权该操作"),
        }
        self.exchange(command)
    }
}

impl Drop for Personal {
    fn drop(&mut self) {
        let _ = self.socket.close(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use tungstenite::client::IntoClientRequest;

    #[test]
    fn cancel_while_waiting_drops_listener() {
        let stop = AtomicBool::new(false);
        let result = Personal::pair(&Options::default(), &stop, &|event| {
            if let Event::Pairing(_) = event {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(result.err().unwrap().to_string(), "用户已停止");
    }

    #[test]
    fn only_paired_extension_can_read_and_code_is_single_use() {
        let (tx, rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let mut page = Personal::pair(&Options::default(), &AtomicBool::new(false), &|event| {
                if let Event::Pairing(code) = event {
                    tx.send(code).unwrap();
                }
            })
            .unwrap();
            assert!(page.action(json!({"action":"contact"})).is_err());
            assert!(page.action(json!({"action":"navigate"})).is_err());
            assert_eq!(page.action(json!({"action":"cards"})).unwrap(), json!([]));
            assert!(page.action(json!({"action":"scroll"})).is_err());
        });
        let code = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (port, pin) = code.split_once('-').unwrap();
        let addr = format!("127.0.0.1:{port}");
        let connect = |origin: &str, code: &str| {
            let mut req = format!("ws://{addr}/starenvoy/v1/{code}")
                .into_client_request()
                .unwrap();
            req.headers_mut().insert("Origin", origin.parse().unwrap());
            let stream = TcpStream::connect(&addr).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            tungstenite::client(req, stream)
        };
        assert!(connect("https://www.zhipin.com", pin).is_err());
        assert!(connect(ORIGIN, "000000").is_err());
        let (mut client, _) = connect(ORIGIN, pin).unwrap();
        for (id, action) in [(1, "hello"), (2, "cards"), (3, "scroll")] {
            let msg = client.read().unwrap();
            let cmd: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            assert_eq!(cmd["action"], action);
            assert_eq!(cmd["id"], id);
            let reply = match action {
                "hello" => {
                    assert_eq!(cmd["contacts"], 0);
                    assert_eq!(cmd["search"], json!({"query":"Python","city":"101210100"}));
                    assert!(TcpStream::connect(&addr).is_err());
                    json!({"id":id,"data":true})
                }
                "cards" => {
                    client.send(Message::text("ping")).unwrap();
                    json!({"id":id,"data":[]})
                }
                _ => json!({"id":id+1,"data":true}),
            };
            client.send(Message::text(reply.to_string())).unwrap();
        }
        server.join().unwrap();
    }
}
