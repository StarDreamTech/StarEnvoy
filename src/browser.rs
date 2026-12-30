use crate::engine::{LoginRequired, Page, SearchBlocked};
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

#[derive(Debug)]
struct ContextChanged;
impl std::fmt::Display for ContextChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("页面正在跳转，当前操作已中断")
    }
}
impl std::error::Error for ContextChanged {}

// Keep only our own task tab in memory. Never enumerate other browser tabs.
#[derive(Clone)]
pub struct TaskTab {
    port: u16,
    ws: String,
    search: Option<Url>,
}

impl TaskTab {
    pub fn query(&self) -> Option<String> {
        let url = self.search.as_ref()?;
        if crate::model::is_recommendation(url) {
            return Some(crate::model::BOSS_RECOMMEND.into());
        }
        url.query_pairs()
            .find(|(k, _)| k == "query")
            .map(|(_, v)| v.into_owned())
    }
}

#[derive(Default)]
struct SecurityVisits(usize);

impl SecurityVisits {
    fn observe(&mut self, event: &Value) {
        if event["method"] != "Page.frameNavigated" {
            return;
        }
        let frame = &event["params"]["frame"];
        if frame["parentId"].is_null()
            && let Some(url) = frame["url"].as_str().and_then(|s| Url::parse(s).ok())
            && url.scheme() == "https"
            && matches!(url.host_str(), Some("www.zhipin.com" | "zhipin.com"))
            && url.port().is_none()
            && matches!(
                url.path(),
                "/web/passport/zp/security.html" | "/web/common/security-check.html"
            )
        {
            self.0 += 1;
        }
    }
    fn check(&self) -> Result<()> {
        if self.0 >= 3 {
            bail!(SearchBlocked(format!(
                "已进入 BOSS 安全检查页 {} 次，未加载岗位列表，已停止采集。",
                self.0
            )))
        }
        Ok(())
    }
}

pub struct Browser {
    socket: WebSocket<TcpStream>,
    id: u64,
    tab: TaskTab,
    security: SecurityVisits,
    yupao_filters: Value,
}

impl Browser {
    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(2))
            .build()
    }

    pub fn new(data: &Path) -> Result<Self> {
        let dir = data.join("browser_user_data");
        fs::create_dir_all(&dir)?;
        let agent = Self::agent();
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
        Self::connect(TaskTab {
            port,
            ws: ws.to_owned(),
            search: None,
        })
    }

    pub fn task_tab(&self) -> TaskTab {
        self.tab.clone()
    }

    pub fn reconnect(data: &Path, tab: TaskTab) -> Result<Self> {
        ensure!(
            tab.search.is_some()
                && active(&Self::agent(), &data.join("browser_user_data")) == Some(tab.port),
            "原浏览器已关闭或变更，请重新开始采集"
        );
        Self::connect(tab).map_err(|_| anyhow::anyhow!("无法连接原标签页，请重新开始采集"))
    }

    fn connect(tab: TaskTab) -> Result<Self> {
        let port = tab.port;
        let ws = tab.ws.as_str();
        ensure!(
            ws.starts_with(&format!("ws://127.0.0.1:{port}/devtools/page/")),
            "浏览器地址不匹配"
        );
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(4)))?;
        let (socket, _) = tungstenite::client(ws, stream).context("无法连接任务标签页")?;
        let mut browser = Self {
            socket,
            id: 0,
            tab,
            security: SecurityVisits::default(),
            yupao_filters: Value::Null,
        };
        browser.call("Page.enable", json!({}))?;
        Ok(browser)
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
                self.security.observe(&reply);
                continue;
            }
            if method == "Runtime.evaluate"
                && let Some(message) = reply["error"]["message"].as_str()
                && (message.contains("Execution context was destroyed")
                    || message.contains("Cannot find context"))
            {
                bail!(ContextChanged)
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
            json!({"expression":expression,"returnByValue":true,"awaitPromise":true,"timeout":5000}),
        )?;
        ensure!(
            reply["exceptionDetails"].is_null(),
            "无法读取网页，请检查浏览器页面"
        );
        Ok(reply["result"]["value"].take())
    }
    pub fn login(&mut self, platform: crate::model::Platform) -> Result<()> {
        self.call("Page.navigate", json!({"url":platform.login_url()}))?;
        Ok(())
    }
}

