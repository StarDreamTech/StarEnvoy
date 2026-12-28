#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod archive;
mod assistant;
mod browser;
mod engine;
mod extension;
mod model;
mod personal;
mod requirements;
mod store;

use browser::{Browser, TaskTab};
use engine::{Event, LoginRequired, Run, SearchBlocked};
use model::*;
use personal::Personal;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use store::Store;
use tauri::{Manager, State, ipc::Channel};

type Reply<T> = Result<T, String>;
struct App {
    store: Store,
    cache: Arc<Mutex<store::HistoryCache>>,
    worker: Mutex<Option<Arc<AtomicBool>>>,
    resume: Mutex<Option<TaskTab>>,
}
fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[tauri::command]
fn initial(app: State<App>) -> Reply<Value> {
    let opt = app.store.load().map_err(err)?;
    Ok(json!({
        "revision":assistant::config::revision(&opt),
        "options":opt,
        "cities":CITIES.iter().map(|p|p.0).collect::<Vec<_>>(),
        "experiences":EXP,
        "educations":EDU,
        "job_types":JOB_TYPES.iter().map(|p|p.0).collect::<Vec<_>>(),
        "yupao_salaries":YUPAO_SALARIES.iter().map(|p|p.0).collect::<Vec<_>>(),
        "settlements":SETTLEMENTS.iter().map(|p|p.0).collect::<Vec<_>>(),
        "boss_salaries":BOSS_SALARIES.iter().map(|p|p.0).collect::<Vec<_>>(),
        "scales":SCALES.iter().map(|p|p.0).collect::<Vec<_>>(),
    }))
}

#[tauri::command]
fn preview_salary(options: Options) -> Reply<SalaryPreview> {
    options.salary_preview().map_err(err)
}

#[tauri::command]
fn save(app: State<App>, options: Options, revision: String) -> Reply<String> {
    let _lock = app.store.lock().map_err(err)?;
    assistant::config::check_revision(&app.store, &revision).map_err(err)?;
    app.store.save(&options).map_err(err)?;
    Ok(assistant::config::revision(&options))
}

#[tauri::command]
fn ai_connection(app: State<App>) -> Reply<Value> {
    assistant::desktop_info(&app.store).map_err(err)
}

#[tauri::command]
fn install_skill() -> Reply<PathBuf> {
    assistant::install(None).map_err(err)
}

#[tauri::command]
async fn login(app: State<'_, App>, platform: Platform) -> Reply<()> {
    let store = app.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = store.lock().map_err(err)?;
        let platforms: &[Platform] = if platform == Platform::Both {
            &[Platform::Boss, Platform::Yupao]
        } else {
            std::slice::from_ref(&platform)
        };
        for site in platforms {
            Browser::new(&store.0)
                .and_then(|mut b| b.login(*site))
                .map_err(err)?;
        }
        Ok(())
    })
    .await
    .map_err(err)?
}

