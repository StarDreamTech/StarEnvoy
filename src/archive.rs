//! Per-run analysis data is independent from contact history and its deduplication.
use crate::{
    engine::Event,
    model::{Job, NEW, Options, Platform, job_url},
    store::{Record, Store},
};
use anyhow::{Context, Result, ensure};
use chrono::{Local, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    path::Path,
};

fn timestamp() -> String {
    Local::now().to_rfc3339()
}

fn job_fields(job: &Job) -> Value {
    json!({"platform":if job.link.starts_with("https://www.yupao.com/") {"yupao"} else {"boss"},"title":job.title,"company":job.company,"salary":job.salary,"experience":job.experience,
        "education":job.education,"area":job.area,"tags":job.tags,"status":job.status,
        "source":if job.recommended {"recommend"} else {"search"},
        "activity":job.hr.activity_bucket,"skills":job.detail.skills,"detail_status":job.detail.status,
        "link":job_url(&job.link).map(|u|u.to_string())})
}

fn line(file: &mut File, value: Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(&value)?;
    bytes.push(b'\n');
    file.write_all(&bytes)?;
    Ok(())
}

pub struct Archive {
    logs: File,
    jobs: File,
    queries: BTreeMap<Platform, String>,
    platform: Platform,
}
impl Archive {
    pub fn begin(store: &Store, options: &Options) -> Result<Self> {
        let dir = store
            .0
            .join("runs")
            .join(Utc::now().format("%Y%m%dT%H%M%S%9fZ").to_string());
        fs::create_dir_all(dir.parent().unwrap())?;
        fs::create_dir(&dir)?;
        let mut this = Self {
            logs: File::create_new(dir.join("logs.jsonl"))?,
            jobs: File::create_new(dir.join("jobs.jsonl"))?,
            queries: BTreeMap::new(),
            platform: options.platform,
        };
        fs::write(
            dir.join("filters.json"),
            serde_json::to_vec_pretty(&json!({
            "started_at":timestamp(),"options":options,"version":env!("CARGO_PKG_VERSION")}))?,
        )?;
        this.log(options.platform, "start", "开始任务")?;
        Ok(this)
    }

    fn log(&mut self, platform: Platform, kind: &str, text: &str) -> Result<()> {
        let message = text
            .split_whitespace()
            .map(|s| if s.contains("://") { "[链接]" } else { s })
            .collect::<Vec<_>>()
            .join(" ");
        line(
            &mut self.logs,
            json!({"at":timestamp(),"kind":kind,"message":message,"query":self.queries.get(&platform).map(String::as_str).unwrap_or_default(),"platform":platform}),
        )
    }
    fn decision(
        &mut self,
        platform: Platform,
        job: &Job,
        reason: &str,
        category: &str,
    ) -> Result<()> {
        let mut data = job_fields(job);
        data["at"] = json!(timestamp());
        data["query"] = json!(
            self.queries
                .get(&platform)
                .map(String::as_str)
                .unwrap_or_default()
        );
        data["outcome"] = json!(if reason.is_empty() {
            "matched"
        } else {
            "skipped"
        });
        data["category"] = json!(category);
        data["reason"] = json!(reason);
        // A bounded excerpt is available on request, never included in default queries.
        data["description"] = json!(
            job.detail
                .description
                .chars()
                .take(2000)
                .collect::<String>()
        );
        line(&mut self.jobs, data)
    }
    pub fn record(&mut self, event: &Event) -> Result<()> {
        let (site, event) = match event {
            Event::Platform { platform, event } => (*platform, event.as_ref()),
            _ => (self.platform, event),
        };
        match event {
            Event::Search(word) => self.queries.entry(site).or_default().clone_from(word),
            Event::Skipped(job, reason, category) => self.decision(site, job, reason, category)?,
            Event::Job(job) => self.decision(site, job, "", "匹配")?,
            Event::Log(message) => self.log(site, "log", message)?,
            Event::Finished { message, error, .. } => {
                let kind = match (self.platform == site, *error) {
                    (true, true) => "error",
                    (true, false) => "finished",
                    (false, true) => "platform_error",
                    (false, false) => "platform_finished",
                };
                self.log(site, kind, message)?
            }
            _ => (),
        }
        Ok(())
    }
}

