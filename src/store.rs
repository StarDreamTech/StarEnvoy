use crate::model::*;
use anyhow::{Context, Result, ensure};
use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub recorded_at: String,
    #[serde(default)]
    pub contacted_at: Option<String>,
    #[serde(flatten)]
    pub job: Job,
    #[serde(default)]
    pub search: Value,
}

impl Record {
    pub fn new(job: &Job, opt: &Options) -> Self {
        let now = Local::now().to_rfc3339_opts(SecondsFormat::Secs, false);
        Self {
            contacted_at: (job.status == NEW).then(|| now.clone()),
            recorded_at: now,
            job: job.clone(),
            search: json!(opt),
        }
    }
    fn identity(&self) -> (String, String, String) {
        (
            self.recorded_at.clone(),
            self.job.key(),
            self.job.status.clone(),
        )
    }
}

#[derive(Default, Serialize)]
pub struct History {
    pub records: Vec<Record>,
    pub invalid: usize,
}

// Keep the parsed file in Rust. Long descriptions cross the IPC boundary
// only for the current page, even when the user filters years of records.
#[derive(Default)]
pub struct HistoryCache {
    stamp: Option<(u64, std::time::SystemTime)>,
    history: History,
}

#[derive(Serialize)]
pub struct HistoryPage {
    pub records: Vec<Record>,
    pub page: usize,
    pub total: usize,
    pub invalid: usize,
}

impl HistoryCache {
    pub fn get(
        &mut self,
        store: &Store,
        page: usize,
        query: &str,
        status: &str,
    ) -> Result<HistoryPage> {
        let stamp = match fs::metadata(store.path()) {
            Ok(m) => Some((m.len(), m.modified()?)),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        if self.stamp != stamp {
            self.history = store.history()?;
            self.stamp = stamp;
        }
        let q = query.trim().to_lowercase();
        let filtered: Vec<_> = self
            .history
            .records
            .iter()
            .filter(|r| {
                r.job.status.contains(status)
                    && (q.is_empty()
                        || [&r.job.title, &r.job.company, &r.job.hr.name]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&q)))
            })
            .collect();
        const SIZE: usize = 50;
        let total = filtered.len();
        let page = page.clamp(1, total.div_ceil(SIZE).max(1));
        let records = filtered
            .into_iter()
            .skip((page - 1) * SIZE)
            .take(SIZE)
            .cloned()
            .collect();
        Ok(HistoryPage {
            records,
            total,
            page,
            invalid: self.history.invalid,
        })
    }
}

// Both platform threads share one JSONL. Never expose a partial line to the
// other worker when it reads the initial deduplication set.
static HISTORY_IO: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn scan(path: &Path, mut visit: impl FnMut(Record)) -> Result<usize> {
    let _guard = HISTORY_IO.lock().unwrap_or_else(|e| e.into_inner());
    let f = match File::open(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(0),
        res => res.context("无法打开沟通记录")?,
    };
    let mut invalid = 0;
    for line in BufReader::new(f).lines() {
        let line = line?;
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<Record>(line) {
            Ok(mut r) if !r.job.title.is_empty() => {
                r.job.link = job_url(&r.job.link).map(|u| u.into()).unwrap_or_default();
                visit(r)
            }
            _ => invalid += 1,
        }
    }
    Ok(invalid)
}

#[derive(Clone)]
pub struct Store(pub PathBuf);

impl Store {
    pub fn init(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    pub fn lock(&self) -> Result<File> {
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.join("run.lock"))?;
        f.try_lock()
            .context("已有星使任务正在运行，请等待任务结束")?;
        Ok(f)
    }
    pub fn path(&self) -> PathBuf {
        self.0.join("contact_history.jsonl")
    }