#[tauri::command]
fn start(
    handle: tauri::AppHandle,
    app: State<App>,
    mut options: Options,
    use_current: bool,
    events: Channel<Event>,
    revision: String,
) -> Reply<String> {
    options.normalize();
    options.validate().map_err(err)?;
    let lock = app.store.lock().map_err(err)?;
    assistant::config::check_revision(&app.store, &revision).map_err(err)?;
    let mut active = app.worker.lock().map_err(err)?;
    if active.is_some() {
        return Err("任务正在运行".into());
    }
    if use_current
        && (options.auto_contact || options.personal_browser || options.platform == Platform::Both)
    {
        return Err("读取原标签页仅支持专用浏览器采集".into());
    }
    let mut resume = app.resume.lock().map_err(err)?;
    if use_current && resume.is_none() {
        return Err("没有可读取的原标签页，请重新开始采集".into());
    }
    // The recovery run is read-only and must not replace the saved mode.
    if !use_current {
        app.store.save(&options).map_err(err)?;
    }
    let saved = if use_current {
        revision
    } else {
        assistant::config::revision(&options)
    };
    let previous = resume.take().filter(|_| use_current);
    let stop = Arc::new(AtomicBool::new(false));
    *active = Some(stop.clone());
    let store = app.store.clone();
    std::thread::spawn(move || {
        let archive = Mutex::new(archive::Archive::begin(&store, &options).ok());
        if archive.lock().unwrap().is_none() {
            let _ = events.send(Event::Log(
                "无法创建任务归档，请检查数据目录权限和可用空间".into(),
            ));
        }
        let emit = |e| {
            let mut writer = archive.lock().unwrap();
            if let Some(a) = writer.as_mut()
                && a.record(&e).is_err()
            {
                *writer = None;
                let _ = events.send(Event::Log("任务归档写入失败，日志和岗位可能不完整".into()));
            }
            drop(writer);
            let payload = match &e {
                Event::Platform { event, .. } => event.as_ref(),
                ev => ev,
            };
            if matches!(payload, Event::Search(_) | Event::Skipped(..)) {
                return;
            }
            if events.send(e).is_err() {
                stop.store(true, Ordering::SeqCst)
            }
        };
        let mut resume_query = None;
        let result = if options.personal_browser {
            emit(Event::Log("正在连接 Chrome 的星使扩展".into()));
            Personal::pair(&options, &stop, &emit).and_then(|page| {
                if options.platform == Platform::Both {
                    return engine::run_both(
                        page.into_pair(&options)?.map(Ok),
                        &options,
                        &store,
                        &stop,
                        &emit,
                    );
                }
                Run {
                    page,
                    opt: &options,
                    store: &store,
                    stop: &stop,
                    emit: &emit,
                    stats: Default::default(),
                }
                .execute()
            })
        } else if options.platform == Platform::Both {
            emit(Event::Status("正在准备两个独立任务页…".into()));
            // Create tabs in order so a cold start launches just one dedicated browser.
            let tabs = [Browser::new(&store.0), Browser::new(&store.0)];
            engine::run_both(tabs, &options, &store, &stop, &emit)
        } else {
            emit(Event::Status("正在连接专用浏览器…".into()));
            let page = match previous {
                Some(tab) => Browser::reconnect(&store.0, tab),
                None => Browser::new(&store.0),
            };
            page.and_then(|page| {
                let mut run = Run {
                    page,
                    opt: &options,
                    store: &store,
                    stop: &stop,
                    emit: &emit,
                    stats: Default::default(),
                };
                let result = run.execute();
                if run.stats.scanned == 0
                    && result.as_ref().is_err_and(|e| e.is::<SearchBlocked>())
                    && let Ok(mut slot) = handle.state::<App>().resume.lock()
                {
                    let tab = run.page.task_tab();
                    resume_query = tab.query();
                    *slot = Some(tab);
                }
                result
            })
        };
        let login_required = result.as_ref().is_err_and(|e| e.is::<LoginRequired>());
        let (message, error) = match result {
            Ok(s) => (s, false),
            Err(e) if e.to_string() == "用户已停止" => (e.to_string(), false),
            Err(e) => (err(e), true),
        };
        let finished = Event::Finished {
            message,
            error,
            login_required,
            resume_query,
        };
        if let Some(writer) = archive.lock().unwrap().as_mut()
            && writer.record(&finished).is_err()
        {
            let _ = events.send(Event::Log("无法保存任务结束信息".into()));
        }
        drop(lock);
        if let Ok(mut worker) = handle.state::<App>().worker.lock() {
            *worker = None
        }
        let _ = events.send(finished);
    });
    Ok(saved)
}

#[tauri::command]
fn stop(app: State<App>) -> Reply<()> {
    if let Some(flag) = app.worker.lock().map_err(err)?.as_ref() {
        flag.store(true, Ordering::SeqCst)
    }
    Ok(())
}

