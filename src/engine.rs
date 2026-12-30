use crate::{
    model::*,
    requirements::RequirementMatch,
    store::{Record, Store},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use url::Url;

#[derive(Debug)]
pub struct LoginRequired;

impl std::fmt::Display for LoginRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("请在已打开的浏览器中登录招聘平台，完成后重新采集。")
    }
}
impl std::error::Error for LoginRequired {}

#[derive(Debug)]
pub struct SearchBlocked(pub String);

impl std::fmt::Display for SearchBlocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SearchBlocked {}

pub trait Page {
    fn configure(&mut self, _opt: &Options) {}
    fn current_search(&self) -> Option<&Url> {
        None
    }
    fn navigate(&mut self, url: &Url) -> Result<()>;
    fn action(&mut self, request: Value) -> Result<Value>;
    fn sleep(&self, ms: u64) {
        thread::sleep(Duration::from_millis(ms))
    }
}

#[derive(Default, Clone, Copy, Debug, Serialize)]
pub struct Stats {
    pub scanned: usize,
    pub matched: usize,
    pub contacted: usize,
    pub skipped: usize,
}
#[derive(Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Event {
    Platform {
        platform: Platform,
        event: Box<Event>,
    },
    Pairing,
    ManualApproval,
    Status(String),
    Log(String),
    Stats(Stats),
    Job(Box<Job>),
    // Consumed by the local archive, never sent over the UI channel.
    Search(String),
    Skipped(Box<Job>, String, &'static str),
    Finished {
        message: String,
        error: bool,
        login_required: bool,
        resume_query: Option<String>,
    },
}
#[derive(Deserialize)]
struct Panel {
    detail: Detail,
    hr: Hr,
    button: String,
}

#[derive(Deserialize)]
struct ScrollPosition {
    from: i64,
    top: i64,
    bottom: i64,
}

impl ScrollPosition {
    fn at_end(&self) -> bool {
        self.top >= self.bottom - 1
    }
}

pub struct Run<'a, P: Page> {
    pub page: P,
    pub opt: &'a Options,
    pub store: &'a Store,
    pub stop: &'a AtomicBool,
    pub emit: &'a dyn Fn(Event),
    pub stats: Stats,
}