impl Page for Browser {
    fn configure(&mut self, opt: &crate::model::Options) {
        self.yupao_filters = opt.yupao_filters();
    }
    fn current_search(&self) -> Option<&Url> {
        self.tab.search.as_ref()
    }
    fn navigate(&mut self, url: &Url) -> Result<()> {
        self.security = SecurityVisits::default();
        self.tab.search = Some(url.clone());
        let r = self.call("Page.navigate", json!({"url":url.as_str()}))?;
        ensure!(
            r["errorText"].is_null(),
            "无法打开招聘搜索页，请检查网络连接"
        );
        // A navigation may commit several documents. Run waits for the requested list.
        Ok(())
    }
    fn action(&mut self, mut request: Value) -> Result<Value> {
        let url = self.tab.search.as_ref().context("尚未指定搜索条件")?;
        request["search"] = Value::Object(
            url.query_pairs()
                .map(|(k, v)| (k.into_owned(), Value::String(v.into_owned())))
                .collect(),
        );
        let opening = request["action"] == "cards" && request["opening"] == true;
        let script = if url.origin().ascii_serialization() == crate::model::Platform::Yupao.origin()
        {
            request["search"] = json!({"query":request["search"]["keywords"], "path":url.path(),"native":self.yupao_filters});
            include_str!("yupao.js")
        } else {
            if crate::model::is_recommendation(url) {
                let city = crate::model::CITIES
                    .iter()
                    .find(|(_, code)| request["search"]["city"] == *code)
                    .context("推荐任务缺少有效城市")?
                    .0;
                request["search"]["recommend"] = json!(true);
                request["search"]["cityName"] = json!(city);
            }
            include_str!("page.js")
        };
        let response = match self.eval(format!("({script}\n)({request})")) {
            Err(e) if e.is::<ContextChanged>() && opening => {
                json!({"data":"redirect"})
            }
            other => other?,
        };
        if opening && response["error"].is_null() && !response["data"].is_array() {
            self.security.check()?;
        }
        page_result(response)
    }
}

pub fn page_result(mut response: Value) -> Result<Value> {
    if response["error"] == "login_required" {
        bail!(LoginRequired)
    }
    if response["error"] == "verification_required" {
        bail!(SearchBlocked(
            "出现安全验证或访问限制，已停止任务，请在浏览器中检查。".into()
        ))
    }
    if let Some(e) = response["error"].as_str() {
        bail!("{e}")
    }
    ensure!(response.get("data").is_some(), "网页未返回结果");
    Ok(response["data"].take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_visits_count_only_committed_top_level_boss_checks() {
        let mut visits = SecurityVisits::default();
        let event =
            |url: &str| json!({"method":"Page.frameNavigated","params":{"frame":{"url":url}}});
        let check = event("https://www.zhipin.com/web/passport/zp/security.html?from=test");
        let mut child = check.clone();
        child["params"]["frame"]["parentId"] = json!("parent");
        let mut requested = check.clone();
        requested["method"] = json!("Page.frameRequestedNavigation");
        visits.observe(&child);
        visits.observe(&requested);
        for url in [
            "http://www.zhipin.com/web/passport/zp/security.html",
            "https://www.zhipin.com:8443/web/passport/zp/security.html",
            "https://www.zhipin.com.invalid/web/passport/zp/security.html",
            "https://www.zhipin.com/web/geek/jobs?from=/web/passport/zp/security.html",
        ] {
            visits.observe(&event(url));
        }
        assert_eq!(visits.0, 0);
        visits.observe(&check);
        assert!(visits.check().is_ok());
        visits.observe(&event("https://zhipin.com/web/common/security-check.html"));
        assert!(visits.check().is_ok());
        visits.observe(&check);
        let err = visits.check().unwrap_err();
        assert!(err.is::<SearchBlocked>());
        assert!(err.to_string().contains("3 次"));
        assert!(!err.to_string().contains("from="));
    }
}
