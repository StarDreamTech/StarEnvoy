// Chrome launches the same executable in native-messaging mode. Only the
// desktop starts tasks. The browser never needs a port, PIN or a profile path.
use crate::{
    browser::page_result,
    engine::{Event, Page},
    model::{Options, Platform},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use url::Url;

const ORIGIN: &str = "chrome-extension://hiciejiidpnfmjalfldpbnjblgcccobe/";
const HOST: &str = "com.stardreamfly.starenvoy";
const WAIT: Duration = Duration::from_secs(180);
const MAX_SIZE: usize = 1024 * 1024;
const WATCH_INTERVAL: Duration = Duration::from_millis(300);

fn home() -> Result<PathBuf> {
    std::env::home_dir().context("找不到用户目录")
}

fn bridge_dir() -> Result<PathBuf> {
    Ok(home()?.join(".starenvoy"))
}

fn register(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(
        &mut file,
        &json!({
            "name": HOST, "description":"StarEnvoy desktop", "type":"stdio",
            "path":std::env::current_exe()?, "allowed_origins":[ORIGIN]
        }),
    )?;
    let path = dir.join(format!("{HOST}.json"));
    file.persist(&path)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let status = std::process::Command::new("reg")
            .args([
                "add",
                &format!(r"HKCU\Software\Google\Chrome\NativeMessagingHosts\{HOST}"),
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
            ])
            .arg(path)
            .arg("/f")
            .creation_flags(0x08000000)
            .status()?;
        ensure!(status.success(), "无法注册星使浏览器助手");
    }
    Ok(())
}

pub fn register_chrome() -> Result<()> {
    #[cfg(target_os = "macos")]
    let dir = home()?.join("Library/Application Support/Google/Chrome/NativeMessagingHosts");
    #[cfg(all(unix, not(target_os = "macos")))]
    let dir = home()?.join(".config/google-chrome/NativeMessagingHosts");
    #[cfg(windows)]
    let dir = bridge_dir()?;
    register(&dir)
}

fn write_frame(mut out: impl Write, value: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= MAX_SIZE, "发给扩展的岗位内容过长");
    out.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}

fn read_frame(mut input: impl Read) -> Result<Value> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let size = u32::from_ne_bytes(size) as usize;
    ensure!((1..=4 * MAX_SIZE).contains(&size), "扩展回复长度异常");
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

// A private, temporary rendezvous file lets the native host discover only
// this user's pending task. No HTTP/WebSocket endpoint is exposed to websites.
fn connect(dir: &Path) -> Result<TcpStream> {
    let data = fs::read(dir.join("pending"))?;
    ensure!(data.len() == 34, "任务已过期");
    let port = u16::from_be_bytes([data[0], data[1]]);
    let mut stream =
        TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(2))?;
    stream.write_all(&data[2..])?;
    Ok(stream)
}

// Chrome starts the helper. One idle notification buys a bounded wait;
// a closed browser pipe prevents another wait and releases the helper.
fn wait_for_task(dir: &Path, mut input: impl Read, mut output: impl Write) -> Result<TcpStream> {
    loop {
        if let Ok(stream) = connect(dir) {
            return Ok(stream);
        }
        write_frame(
            &mut output,
            &json!({"action":"idle","version":env!("CARGO_PKG_VERSION")}),
        )?;
        let request = read_frame(&mut input)?;
        ensure!(request == json!({"action":"watch"}), "无效的等待请求");
        for _ in 0..16 {
            thread::sleep(WATCH_INTERVAL);
            if dir.join("pending").is_file() {
                break;
            }
        }
    }
}

pub fn native_host(origin: &str) -> Result<()> {
    ensure!(origin == ORIGIN, "扩展来源不匹配");
    let mut stream = wait_for_task(&bridge_dir()?, io::stdin().lock(), io::stdout().lock())?;
    let mut replies = stream.try_clone()?;
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut replies);
        let _ = replies.shutdown(Shutdown::Both);
    });
    // Flush every frame explicitly, even when stdout is a buffered pipe.
    let mut out = io::stdout().lock();
    loop {
        match read_frame(&mut stream) {
            Ok(command) => write_frame(&mut out, &command)?,
            Err(e)
                if e.downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == ErrorKind::UnexpectedEof) =>
            {
                return Ok(());
            }
            Err(e) => return Err(e),
        }
    }
}