pub fn paths(store: &Store) -> Value {
    let runs = store.0.join("runs");
    json!({"directory":store.0,"settings":store.0.join("settings.json"),"history":store.path(),
        "runs":runs,"files":{"logs.jsonl":"采集日志、结束或异常信息","jobs.jsonl":"已完成筛选的匹配与跳过岗位、首个原因","filters.json":"任务开始时的条件"},
        "usage":"用 data runs 获取 run_id。data summary、jobs、logs 默认读取最新一次，data history 可读旧版沟通记录。归档从 2.6 起生成，旧记录不含所有跳过岗位。"})
}

fn run_ids(store: &Store) -> Result<Vec<String>> {
    let root = store.0.join("runs");
    if !root.try_exists()? {
        return Ok(vec![]);
    }
    let mut ids = vec![];
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_dir()
            && name.len() == 25
            && name
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'T' | b'Z'))
        {
            ids.push(name);
        }
    }
    ids.sort_unstable_by(|a, b| b.cmp(a));
    Ok(ids)
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Query {
    run_id: Option<String>,
    limit: Option<usize>,
    offset: usize,
    query: String,
    outcome: String,
    include_description: bool,
}

pub fn schema(op: &str) -> Option<Value> {
    if !matches!(
        op,
        "paths" | "runs" | "logs" | "jobs" | "summary" | "history"
    ) {
        return None;
    }
    let mut fields = json!({});
    if matches!(op, "logs" | "jobs" | "summary") {
        fields["run_id"] =
            json!({"type":"string","description":"runs 返回的任务编号，省略取最近一次"});
    }
    if matches!(op, "runs" | "logs" | "jobs" | "history") {
        fields["limit"] = json!({"type":"integer","minimum":1,"maximum":100,"default":20});
        fields["offset"] = json!({"type":"integer","minimum":0,"default":0});
    }
    if matches!(op, "logs" | "jobs" | "history") {
        fields["query"] =
            json!({"type":"string","description":"对返回字段做不区分大小写的子串匹配"});
    }
    if op == "jobs" {
        fields["outcome"] = json!({"type":"string","enum":["matched","skipped"]});
        fields["include_description"] =
            json!({"type":"boolean","description":"按需附带岗位描述前 2000 字，可能含第三方内容"});
    }
    Some(json!({"type":"object","properties":fields,"additionalProperties":false}))
}

fn read_lines(path: &Path, mut visit: impl FnMut(Value)) -> Result<usize> {
    let mut invalid = 0;
    for line in BufReader::new(File::open(path)?).lines() {
        let line = line?;
        match serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')) {
            Ok(v) if v.is_object() => visit(v),
            _ => invalid += 1,
        }
    }
    Ok(invalid)
}

fn summary(dir: &Path) -> Result<Value> {
    let snapshot: Value = serde_json::from_reader(File::open(dir.join("filters.json"))?)?;
    let mut counts = BTreeMap::<String, usize>::new();
    let mut by_platform = BTreeMap::<String, [usize; 3]>::new();
    let mut by_source = BTreeMap::<String, [usize; 3]>::new();
    let mut by_query = BTreeMap::<String, [usize; 2]>::new();
    let (mut matched, mut skipped, mut contacted) = (0, 0, 0);
    let invalid = read_lines(&dir.join("jobs.jsonl"), |row| {
        let site = row["platform"].as_str().unwrap_or("boss");
        let channel = match (site, row["source"].as_str()) {
            ("yupao", _) => "yupao_search",
            ("boss", Some("recommend")) => "boss_recommend",
            _ => "boss_search",
        };
        let platform = by_platform.entry(site.to_owned()).or_default();
        let source = by_source.entry(channel.into()).or_default();
        let tally = by_query
            .entry(row["query"].as_str().unwrap_or_default().to_owned())
            .or_default();
        if row["outcome"] == "matched" {
            matched += 1;
            for counts in [platform, source] {
                counts[0] += 1;
                counts[2] += usize::from(row["status"] == NEW);
            }
            tally[0] += 1;
            contacted += usize::from(row["status"] == NEW);
        } else if row["outcome"] == "skipped" {
            skipped += 1;
            platform[1] += 1;
            source[1] += 1;
            tally[1] += 1;
            *counts
                .entry(row["category"].as_str().unwrap_or("其他").to_string())
                .or_default() += 1;
        }
    })?;
    let mut last = Value::Null;
    let bad_logs = read_lines(&dir.join("logs.jsonl"), |row| last = row)?;
    let finished = matches!(last["kind"].as_str(), Some("finished" | "error"));
    let totals = |map: BTreeMap<String, [usize; 3]>| {
        map.into_iter()
            .map(|(k, [m, s, c])| (k, json!({"matched":m,"skipped":s,"contacted":c})))
            .collect::<BTreeMap<_, _>>()
    };
    let by_query: Vec<_> = by_query
        .into_iter()
        .map(|(query, [m, s])| json!({"query":query,"matched":m,"skipped":s}))
        .collect();
    Ok(
        json!({"snapshot":snapshot,"evaluated":matched+skipped,"matched":matched,"skipped":skipped,
        "contacted":contacted,"by_platform":totals(by_platform),"by_source":totals(by_source),"skip_categories":counts,"by_query":by_query,
        "ended":finished,"last_log":last,"invalid_jobs":invalid,"invalid_logs":bad_logs,
        "scope":"按任务内首次出现去重，只统计已作出决定的岗位。仅记录首个跳过原因，放宽某一条件不保证通过其余条件。"}),
    )
}