impl<P: Page> Run<'_, P> {
    fn check(&self) -> Result<()> {
        ensure!(!self.stop.load(Ordering::SeqCst), "用户已停止");
        Ok(())
    }
    fn wait(&self, ms: u64) -> Result<()> {
        for _ in 0..ms.div_ceil(100) {
            self.check()?;
            self.page.sleep(100);
        }
        self.check()
    }
    fn status(&self, s: String) {
        (self.emit)(Event::Status(s))
    }
    fn log(&self, s: String) {
        (self.emit)(Event::Log(s))
    }
    fn report(&self) {
        (self.emit)(Event::Stats(self.stats))
    }
    fn action(&mut self, request: Value) -> Result<Value> {
        self.check()?;
        let value = self.page.action(request)?;
        ensure!(value != "limit", "已达到今日沟通上限，任务已停止");
        Ok(value)
    }

    fn cards(&mut self, opening: bool, current: bool) -> Result<Vec<Job>> {
        let mut home_samples = 0;
        let mut empty_samples = 0;
        let mut last = "";
        let mut step = String::new();
        let mut repeated = 0;
        for _ in 0..40 {
            let mut result =
                self.action(json!({"action":"cards","opening":opening,"lastStep":step}))?;
            if let Some(next) = result["filtering"].as_str() {
                ensure!(
                    opening && self.opt.platform == Platform::Yupao,
                    "网页筛选状态异常"
                );
                if next == step {
                    repeated += 1;
                    ensure!(repeated < 6, "鱼泡未确认筛选项「{next}」，已停止该平台");
                } else {
                    repeated = 0;
                    step = next.to_string();
                    self.status(format!("同步鱼泡筛选 · {step}"));
                }
                self.wait(500)?;
                continue;
            }
            if let Some(report) = result["yupaoReport"].as_str() {
                self.log(format!("鱼泡网页筛选 · {report}"));
                result = result["rows"].take();
            }
            if result.is_array() {
                let cards: Vec<Job> =
                    serde_json::from_value(result).context("岗位字段格式发生变化")?;
                if opening {
                    self.log(format!("已确认搜索条件，读取到 {} 张岗位卡片", cards.len()));
                }
                return Ok(cards);
            }
            empty_samples = if result == "empty_list" {
                empty_samples + 1
            } else {
                0
            };
            if empty_samples >= 7 {
                self.log("搜索页已就绪，岗位列表持续为空".into());
                return Ok(Vec::new());
            }
            home_samples = if result == "home" {
                home_samples + 1
            } else {
                0
            };
            let state = match result.as_str() {
                Some("home") if current || home_samples >= 3 => {
                    bail!(SearchBlocked("招聘网站返回首页，未加载搜索结果。".into()))
                }
                Some("mismatch") if current => {
                    bail!(SearchBlocked("原标签页的城市或搜索词与任务不一致。".into()))
                }
                Some("home") => "浏览器停在招聘网站首页",
                Some("redirect") => "等待招聘页面跳转完成",
                Some("checking") => "等待招聘页面检查完成",
                Some("loading") => "等待浏览器加载搜索页",
                Some("empty_list") => "等待空列表加载岗位",
                Some("mismatch") => "等待搜索词和城市与设置一致",
                Some("recommend_mismatch") => "等待 BOSS「推荐」选中并核对城市和筛选条件",
                Some("unreadable") => "岗位卡片缺少可识别的标题",
                Some("no_links") => "岗位卡片缺少可核对的职位链接",
                None if result.is_null() => "搜索条件已匹配，等待岗位卡片",
                _ => bail!("岗位列表返回格式异常"),
            };
            if state != last {
                self.status(state.into());
                self.log(state.into());
                last = state;
            }
            self.wait(500)?;
        }
        let message = format!("加载超时：{last}。请查看浏览器和采集日志。");
        if opening {
            bail!(SearchBlocked(message))
        }
        bail!(message)
    }
    fn scroll(&mut self, backtrack: bool) -> Result<ScrollPosition> {
        let result = self.action(json!({"action":"scroll", "backtrack":backtrack}))?;
        serde_json::from_value(result).context("未读到岗位列表的滚动位置，请检查星使扩展版本")
    }

    fn detail(&mut self, job: &mut Job) -> Result<()> {
        if job_url(&job.link).is_none() {
            job.detail.status = "缺少可靠的岗位链接".into();
            return Ok(());
        }
        for attempt in 0..=2 {
            if self.action(json!({"action":"select","job":job}))? == true {
                break;
            }
            if attempt == 2 {
                job.detail.status = "重试后仍未找到原岗位".into();
                return Ok(());
            }
            self.log(format!(
                "重新定位岗位 · {} · 第 {} 次",
                job.title,
                attempt + 1
            ));
            self.wait(600 * (attempt + 1))?;
        }
        for n in 0..20 {
            self.wait(400)?;
            let result = self.action(json!({"action":"detail","job":job}))?;
            if result.is_null() {
                continue;
            }
            let panel: Panel = serde_json::from_value(result)?;
            let button_missing =
                self.opt.auto_contact && !matches!(panel.button.as_str(), "ready" | "old");
            if n < 19 && (panel.detail.description.trim().is_empty() || button_missing) {
                continue;
            }
            if button_missing {
                let reason = if panel.button == "no_link" {
                    "无法核对详情链接"
                } else if self.opt.platform == Platform::Yupao {
                    "鱼泡未找到可核对的免费沟通入口，已跳过"
                } else {
                    "未找到唯一可用的「立即沟通」或「继续沟通」按钮"
                };
                job.detail.status = reason.into();
                return Ok(());
            }
            job.detail = panel.detail;
            job.hr = panel.hr;
            job.hr.refresh();
            if panel.button == "old" {
                job.status = OLD.into();
            }
            if self.opt.personal_browser {
                let state = match panel.button.as_str() {
                    "ready" if self.opt.platform == Platform::Yupao => "鱼泡免费沟通入口已就绪",
                    "ready" => "立即沟通",
                    "old" => "继续沟通（已联系）",
                    "no_link" => "无法核对详情链接",
                    "no_recruiter" => "无法核对招聘者",
                    "disabled" => "沟通按钮不可用",
                    _ => "沟通按钮未就绪",
                };
                self.log(format!("详情检查 · {} · {state}", job.title));
            }
            return Ok(());
        }
        job.detail.status = "无法确认详情对应的岗位".into();
        Ok(())
    }

    fn contact(&mut self, job: &mut Job) -> Result<()> {
        self.check()?;
        self.store.begin_contact(job, self.opt)?;
        if self.stop.load(Ordering::SeqCst) {
            self.store.finish_contact(self.opt.platform, None)?;
            bail!("用户已停止")
        }
        let reply = self.page.action(json!({"action":"contact","job":job}));
        // After a click we still collect its receipt on cancellation, but never send another one.
        let result = match reply {
            Err(e) if e.is::<LoginRequired>() || e.is::<SearchBlocked>() => {
                // The page guard ran before the click, so there is no attempt to deduplicate.
                self.store.finish_contact(self.opt.platform, None)?;
                return Err(e);
            }
            Ok(v) if v == "clicked" => self.receipt(job),
            Ok(v) if v == "old" => Ok(OLD),
            Ok(v) if v == "limit" => Ok(LIMIT),
            Ok(v) if v == "changed" => Ok("未沟通（岗位详情变化）"),
            Ok(v) if v == "missing" => Ok("未沟通（按钮不可用）"),
            Ok(_) => Err(anyhow::anyhow!("无法识别网页回执")),
            Err(e) => Err(e),
        };
        let status = match &result {
            Ok(s) => *s,
            Err(e) => {
                self.log(format!("沟通结果待核实 · {e}"));
                UNKNOWN
            }
        };
        job.status = status.into();
        let r = matches!(status, NEW | OLD | UNKNOWN).then(|| Record::new(job, self.opt));
        self.store
            .finish_contact(self.opt.platform, r.as_ref())
            .context("保存沟通结果失败，请人工核实")?;
        if let Err(e) = result
            && (e.is::<LoginRequired>() || e.is::<SearchBlocked>())
        {
            return Err(e.context("本次沟通结果待核实。"));
        }
        Ok(())
    }
    fn receipt(&mut self, job: &Job) -> Result<&'static str> {
        for poll in 0..40 {
            if poll == 25 {
                self.log("回执尚未出现，继续核对，避免重复点击沟通".into());
            }
            self.page.sleep(300);
            match self.page.action(json!({"action":"outcome","job":{"link":job.link,"title":job.title,"salary":job.salary}}))?.as_str() {
                Some("limit") => return Ok(LIMIT),
                Some("new") => return Ok(NEW),
                Some("waiting") => (),
                _ => bail!("未知的沟通回执"),
            }
        }
        bail!("未收到明确的成功回执")
    }

    fn skipped(&mut self, job: Job, reason: &str, category: &'static str) {
        self.stats.skipped += 1;
        self.log(format!("跳过 {} · {reason}", job.title));
        (self.emit)(Event::Skipped(Box::new(job), reason.to_owned(), category));
    }
    fn skip(&mut self, mut job: Job, status: &'static str, reason: &str) -> Result<()> {
        job.status = status.into();
        self.store.append(&Record::new(&job, self.opt))?;
        self.skipped(job, reason, status);
        Ok(())
    }
    fn process(&mut self, mut job: Job, known: &HashSet<String>) -> Result<()> {
        if let Some(url) = job_url(&job.link) {
            ensure!(
                url.origin().ascii_serialization() == self.opt.platform.origin(),
                "岗位来自其他平台，已停止任务"
            );
        } else if self.opt.platform == Platform::Yupao {
            self.skipped(job, "无法核对鱼泡岗位链接", "标题");
            return Ok(());
        }
        job.hr.refresh();
        self.log(format!(
            "{} · {} · {} · {} · {} · {}",
            job.title, job.company, job.salary, job.area, job.experience, job.education
        ));
        if job.recommended
            && self.opt.city != "全国"
            && !job.area.trim().starts_with(&self.opt.city)
        {
            self.skipped(job, "推荐岗位地区与目标城市不符或无法核实", "城市");
            return Ok(());
        }
        if let Some(reason) = job.excluded_role(self.opt) {
            return self.skip(job, reason, reason);
        }
        let title_matches = job.matches_title(self.opt);
        let check_stack =
            self.opt.allow_python_alternatives && self.opt.keyword_mode == "包含任一关键词";
        if !title_matches && !check_stack {
            self.skipped(job, "岗位名未满足关键词", "标题");
            return Ok(());
        }
        if let Some(reason) = job.reject(self.opt) {
            let category = if reason.starts_with("经验") {
                "经验"
            } else if reason.starts_with("学历") {
                "学历"
            } else if reason.starts_with("公司规模") {
                "公司规模"
            } else {
                "薪资"
            };
            self.skipped(job, &reason, category);
            return Ok(());
        }
        if let Some(status) = job.hr.reject(self.opt) {
            return self.skip(job, status, status);
        }
        let duplicate = known.contains(&job.key());
        if duplicate && self.opt.auto_contact {
            self.skipped(job, "历史已沟通或待核实", "历史记录");
            return Ok(());
        }
        if self.opt.need_detail() {
            self.status(format!("读取详情 · {}", job.title));
            self.detail(&mut job)?;
            if let Some(reason) = job.excluded_role(self.opt) {
                return self.skip(job, reason, reason);
            }
            if let Some(status) = job.hr.reject(self.opt) {
                return self.skip(job, status, status);
            }
            if job.detail.description.trim().is_empty()
                && (self.opt.auto_contact || !self.opt.requirement_block_keywords.is_empty())
            {
                let reason = format!("{}，无法核实岗位要求", job.detail.status);
                self.skipped(job, &reason, "详情未核实");
                return Ok(());
            }
        }
        // A generic title can qualify only after checking the actual job content.
        match job.requirements(self.opt) {
            RequirementMatch::Blocked(word) => {
                let reason = format!("岗位要求命中「{word}」");
                return self.skip(job, BLOCKED, &reason);
            }
            RequirementMatch::PythonStack(term) => {
                self.log(format!("{} · 命中 Python 技术栈「{term}」", job.title));
            }
            RequirementMatch::Clear if !title_matches => {
                self.skipped(job, "岗位名未满足关键词，未找到 Python 技术栈", "标题");
                return Ok(());
            }
            RequirementMatch::Clear => (),
        }
        self.check()?;
        if duplicate {
            job.status = "有沟通记录".into();
        } else if self.opt.auto_contact && job.status == OLD {
            self.store.append(&Record::new(&job, self.opt))?;
        } else if self.opt.auto_contact {
            self.status(format!("正在核对沟通对象 · {}", job.title));
            if let Err(e) = self.contact(&mut job) {
                if job.status == UNKNOWN {
                    self.publish(job);
                }
                return Err(e);
            }
        }
        let sent = job.status == NEW;
        let uncertain = job.status == UNKNOWN;
        let limit = job.status == LIMIT;
        self.publish(job);
        ensure!(!limit, "已达到今日沟通上限，任务已停止");
        ensure!(!uncertain, "沟通结果待核实，已停止，请在招聘平台中查看");
        if sent && !self.full() {
            self.status(format!(
                "已发起沟通 · 间隔 {} 秒",
                self.opt.contact_interval
            ));
            self.wait(u64::from(self.opt.contact_interval) * 1000)?;
        }
        Ok(())
    }
    fn publish(&mut self, job: Job) {
        self.log(format!("{} · {}", job.title, job.status));
        self.stats.matched += 1;
        self.stats.contacted += usize::from(job.status == NEW);
        (self.emit)(Event::Job(Box::new(job)));
        self.report();
    }

    fn full(&self) -> bool {
        self.stats.matched >= self.opt.max_results as usize
            || self.stats.contacted >= self.opt.max_contacts as usize
    }

    pub fn execute(&mut self) -> Result<String> {
        recover(self.store, self.emit)?;
        self.execute_prepared()
    }
    fn execute_prepared(&mut self) -> Result<String> {
        let mut urls = self.opt.urls()?;
        self.page.configure(self.opt);
        // Reconnecting binds this run to the exact failed search, even if it
        // was a later keyword. Never navigate or enable contact in this mode.
        let current = self.page.current_search();
        if let Some(expected) = current {
            ensure!(!self.opt.auto_contact, "读取原标签页仅支持采集");
            urls.retain(|(_, url)| url == expected);
            ensure!(!urls.is_empty(), "搜索条件已更改，请重新开始采集");
        }
        let current = current.is_some();
        let (known, invalid) = self.store.contacted()?;
        if invalid > 0 {
            self.log(format!("有 {invalid} 条记录无法解析"));
            ensure!(
                !self.opt.auto_contact,
                "历史记录损坏，无法可靠去重，请检查记录或先仅采集"
            );
        }
        let mut seen = HashSet::new();
        self.log(format!(
            "本次共 {} 个岗位来源 · {}",
            urls.len(),
            urls.iter()
                .map(|(q, _)| q.as_str())
                .collect::<Vec<_>>()
                .join(" → ")
        ));
        self.log(format!(
            "筛选条件 · {} · 经验档位 {} · 学历上限 {}",
            self.opt.salary_summary(),
            self.opt.experience_limit(),
            self.opt.education_limit()
        ));
        self.log(format!(
            "{} · {}",
            self.opt.platform.name(),
            if self.opt.platform == Platform::Yupao {
                self.opt.yupao_filter_summary()
            } else {
                self.opt.boss_filter_summary()
            }
        ));
        let mut budgets = vec![self.opt.max_scrolls; urls.len()];
        let mut passes = 0;
        for pass in 0..self.opt.search_passes() {
            self.check()?;
            if budgets.iter().all(|left| *left == 0) {
                break;
            }
            if pass > 0 {
                let delay = 10 * pass as u64;
                let status = format!(
                    "新沟通 {}/{}，{delay} 秒后开始第 {pass} 轮补搜",
                    self.stats.contacted, self.opt.max_contacts
                );
                self.log(status.clone());
                self.status(status);
                self.wait(delay * 1000)?;
            }
            passes += 1;
            let previous = seen.len();
            for (index, ((query, url), budget)) in urls.iter().zip(&mut budgets).enumerate() {
                if *budget == 0 {
                    continue;
                }
                self.check()?;
                let recommended = is_recommendation(url);
                (self.emit)(Event::Search(query.clone()));
                let word = format!("{}/{} · {query}", index + 1, urls.len());
                self.status(format!("等待岗位列表 · {word}"));
                if current {
                    self.log(format!(
                        "读取原标签页（仅采集） · {} · {query}",
                        self.opt.city
                    ));
                } else {
                    let action = if recommended {
                        "打开网页推荐"
                    } else if index == 0 {
                        "搜索"
                    } else {
                        "切换搜索词"
                    };
                    self.log(format!("{action} · {} · {word}", self.opt.city));
                    self.page.navigate(url)?;
                }
                let mut local = HashSet::new();
                let mut stale = 0;
                let mut probe = false;
                let mut furthest = 0;
                let before = seen.len();
                let matched_before = self.stats.matched;
                for round in 1..=*budget {
                    *budget -= 1;
                    self.status(format!("读取 {word} · 第 {round} 轮"));
                    let mut cards = self.cards(round == 1, current)?;
                    if round == 1 && cards.is_empty() && self.opt.auto_contact {
                        for delay in [1000, 2000] {
                            self.log(format!("列表暂时为空，等待后复查 · {query}"));
                            self.wait(delay)?;
                            cards = self.cards(false, current)?;
                            if !cards.is_empty() {
                                break;
                            }
                        }
                    }
                    if cards.is_empty() {
                        self.log(format!("未找到更多岗位 · {query}"));
                        break;
                    }
                    // Another word may have already produced every job on this page.
                    // Count local progress separately from task-wide deduplication.
                    let local_before = local.len();
                    for mut job in cards {
                        self.check()?;
                        job.recommended = recommended;
                        let key = job.key();
                        if !local.insert(key.clone()) || !seen.insert(key) {
                            continue;
                        }
                        self.stats.scanned = seen.len();
                        self.process(job, &known)?;
                        self.report();
                        if self.full() {
                            return Ok(if self.stats.contacted >= self.opt.max_contacts as usize {
                                format!(
                                    "已达到本次沟通上限，共沟通 {} 个岗位",
                                    self.stats.contacted
                                )
                            } else {
                                format!(
                                    "已达到匹配上限 {} 个，新沟通 {} 个",
                                    self.stats.matched, self.stats.contacted
                                )
                            });
                        }
                    }
                    if *budget == 0 {
                        self.log(format!("已用完滚动轮数 · {query}"));
                        break;
                    }
                    // Only a previous end-of-list or stalled scroll counts as
                    // a failed load. Many screens can share the same DOM cards.
                    let added = local.len() > local_before;
                    stale = if probe && !added { stale + 1 } else { 0 };
                    if stale >= 4 {
                        self.log(format!(
                            "列表已到底或无法继续下滑，重试后仍无新增 · {query}"
                        ));
                        break;
                    }
                    if stale > 0 {
                        self.log(format!("列表无新增，重试下滑 · {word} · 第 {stale}/3 次"));
                        let back = self.scroll(true)?;
                        if back.top < back.from {
                            self.wait(400)?;
                        }
                    }
                    let pos = self.scroll(false)?;
                    let moved = pos.top > pos.from && (added || pos.top > furthest);
                    furthest = furthest.max(pos.top);
                    probe = pos.at_end() || !moved;
                    let state = if pos.at_end() {
                        "已到底，等待加载"
                    } else if !moved {
                        "滚动位置未推进"
                    } else {
                        "继续下滑"
                    };
                    let progress = format!("{word} · 第 {round} 轮 · {state}");
                    self.status(progress.clone());
                    self.log(format!(
                        "{progress} · {} → {} / {} px",
                        pos.from, pos.top, pos.bottom
                    ));
                    self.wait(if probe {
                        [1500, 2000, 3000, 4500][stale]
                    } else {
                        650
                    })?;
                }
                self.log(format!(
                    "{word} · 读取 {} 个岗位，去重后新增 {} 个，匹配 {} 个",
                    local.len(),
                    seen.len() - before,
                    self.stats.matched - matched_before
                ));
            }
            if pass > 0 && seen.len() == previous {
                self.log("整轮补搜没有新岗位，结束任务".into());
                break;
            }
        }
        if self.opt.auto_contact {
            let reason = if budgets.iter().all(|left| *left == 0) {
                "已用完滚动轮数"
            } else if passes == self.opt.search_passes() {
                "已完成全部搜索轮次"
            } else {
                "补搜没有新岗位"
            };
            self.log(format!("{reason}，读取 {} 个，跳过 {} 个，匹配 {} 个，新沟通 {}/{}。可在采集日志查看筛选原因。",self.stats.scanned,self.stats.skipped,self.stats.matched,self.stats.contacted,self.opt.max_contacts));
            return Ok(format!(
                "{reason}，新沟通 {}/{}，跳过 {} 个",
                self.stats.contacted, self.opt.max_contacts, self.stats.skipped
            ));
        }
        Ok(format!(
            "采集完成，匹配 {} 个岗位，新沟通 {} 个",
            self.stats.matched, self.stats.contacted
        ))
    }
}

