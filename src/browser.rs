use crate::engine::{LoginRequired, Page};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};
use url::Url;

fn browser_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("STARENVOY_BROWSER").map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    #[cfg(target_os = "macos")]
    let paths = ["Google Chrome", "Chromium", "Microsoft Edge"]
        .map(|n| PathBuf::from(format!("/Applications/{n}.app/Contents/MacOS/{n}")));
    #[cfg(target_os = "windows")]
    let paths = ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .flat_map(|p| {
            [
                r"Google\Chrome\Application\chrome.exe",
                r"Microsoft\Edge\Application\msedge.exe",
            ]
            .map(|exe| Path::new(&p).join(exe))
        });
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let paths = [
        "google-chrome",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
    ]
    .map(|n| Path::new("/usr/bin").join(n));
    paths.into_iter().find(|p| p.is_file())
}

// Only attach to the browser started with this app's dedicated Chromium profile.
// Both the ephemeral port and browser ID have to match, even after a restart.
fn active(agent: &ureq::Agent, dir: &Path) -> Option<u16> {
    let endpoint = fs::read_to_string(dir.join("DevToolsActivePort")).ok()?;
    let mut lines = endpoint.lines();
    let port = lines.next()?.parse::<u16>().ok()?;
    let id = lines.next()?;
    if !id.starts_with("/devtools/browser/") {
        return None;
    }
    let info: Value = agent
        .get(&format!("http://127.0.0.1:{port}/json/version"))
        .call()
        .ok()?
        .into_json()
        .ok()?;
    (info["webSocketDebuggerUrl"].as_str()? == format!("ws://127.0.0.1:{port}{id}")).then_some(port)
}

pub struct Browser {
    socket: WebSocket<TcpStream>,
    id: u64,
    search: Value,
}

impl Browser {
    pub fn new(data: &Path) -> Result<Self> {
        let dir = data.join("browser_user_data");
        fs::create_dir_all(&dir)?;
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(2))
            .build();
        let port = if let Some(p) = active(&agent, &dir) {
            p
        } else {
            let exe = browser_path().context(
                "未找到 Chrome、Chromium 或 Edge，可用 STARENVOY_BROWSER 指定浏览器路径",
            )?;
            let mut process = Command::new(exe)
                .arg(format!("--user-data-dir={}", dir.display()))
                .args([
                    "--remote-debugging-address=127.0.0.1",
                    "--remote-debugging-port=0",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "about:blank",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("无法启动浏览器")?;
            thread::spawn(move || {
                let _ = process.wait();
            });
            let start = Instant::now();
            loop {
                if let Some(p) = active(&agent, &dir) {
                    break p;
                }
                ensure!(
                    start.elapsed() < Duration::from_secs(12),
                    "无法连接专用浏览器，请关闭旧版星使的浏览器窗口后重试"
                );
                thread::sleep(Duration::from_millis(150));
            }
        };
        // Create a fresh tab owned by this run. Never browse the user's existing tabs.
        let tab: Value = agent
            .put(&format!("http://127.0.0.1:{port}/json/new?about:blank"))
            .call()?
            .into_json()?;
        let ws = tab["webSocketDebuggerUrl"]
            .as_str()
            .context("无法创建任务标签页")?;
        ensure!(
            ws.starts_with(&format!("ws://127.0.0.1:{port}/devtools/page/")),
            "浏览器地址不匹配"
        );
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(4)))?;
        let (socket, _) = tungstenite::client(ws, stream).context("无法连接任务标签页")?;
        Ok(Self {
            socket,
            id: 0,
            search: Value::Null,
        })
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let msg = json!({"id":self.id,"method":method,"params":params});
        self.socket.send(Message::Text(msg.to_string().into()))?;
        let now = Instant::now();
        loop {
            ensure!(now.elapsed() < Duration::from_secs(15), "浏览器响应超时");
            let Message::Text(text) = self.socket.read().context("浏览器标签页已关闭或超时")?
            else {
                continue;
            };
            let mut reply: Value = serde_json::from_str(&text)?;
            if reply["id"] != self.id {
                continue;
            }
            if !reply["error"].is_null() {
                bail!("浏览器操作失败：{method}")
            }
            return Ok(reply["result"].take());
        }
    }

    fn eval(&mut self, expression: String) -> Result<Value> {
        let mut reply = self.call(
            "Runtime.evaluate",
            json!({"expression":expression,"returnByValue":true,"timeout":5000}),
        )?;
        ensure!(
            reply["exceptionDetails"].is_null(),
            "无法读取网页，请检查浏览器页面"
        );
        Ok(reply["result"]["value"].take())
    }
    pub fn login(&mut self) -> Result<()> {
        self.call(
            "Page.navigate",
            json!({"url":"https://www.zhipin.com/web/user/?ka=header-login"}),
        )?;
        Ok(())
    }
}

impl Page for Browser {
    fn navigate(&mut self, url: &Url) -> Result<()> {
        self.search = Value::Object(
            url.query_pairs()
                .map(|(k, v)| (k.into_owned(), Value::String(v.into_owned())))
                .collect(),
        );
        let r = self.call("Page.navigate", json!({"url":url.as_str()}))?;
        ensure!(
            r["errorText"].is_null(),
            "无法打开 BOSS 搜索页，请检查网络连接"
        );
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(12) {
            match self.action(json!({"action":"ready"})) {
                Ok(Value::Bool(true)) => return Ok(()),
                Err(e) if e.is::<LoginRequired>() => return Err(e),
                // A redirect can briefly destroy the JavaScript context.
                _ => {}
            }
            thread::sleep(Duration::from_millis(150));
        }
        bail!("等待搜索页加载超时，请检查浏览器")
    }
    fn action(&mut self, mut request: Value) -> Result<Value> {
        request["search"] = self.search.clone();
        let mut response = self.eval(format!("({}\n)({request})", include_str!("page.js")))?;
        if response["error"] == "login_required" {
            bail!(LoginRequired)
        }
        if let Some(e) = response["error"].as_str() {
            bail!("{e}")
        }
        ensure!(response.get("data").is_some(), "网页未返回结果");
        Ok(response["data"].take())
    }
}