// The native host forwards a single ordered stream. Lock only one round
// trip, never the whole search, delay, receipt loop or platform lifetime.
struct Connection {
    socket: TcpStream,
    id: u64,
    failed: bool,
    _lock: File,
}
pub struct Personal<'a> {
    bridge: Arc<Mutex<Connection>>,
    stop: &'a AtomicBool,
    route: Option<Platform>,
    contact: bool,
    urls: std::iter::Enumerate<std::vec::IntoIter<(String, Url)>>,
}

impl<'a> Personal<'a> {
    pub fn pair(opt: &Options, stop: &'a AtomicBool, emit: &dyn Fn(Event)) -> Result<Self> {
        Self::listen(&bridge_dir()?, opt, stop, emit, register_chrome)
    }

    fn listen(
        dir: &Path,
        opt: &Options,
        stop: &'a AtomicBool,
        emit: &dyn Fn(Event),
        register_host: impl FnOnce() -> Result<()>,
    ) -> Result<Self> {
        let both = opt.platform == Platform::Both;
        let urls = if both {
            opt.on(Platform::Boss).urls()?
        } else {
            opt.urls()?
        };
        fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        let lock = File::create(dir.join("bridge.lock"))?;
        lock.try_lock()
            .context("另一个星使任务正在使用常用浏览器")?;
        register_host().context("无法注册 Chrome 本机助手，请检查目录权限")?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let secret = rand::random::<[u8; 32]>();
        let mut tmp = NamedTempFile::new_in(dir)?;
        tmp.write_all(&listener.local_addr()?.port().to_be_bytes())?;
        tmp.write_all(&secret)?;
        tmp.persist(dir.join("pending"))?;
        // Keep the named file guard alive until authorized, stopped or timed out.
        let pending = tempfile::TempPath::try_from_path(dir.join("pending"))?;
        let filters: serde_json::Map<String, Value> = opt
            .boss_filter_params()
            .into_iter()
            .map(|(k, v)| (k.to_owned(), Value::String(v)))
            .collect();
        let mut hello = json!({"action":"hello","id":1,"version":env!("CARGO_PKG_VERSION"),"desktopStart":true,
            "queries":opt.search_words(),
            "platform":opt.platform,"city":opt.city_code(),"cityName":opt.city,"passes":opt.search_passes(),
            "filters":filters,
            "contacts":if opt.auto_contact {opt.max_contacts} else {0},"interval":opt.contact_interval});
        if opt.platform != Platform::Yupao {
            hello["bossSource"] = json!(opt.boss_source);
        }
        if opt.platform != Platform::Boss && opt.use_yupao_filters {
            hello["yupaoFilters"] = opt.yupao_filters();
        }
        if both {
            hello["yupaoCity"] = json!(opt.on(Platform::Yupao).city_code());
        }
        emit(Event::Pairing);
        let start = Instant::now();
        let check = || -> Result<()> {
            ensure!(!stop.load(Ordering::SeqCst), "用户已停止");
            ensure!(
                start.elapsed() < WAIT,
                "连接或确认超时，请检查 Chrome 中的星使扩展是否已启用并更新到 {}，再重新开始任务",
                env!("CARGO_PKG_VERSION")
            );
            Ok(())
        };
        let socket = 'accept: loop {
            check()?;
            let mut socket = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(75));
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            socket.set_nonblocking(false)?;
            socket.set_read_timeout(Some(Duration::from_secs(2)))?;
            socket.set_write_timeout(Some(Duration::from_secs(3)))?;
            socket.set_nodelay(true)?;
            let mut proof = [0; 32];
            if socket.read_exact(&mut proof).is_err() || proof != secret {
                continue;
            }
            if write_frame(&socket, &hello).is_err() {
                continue;
            }
            let mut manual = false;
            loop {
                check()?;
                socket.set_read_timeout(Some(Duration::from_millis(150)))?;
                match socket.peek(&mut [0]) {
                    Ok(0) if !manual => continue 'accept,
                    Ok(0) => bail!("扩展已断开，本次确认已取消"),
                    Ok(_) => (),
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                }
                socket.set_read_timeout(Some(Duration::from_secs(3)))?;
                let reply = read_frame(&socket).context("未收到完整授权")?;
                check()?;
                if !manual && reply == json!({"id":1,"manual":true}) {
                    manual = true;
                    emit(Event::ManualApproval);
                    emit(Event::Log(
                        "自动接手已关闭，请在 Chrome 的星使扩展确认本次任务".into(),
                    ));
                    continue;
                }
                ensure!(
                    reply["id"] == 1 && page_result(reply)? == true,
                    "扩展未授权本次操作"
                );
                break 'accept socket;
            }
        };
        drop(pending);
        drop(listener);
        socket.set_read_timeout(Some(Duration::from_secs(10)))?;
        emit(Event::Status("扩展已接手，正在新建独立搜索页…".into()));
        Ok(Self {
            bridge: Arc::new(Mutex::new(Connection {
                socket,
                id: 1,
                failed: false,
                _lock: lock,
            })),
            stop,
            route: both.then_some(Platform::Boss),
            contact: opt.auto_contact,
            urls: (0..opt.search_passes())
                .flat_map(|_| urls.iter().cloned())
                .collect::<Vec<_>>()
                .into_iter()
                .enumerate(),
        })
    }

    pub fn into_pair(self, opt: &Options) -> Result<[Self; 2]> {
        ensure!(
            self.route == Some(Platform::Boss) && opt.platform == Platform::Both,
            "未授权双平台"
        );
        let urls = opt.on(Platform::Yupao).urls()?;
        let fish = Self {
            bridge: self.bridge.clone(),
            stop: self.stop,
            route: Some(Platform::Yupao),
            contact: self.contact,
            urls: (0..opt.search_passes())
                .flat_map(|_| urls.iter().cloned())
                .collect::<Vec<_>>()
                .into_iter()
                .enumerate(),
        };
        Ok([self, fish])
    }

    fn exchange(&mut self, mut command: Value) -> Result<Value> {
        let mut bridge = self
            .bridge
            .lock()
            .map_err(|_| anyhow::anyhow!("浏览器连接不可用"))?;
        if self.stop.load(Ordering::SeqCst) && command["action"] != "outcome" {
            if command["action"] == "contact" {
                return Ok(json!("changed"));
            }
            bail!("用户已停止");
        }
        if let Some(route) = self.route {
            command["platform"] = json!(route);
        }
        let reply = bridge.request(command);
        if reply.is_err() {
            // A broken or out-of-sequence stream cannot safely accept further commands.
            bridge.failed = true;
        }
        page_result(reply?)
    }
}