    fn write_json(&self, name: &str, value: &impl Serialize) -> Result<()> {
        let mut tmp = NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer_pretty(&mut tmp, value)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.0.join(name))?;
        Ok(())
    }

    pub fn save(&self, opt: &Options) -> Result<()> {
        self.write_json("settings.json", opt)
    }
    pub fn load(&self) -> Result<Options> {
        let path = self.0.join("settings.json");
        let mut opt: Options = if path.try_exists()? {
            serde_json::from_reader(File::open(path)?)
                .context("无法读取设置，请检查 settings.json")?
        } else {
            #[cfg(target_os = "macos")]
            {
                legacy_settings().unwrap_or_default()
            }
            #[cfg(not(target_os = "macos"))]
            {
                Options::default()
            }
        };
        opt.normalize_limits();
        Ok(opt)
    }

    pub fn history(&self) -> Result<History> {
        let mut out = History::default();
        out.invalid = scan(&self.path(), |r| out.records.push(r))?;
        out.records.reverse();
        // Local and imported logs can have overlapping dates.
        out.records
            .sort_by(|a, b| b.recorded_at.cmp(&a.recorded_at));
        Ok(out)
    }

    pub fn contacted(&self) -> Result<(HashSet<String>, usize)> {
        let mut seen = HashSet::new();
        let invalid = scan(&self.path(), |r| {
            if matches!(r.job.status.as_str(), NEW | OLD | UNKNOWN) {
                seen.insert(r.job.key());
            }
        })?;
        Ok((seen, invalid))
    }

    pub fn append(&self, r: &Record) -> Result<()> {
        let _guard = HISTORY_IO.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(self.path())
            .context("无法写入沟通记录")?;
        if f.metadata()?.len() > 0 {
            f.seek(SeekFrom::End(-1))?;
            let mut end = [0];
            f.read_exact(&mut end)?;
            if end[0] != b'\n' {
                f.write_all(b"\n")?;
            }
        }
        let mut line = serde_json::to_vec(r)?;
        line.push(b'\n');
        f.write_all(&line)?;
        f.sync_data()?;
        Ok(())
    }

    pub fn import(&self, path: &Path) -> Result<(usize, usize)> {
        let _lock = self.lock()?;
        ensure!(
            path.is_file() && path.extension().is_some_and(|s| s == "jsonl"),
            "请选择旧版 contact_history.jsonl"
        );
        let mut ids = HashSet::new();
        scan(&self.path(), |r| {
            ids.insert(r.identity());
        })?;
        let mut add = vec![];
        let invalid = scan(path, |r| {
            if ids.insert(r.identity()) {
                add.push(r)
            }
        })?;
        for r in &add {
            self.append(r)?;
        }
        Ok((add.len(), invalid))
    }

    fn pending(platform: Platform) -> &'static str {
        // Keep the legacy pending.json (including previous Yupao attempts)
        // recoverable even when upgrading directly into dual mode.
        match platform {
            Platform::Boss => "pending.json",
            Platform::Yupao => "pending-yupao.json",
            Platform::Both => unreachable!("pending intent requires a single platform"),
        }
    }

    // Persist intent before the irreversible click. A crash must never trigger an automatic retry.
    pub fn begin_contact(&self, job: &Job, opt: &Options) -> Result<()> {
        let mut r = Record::new(job, opt);
        r.job.status = UNKNOWN.into();
        self.write_json(Self::pending(opt.platform), &r)
    }
    pub fn finish_contact(&self, platform: Platform, result: Option<&Record>) -> Result<()> {
        if let Some(r) = result {
            self.append(r)?;
        }
        fs::remove_file(self.0.join(Self::pending(platform)))?;
        Ok(())
    }
    pub fn recover(&self) -> Result<bool> {
        let boss = self.recover_one(Platform::Boss)?;
        let yupao = self.recover_one(Platform::Yupao)?;
        Ok(boss || yupao)
    }
    fn recover_one(&self, platform: Platform) -> Result<bool> {
        let path = self.0.join(Self::pending(platform));
        if !path.try_exists()? {
            return Ok(false);
        }
        let pending: Record = serde_json::from_reader(File::open(path)?)?;
        let found = self.contacted()?.0.contains(&pending.job.key());
        self.finish_contact(platform, (!found).then_some(&pending))?;
        Ok(!found)
    }
}

#[cfg(target_os = "macos")]
fn legacy_settings() -> Option<Options> {
    let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/Preferences");
    for name in ["com.StarDreamTech.StarEnvoy", "com.BossPilot.BossPilot"] {
        let Ok(dict) = plist::from_file::<_, plist::Dictionary>(dir.join(format!("{name}.plist")))
        else {
            continue;
        };
        let mut dst = json!(Options::default());
        for (key, val) in dict {
            let Some(key) = key
                .strip_prefix("filters.")
                .or_else(|| key.strip_prefix("filters/"))
            else {
                continue;
            };
            let field = match key {
                "keywords" => "title_keywords",
                "salary" => "salary_k",
                "education" => "educations",
                "experience" => "experiences",
                _ => key,
            };
            if dst.get(field).is_none() {
                continue;
            }
            let value = json!(val);
            dst[field] = match (field, value.as_str()) {
                (
                    "title_keywords" | "requirement_block_keywords" | "experiences" | "educations",
                    Some(s),
                ) => json!(s.lines().collect::<Vec<_>>()),
                (_, Some(s)) if dst[field].is_boolean() => json!(s == "true" || s == "1"),
                (_, Some(s)) if dst[field].is_number() => {
                    json!(s.parse::<u16>().unwrap_or_default())
                }
                _ => value,
            };
        }
        if let Ok(mut opt) = serde_json::from_value::<Options>(dst) {
            opt.normalize();
            if opt.validate().is_ok() {
                return Some(opt);
            }
        }
    }
    None
}

fn csv_cell(s: &str) -> String {
    if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']) {
        format!("'{s}")
    } else {
        s.into()
    }
}
pub fn export_csv(path: &Path, jobs: &[Job]) -> Result<()> {
    let mut file = NamedTempFile::new_in(path.parent().context("未选择导出目录")?)?;
    file.write_all(b"\xEF\xBB\xBF")?;
    {
        let mut writer = csv::Writer::from_writer(&mut file);
        writer.write_record([
            "岗位",
            "薪资",
            "地区",
            "经验",
            "学历",
            "公司",
            "行业",
            "规模",
            "融资阶段",
            "HR",
            "HR 职位",
            "HR 活跃",
            "HR 身份",
            "HR 活跃级别",
            "技能要求",
            "福利",
            "工作地址",
            "职位描述",
            "标签",
            "沟通状态",
            "详情状态",
            "链接",
        ])?;
        for j in jobs {
            let (h, c, d) = (&j.hr, &j.company_profile, &j.detail);
            writer.write_record(
                [
                    &j.title,
                    &j.salary,
                    &j.area,
                    &j.experience,
                    &j.education,
                    &j.company,
                    &c.industry,
                    &c.scale,
                    &c.stage,
                    &h.name,
                    &h.title,
                    &h.active,
                    &h.kind,
                    &h.activity_bucket,
                    &d.skills,
                    &d.benefits,
                    &d.address,
                    &d.description,
                    &j.tags,
                    &j.status,
                    &d.status,
                    &j.link,
                ]
                .map(|s| csv_cell(s)),
            )?;
        }
        writer.flush()?;
    }
    file.persist(path)?;
    Ok(())
}