fn recover(store: &Store, emit: &dyn Fn(Event)) -> Result<()> {
    if store.recover()? {
        emit(Event::Log(
            "上次中断的沟通已记为待核实，不会自动重发".into(),
        ));
    }
    Ok(())
}

// Hold the outer task lock for the lifetime of BOTH workers. No worker may
// recover another's live intent, even if one platform starts much later.
pub fn run_both<P: Page + Send>(
    pages: [Result<P>; 2],
    opt: &Options,
    store: &Store,
    stop: &AtomicBool,
    emit: &(impl Fn(Event) + Sync),
) -> Result<String> {
    ensure!(opt.platform == Platform::Both, "双平台任务未启用");
    recover(store, emit)?;
    let one = |platform: Platform, page: Result<P>| {
        let options = opt.on(platform);
        let forward = |event| {
            emit(Event::Platform {
                platform,
                event: Box::new(event),
            })
        };
        let mut stats = Stats::default();
        let result = page.and_then(|page| {
            let mut run = Run {
                page,
                opt: &options,
                store,
                stop,
                emit: &forward,
                stats,
            };
            let result = run.execute_prepared();
            stats = run.stats;
            result
        });
        let error = result.is_err() && !stop.load(Ordering::SeqCst);
        forward(Event::Stats(stats));
        let login_required = result.as_ref().is_err_and(|e| e.is::<LoginRequired>());
        let message = match result {
            Ok(msg) => msg,
            Err(e) => format!("{e:#}"),
        };
        forward(Event::Finished {
            message,
            error,
            login_required,
            resume_query: None,
        });
        (stats, error)
    };
    let [boss, yupao] = pages;
    let ((b, be), (y, ye)) = thread::scope(|scope| {
        let first = scope.spawn(|| one(Platform::Boss, boss));
        let second = one(Platform::Yupao, yupao);
        (first.join().expect("BOSS worker panicked"), second)
    });
    if stop.load(Ordering::SeqCst) {
        bail!("用户已停止");
    }
    let progress = |s: Stats, failed: bool| {
        let (count, goal) = if opt.auto_contact {
            (s.contacted, opt.max_contacts)
        } else {
            (s.matched, opt.max_results)
        };
        format!("{count}/{goal}{}", if failed { "（中止）" } else { "" })
    };
    let message = format!(
        "{} · BOSS {}，鱼泡 {}",
        if opt.auto_contact {
            "新沟通"
        } else {
            "已匹配"
        },
        progress(b, be),
        progress(y, ye)
    );
    ensure!(!be && !ye, "{message}，请查看采集日志");
    Ok(message)
}