#[tauri::command]
async fn history(
    app: State<'_, App>,
    page: usize,
    query: String,
    status: String,
) -> Reply<store::HistoryPage> {
    let store = app.store.clone();
    let cache = app.cache.clone();
    tauri::async_runtime::spawn_blocking(move || {
        cache
            .lock()
            .map_err(err)?
            .get(&store, page, &query, &status)
            .map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn import_history(app: State<'_, App>) -> Reply<Option<(usize, usize)>> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("导入旧版沟通记录")
        .add_filter("JSON Lines", &["jsonl"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let store = app.store.clone();
    tauri::async_runtime::spawn_blocking(move || store.import(file.path()).map(Some).map_err(err))
        .await
        .map_err(err)?
}

#[tauri::command]
async fn export(jobs: Vec<Job>) -> Reply<bool> {
    if jobs.is_empty() {
        return Err("当前没有可导出的岗位".into());
    }
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("导出全部岗位字段")
        .set_file_name("StarEnvoy_jobs.csv")
        .add_filter("CSV", &["csv"])
        .save_file()
        .await
    else {
        return Ok(false);
    };
    tauri::async_runtime::spawn_blocking(move || {
        store::export_csv(file.path(), &jobs)
            .map(|_| true)
            .map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
fn open_github() -> Reply<()> {
    open::that(env!("CARGO_PKG_REPOSITORY")).map_err(|e| format!("无法打开星使 GitHub 仓库：{e}"))
}

#[tauri::command]
fn show_folder(app: State<App>) -> Reply<()> {
    open::that(&app.store.0).map_err(err)
}

#[tauri::command]
fn show_extension(app: tauri::AppHandle) -> Reply<()> {
    let folder = extension::prepare(&app.path().app_local_data_dir().map_err(err)?).map_err(err)?;
    open::that(folder).map_err(err)
}
#[tauri::command]
fn open_job(link: String) -> Reply<()> {
    let url = job_url(&link).ok_or("无法打开无效岗位链接")?;
    open::that(url.as_str()).map_err(err)
}

fn data_dir() -> anyhow::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("STARENVOY_DATA_DIR") {
        return Ok(std::path::absolute(dir)?);
    }
    // Development checkouts share the original Python app's project-local data.
    let exe = std::env::current_exe()?;
    if let Some(repo) = exe.ancestors().nth(3)
        && exe.starts_with(repo.join("target"))
        && repo.join("Cargo.toml").is_file()
        && repo.join("main.py").is_file()
    {
        return Ok(repo.join("data"));
    }
    let identifier = include_str!("../tauri.conf.json");
    let cfg: Value = serde_json::from_str(identifier)?;
    Ok(dirs::data_dir()
        .ok_or_else(|| anyhow::anyhow!("找不到应用数据目录"))?
        .join(cfg["identifier"].as_str().expect("Tauri identifier")))
}

fn main() {
    if let Some(origin) = std::env::args().nth(1)
        && origin.starts_with("chrome-extension://")
    {
        if personal::native_host(&origin).is_err() {
            std::process::exit(1);
        }
        return;
    }
    if assistant::dispatch() {
        return;
    }
    tauri::Builder::default()
        .setup(|app| {
            let store = Store::init(data_dir()?)?;
            // Refresh the unpacked extension in place after an application upgrade.
            // The folder button retries and reports errors without blocking dedicated mode.
            if let Ok(dir) = app.path().app_local_data_dir() {
                let _ = extension::prepare(&dir);
            }
            // Register before the extension starts watching on first install.
            // A registration failure is reported by pair() at task start.
            if store.load().is_ok_and(|opt| opt.personal_browser) {
                let _ = personal::register_chrome();
            }
            app.manage(App {
                store,
                worker: Mutex::new(None),
                resume: Mutex::new(None),
                cache: Default::default(),
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                let _ = stop(window.state::<App>());
            }
        })
        .invoke_handler(tauri::generate_handler![
            initial,
            ai_connection,
            install_skill,
            preview_salary,
            save,
            login,
            start,
            stop,
            history,
            import_history,
            export,
            open_job,
            open_github,
            show_folder,
            show_extension
        ])
        .run(tauri::generate_context!())
        .expect("无法启动星使");
}

#[cfg(test)]
mod tests;