impl Connection {
    fn request(&mut self, mut command: Value) -> Result<Value> {
        ensure!(!self.failed, "浏览器连接已中止");
        self.id += 1;
        command["id"] = json!(self.id);
        write_frame(&self.socket, &command).context("与常用浏览器的连接已断开")?;
        let reply =
            read_frame(&self.socket).context("扩展未响应或已断开，请检查任务页和扩展状态")?;
        ensure!(reply["id"] == self.id, "扩展回复顺序异常，已停止任务");
        Ok(reply)
    }
}

impl Page for Personal<'_> {
    fn navigate(&mut self, url: &Url) -> Result<()> {
        // A word may have exhausted its scroll budget in a prior pass.
        let (index, _) = self
            .urls
            .find(|(_, (_, expected))| expected == url)
            .context("没有更多已授权的搜索词")?;
        ensure!(
            self.exchange(json!({"action":"search","index":index}))? == true,
            "无法创建搜索任务页"
        );
        Ok(())
    }

    fn action(&mut self, command: Value) -> Result<Value> {
        match command["action"].as_str() {
            Some("cards" | "scroll" | "select" | "detail") => (),
            Some("contact" | "outcome") if self.contact => (),
            _ => bail!("本次任务没有授权该操作"),
        }
        self.exchange(command)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = write_frame(&self.socket, &json!({"action":"done","id":self.id+1}));
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn cancel_and_invalid_origin_cannot_start_a_task() {
        assert!(native_host("chrome-extension://wrong/").is_err());
        let dir = tempfile::tempdir().unwrap();
        let stop = AtomicBool::new(false);
        let result = Personal::listen(
            dir.path(),
            &Options::default(),
            &stop,
            &|event| {
                if matches!(event, Event::Pairing) {
                    stop.store(true, Ordering::SeqCst);
                }
            },
            || Ok(()),
        );
        assert_eq!(result.err().unwrap().to_string(), "用户已停止");
        assert!(connect(dir.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn idle_helper_waits_for_a_new_task_and_forwards_only_that_connection() {
        let dir = tempfile::tempdir().unwrap();
        let mut idle = vec![];
        assert!(wait_for_task(dir.path(), io::empty(), &mut idle).is_err());
        assert_eq!(read_frame(&idle[..]).unwrap()["action"], "idle");
        let path = dir.path().to_owned();
        let (mut input, mut peer) = std::os::unix::net::UnixStream::pair().unwrap();
        let mut response = input.try_clone().unwrap();
        let host = thread::spawn(move || wait_for_task(&path, &mut input, &mut response).unwrap());
        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        assert_eq!(read_frame(&mut peer).unwrap()["action"], "idle");
        let (tx, rx) = mpsc::channel();
        let path = dir.path().to_owned();
        let server = thread::spawn(move || {
            Personal::listen(
                &path,
                &Options::default(),
                &AtomicBool::new(false),
                &|event| match event {
                    Event::Pairing => tx.send("ready").unwrap(),
                    Event::ManualApproval => tx.send("manual").unwrap(),
                    _ => (),
                },
                || Ok(()),
            )
            .map(drop)
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), "ready");
        write_frame(&mut peer, &json!({"action":"watch"})).unwrap();
        let mut socket = host.join().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let hello = read_frame(&mut socket).unwrap();
        assert_eq!(hello["desktopStart"], true);
        write_frame(&socket, &json!({"id":1,"manual":true})).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), "manual");
        assert!(!server.is_finished());
        drop(socket);
        assert!(server.join().unwrap().is_err());
        assert!(!dir.path().join("pending").exists());
    }

    #[test]
    fn native_frames_reject_oversize_and_truncation() {
        assert!(read_frame(&u32::MAX.to_ne_bytes()[..]).is_err());
        assert!(read_frame(&[1u8, 0, 0, 0][..]).is_err());
        assert!(write_frame(Vec::new(), &json!("a".repeat(MAX_SIZE))).is_err());
    }

    #[test]
    fn authorization_is_one_shot_and_commands_follow_the_search_plan() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let path = dir.path().to_owned();
        let server = thread::spawn(move || {
            let opt = Options {
                auto_contact: false,
                ..Options::default()
            };
            let stop = AtomicBool::new(false);
            let mut page = Personal::listen(
                &path,
                &opt,
                &stop,
                &|event| {
                    if matches!(event, Event::Pairing) {
                        tx.send(()).unwrap();
                    }
                },
                || Ok(()),
            )
            .unwrap();
            assert!(page.action(json!({"action":"contact"})).is_err());
            assert!(page.action(json!({"action":"navigate"})).is_err());
            page.navigate(&opt.urls().unwrap()[0].1).unwrap();
            assert_eq!(page.action(json!({"action":"cards"})).unwrap(), json!([]));
            assert!(page.action(json!({"action":"scroll"})).is_err());
        });
        rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let mut first = connect(dir.path()).unwrap();
        assert_eq!(read_frame(&mut first).unwrap()["id"], 1);
        drop(first);
        let mut socket = connect(dir.path()).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        for (id, action) in [
            (1, "hello"),
            (2, "search"),
            (3, "cards"),
            (4, "scroll"),
            (5, "done"),
        ] {
            let cmd = read_frame(&mut socket).unwrap();
            assert_eq!(cmd["action"], action);
            assert_eq!(cmd["id"], id);
            if action == "hello" {
                assert_eq!(cmd["queries"], json!(["Python", "全栈", "Python后端"]));
                assert_eq!(cmd["contacts"], 0);
                assert_eq!(cmd["desktopStart"], true);
                assert_eq!(
                    cmd["filters"],
                    json!({
                        "experience": "101,108,102,103,104",
                        "degree": "209,208,206,202,203"
                    })
                );
            } else {
                assert!(connect(dir.path()).is_err());
            }
            if action == "done" {
                break;
            }
            let data = if action == "cards" {
                json!([])
            } else {
                json!(true)
            };
            write_frame(
                &socket,
                &json!({"id": if action=="scroll" {999} else {id},"data":data}),
            )
            .unwrap();
        }
        server.join().unwrap();
    }
}

