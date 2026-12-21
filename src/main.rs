#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod browser;
mod engine;
mod model;
mod store;

use browser::Browser;
use engine::{Event, LoginRequired, Run};
use model::*;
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
}
fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[tauri::command]
fn initial(app: State<App>) -> Reply<Value> {
    let opt = app.store.load().map_err(err)?;
    Ok(
        json!({"options":opt,"cities":CITIES.iter().map(|p|p.0).collect::<Vec<_>>(),"experiences":EXP,"educations":EDU}),
    )
}

#[tauri::command]
fn save(app: State<App>, options: Options) -> Reply<()> {
    app.store.save(&options).map_err(err)
}

#[tauri::command]
async fn login(app: State<'_, App>) -> Reply<()> {
    let store = app.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = store.lock().map_err(err)?;
        Browser::new(&store.0)
            .and_then(|mut b| b.login())
            .map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
fn start(
    handle: tauri::AppHandle,
    app: State<App>,
    mut options: Options,
    events: Channel<Event>,
) -> Reply<()> {
    options.normalize();
    options.validate().map_err(err)?;
    let lock = app.store.lock().map_err(err)?;
    let mut active = app.worker.lock().map_err(err)?;
    if active.is_some() {
        return Err("任务正在运行".into());
    }
    app.store.save(&options).map_err(err)?;
    let stop = Arc::new(AtomicBool::new(false));
    *active = Some(stop.clone());
    let store = app.store.clone();
    std::thread::spawn(move || {
        let emit = |e| {
            if events.send(e).is_err() {
                stop.store(true, Ordering::SeqCst)
            }
        };
        emit(Event::Status("正在连接专用浏览器…".into()));
        let result = Browser::new(&store.0).and_then(|page| {
            Run {
                page,
                opt: &options,
                store: &store,
                stop: &stop,
                emit: &emit,
                stats: Default::default(),
            }
            .execute()
        });
        let login_required = result.as_ref().is_err_and(|e| e.is::<LoginRequired>());
        let (message, error) = match result {
            Ok(s) => (s, false),
            Err(e) if e.to_string() == "用户已停止" => (e.to_string(), false),
            Err(e) => (err(e), true),
        };
        drop(lock);
        if let Ok(mut worker) = handle.state::<App>().worker.lock() {
            *worker = None
        }
        let _ = events.send(Event::Finished {
            message,
            error,
            login_required,
        });
    });
    Ok(())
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
fn show_folder(app: State<App>) -> Reply<()> {
    open::that(&app.store.0).map_err(err)
}
#[tauri::command]
fn open_job(link: String) -> Reply<()> {
    let url = job_url(&link).ok_or("无法打开无效岗位链接")?;
    open::that(url.as_str()).map_err(err)
}

fn data_dir(app: &tauri::App) -> tauri::Result<PathBuf> {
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
    app.path().app_data_dir()
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let store = Store::init(data_dir(app)?)?;
            app.manage(App {
                store,
                worker: Mutex::new(None),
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
            save,
            login,
            start,
            stop,
            history,
            import_history,
            export,
            open_job,
            show_folder
        ])
        .run(tauri::generate_context!())
        .expect("无法启动星使");
}

#[cfg(test)]
mod tests;