pub fn read(store: &Store, op: &str, args: Value) -> Result<Value> {
    let spec = schema(op).context("未知数据类型")?;
    for key in args.as_object().context("请传入 JSON 对象")?.keys() {
        ensure!(spec["properties"].get(key).is_some(), "不支持的参数 {key}");
    }
    let q: Query = serde_json::from_value(args)?;
    let limit = q.limit.unwrap_or(20);
    ensure!((1..=100).contains(&limit), "limit 限 1–100");
    ensure!(
        matches!(q.outcome.as_str(), "" | "matched" | "skipped"),
        "outcome 只支持 matched 或 skipped"
    );
    if op == "paths" {
        return Ok(paths(store));
    }
    let mut result = json!({});
    let mut rows = Vec::new();
    let mut total = 0usize;
    let needle = q.query.to_lowercase();
    let mut push = |mut v: Value| {
        if let Some(o) = v.as_object_mut()
            && !q.include_description
        {
            o.remove("description");
        }
        if !q.outcome.is_empty() && v["outcome"] != q.outcome {
            return;
        }
        if !needle.is_empty()
            && !v
                .as_object()
                .unwrap()
                .values()
                .filter_map(Value::as_str)
                .any(|s| s.to_lowercase().contains(&needle))
        {
            return;
        }
        if total >= q.offset && rows.len() < limit {
            rows.push(v);
        }
        total += 1;
    };
    let mut invalid = 0;
    if op == "history" {
        if store.path().try_exists()? {
            let mut records = vec![];
            let malformed = read_lines(&store.path(), |row| {
                if let Ok(record) = serde_json::from_value::<Record>(row) {
                    let mut data = job_fields(&record.job);
                    data["at"] = json!(record.recorded_at);
                    data["query"] = if record.job.recommended {
                        json!(crate::model::BOSS_RECOMMEND)
                    } else {
                        json!(record.search.get("query").and_then(Value::as_str))
                    };
                    records.push(data);
                } else {
                    invalid += 1;
                }
            })?;
            invalid += malformed;
            records.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
            for row in records {
                push(row);
            }
        }
        result["scope"] = json!("旧版和新版沟通记录含部分跳过岗位，不能作为完整采集样本");
    } else {
        let ids = run_ids(store)?;
        if op == "runs" {
            for id in ids {
                let dir = store.0.join("runs").join(&id);
                let meta = fs::read(dir.join("filters.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                    .unwrap_or_default();
                push(
                    json!({"run_id":id,"started_at":meta["started_at"],"city":meta["options"]["city"],"query":meta["options"]["query"]}),
                );
            }
        } else {
            let id = match &q.run_id {
                Some(id) => ids
                    .iter()
                    .find(|entry| *entry == id)
                    .context("未找到该任务，请用 data runs 获取任务编号")?,
                None => ids
                    .first()
                    .context("尚无归档，请先在星使采集。旧版记录可用 data history 查询")?,
            };
            let dir = store.0.join("runs").join(id);
            if op == "summary" {
                result = summary(&dir)?;
                result["run_id"] = json!(id);
                return Ok(result);
            }
            result["run_id"] = json!(id);
            invalid = read_lines(
                &dir.join(if op == "jobs" {
                    "jobs.jsonl"
                } else {
                    "logs.jsonl"
                }),
                &mut push,
            )?;
        }
    }
    let next = q.offset.saturating_add(rows.len());
    result["items"] = json!(rows);
    result["total"] = json!(total);
    result["next_offset"] = json!((next < total).then_some(next));
    result["invalid"] = json!(invalid);
    Ok(result)
}