#[cfg(test)]
#[test]
fn one_bridge_routes_two_plans_and_disconnects_after_both_finish() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_owned();
    let (tx, rx) = std::sync::mpsc::channel();
    let server = thread::spawn(move || {
        let opt = Options {
            platform: Platform::Both,
            boss_source: crate::model::BossSource::Recommend,
            city: "上海".into(),
            auto_contact: false,
            ..Options::default()
        };
        let stop = AtomicBool::new(false);
        let page = Personal::listen(
            &dir,
            &opt,
            &stop,
            &|e| {
                if matches!(e, Event::Pairing) {
                    tx.send(()).unwrap()
                }
            },
            || Ok(()),
        )
        .unwrap();
        let [mut boss, mut fish] = page.into_pair(&opt).unwrap();
        boss.navigate(&opt.on(Platform::Boss).urls().unwrap()[0].1)
            .unwrap();
        fish.navigate(&opt.on(Platform::Yupao).urls().unwrap()[0].1)
            .unwrap();
        assert!(
            boss.action(json!({"action":"cards"}))
                .unwrap_err()
                .is::<crate::engine::LoginRequired>()
        );
        drop(boss);
        assert_eq!(fish.action(json!({"action":"cards"})).unwrap(), json!([]));
        assert!(fish.action(json!({"action":"contact"})).is_err());
    });
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut socket = connect(tmp.path()).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let hello = read_frame(&mut socket).unwrap();
    assert_eq!(hello["platform"], "both");
    assert_eq!(hello["bossSource"], "recommend");
    assert_eq!(hello["queries"], json!(["Python", "全栈", "Python后端"]));
    assert_eq!(hello["city"], "101020100");
    assert_eq!(hello["yupaoCity"], "25");
    assert_eq!(hello["contacts"], 0);
    write_frame(&socket, &json!({"id":1,"data":true})).unwrap();
    for (i, (platform, action)) in [
        ("boss", "search"),
        ("yupao", "search"),
        ("boss", "cards"),
        ("yupao", "cards"),
    ]
    .into_iter()
    .enumerate()
    {
        let msg = read_frame(&mut socket).unwrap();
        let id = i + 2;
        assert_eq!(msg["id"], id);
        assert_eq!(msg["action"], action);
        assert_eq!(msg["platform"], platform);
        let reply = match i {
            2 => json!({"id":id,"error":"login_required"}),
            3 => json!({"id":id,"data":[]}),
            _ => json!({"id":id,"data":true}),
        };
        write_frame(&socket, &reply).unwrap();
    }
    assert_eq!(read_frame(&mut socket).unwrap()["action"], "done");
    server.join().unwrap();
}
