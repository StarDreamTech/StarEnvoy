use anyhow::{Result, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::LazyLock};
use url::Url;

pub const CITIES: &[(&str, &str)] = &[
    ("全国", "100010000"),
    ("北京", "101010100"),
    ("上海", "101020100"),
    ("广州", "101280100"),
    ("深圳", "101280600"),
    ("杭州", "101210100"),
    ("南京", "101190100"),
    ("苏州", "101190400"),
    ("成都", "101270100"),
    ("武汉", "101200100"),
    ("西安", "101110100"),
];
pub const EXP: &[&str] = &[
    "不限",
    "经验不限",
    "在校/应届",
    "1年以内",
    "1-3年",
    "3-5年",
    "5-10年",
    "10年以上",
];
pub const EDU: &[&str] = &[
    "不限",
    "初中及以下",
    "中专/中技",
    "高中",
    "大专",
    "本科",
    "硕士",
    "博士",
];
pub const NEW: &str = "已发起沟通";
pub const OLD: &str = "此前已沟通";
pub const LIMIT: &str = "未沟通（今日沟通已达上限）";
pub const UNKNOWN: &str = "结果待核实";
pub const BLOCKED: &str = "跳过：岗位要求命中";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Options {
    pub city: String,
    pub query: String,
    pub title_keywords: Vec<String>,
    pub keyword_mode: String,
    pub salary_mode: String,
    pub salary_k: u16,
    pub salary_max_enabled: bool,
    pub salary_max: u16,
    pub experiences: Vec<String>,
    pub educations: Vec<String>,
    pub skip_headhunters: bool,
    pub hr_activity_mode: String,
    pub requirement_block_keywords: Vec<String>,
    pub fetch_detail: bool,
    pub max_results: u16,
    pub max_scrolls: u16,
    pub contact_interval: u16,
    pub max_contacts: u16,
    pub personal_browser: bool,
    pub auto_contact: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            city: "杭州".into(),
            query: "Python".into(),
            title_keywords: vec!["全栈".into(), "Python".into(), "Python后端".into()],
            keyword_mode: "包含任一关键词".into(),
            salary_mode: "最低薪资不低于".into(),
            salary_k: 12,
            salary_max_enabled: false,
            salary_max: 20,
            experiences: vec!["1-3年".into()],
            educations: vec!["本科".into()],
            skip_headhunters: true,
            hr_activity_mode: "仅最近活跃".into(),
            requirement_block_keywords: vec![],
            fetch_detail: true,
            max_results: 100,
            max_scrolls: 30,
            contact_interval: 8,
            max_contacts: 10,
            personal_browser: false,
            auto_contact: true,
        }
    }
}

fn unique<'a>(words: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    words
        .map(str::trim)
        .filter(|s| !s.is_empty() && seen.insert(s.to_lowercase()))
        .map(str::to_owned)
        .collect()
}

impl Options {
    pub fn normalize(&mut self) {
        self.query = self.query.trim().to_owned();
        self.title_keywords = unique(
            self.title_keywords
                .iter()
                .flat_map(|s| s.split([',', '，', '\n'])),
        );
        self.requirement_block_keywords = unique(
            self.requirement_block_keywords
                .iter()
                .flat_map(|s| s.lines()),
        );
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.query
                .split([',', '，', '\n'])
                .any(|s| !s.trim().is_empty()),
            "请输入搜索词"
        );
        ensure!(self.city_code().is_some(), "请选择城市");
        ensure!(
            matches!(
                self.keyword_mode.as_str(),
                "包含任一关键词" | "包含全部关键词"
            ),
            "关键词模式无效"
        );
        ensure!(
            matches!(
                self.hr_activity_mode.as_str(),
                "仅最近活跃" | "跳过较久活跃" | "不限"
            ),
            "活跃模式无效"
        );
        ensure!(
            matches!(
                self.salary_mode.as_str(),
                "最低薪资不低于" | "薪资范围包含" | "不限"
            ),
            "薪资模式无效"
        );
        ensure!(
            self.experiences.iter().all(|s| EXP.contains(&s.as_str()))
                && self.educations.iter().all(|s| EDU.contains(&s.as_str())),
            "经验或学历选项无效"
        );
        ensure!(
            (1..=1000).contains(&self.max_results) && (1..=100).contains(&self.max_scrolls),
            "匹配数限 1–1000，滚动轮数限 1–100"
        );
        ensure!(
            (3..=300).contains(&self.contact_interval) && (1..=1000).contains(&self.max_contacts),
            "沟通间隔限 3–300 秒，单次沟通数限 1–1000"
        );
        if self.salary_mode != "不限" {
            ensure!((1..=200).contains(&self.salary_k), "目标月薪限 1–200 K");
            ensure!(
                !self.salary_max_enabled
                    || (self.salary_max > self.salary_k && self.salary_max <= 200),
                "排除上限应高于目标月薪且不超过 200 K"
            );
        }
        Ok(())
    }

    pub fn city_code(&self) -> Option<&str> {
        CITIES
            .iter()
            .find(|(name, _)| *name == self.city)
            .map(|(_, code)| *code)
    }
    pub fn urls(&self) -> Result<Vec<(String, Url)>> {
        self.validate()?;
        let queries = unique(
            self.query
                .split([',', '，', '\n'])
                .chain(self.title_keywords.iter().map(String::as_str)),
        );
        let mut out = vec![];
        for query in queries {
            let mut url = Url::parse("https://www.zhipin.com/web/geek/jobs")?;
            url.query_pairs_mut()
                .append_pair("query", &query)
                .append_pair("city", self.city_code().unwrap());
            out.push((query, url));
        }
        Ok(out)
    }
    // Follow-up passes share the original per-keyword and contact budgets.
    pub fn search_passes(&self) -> usize {
        if self.auto_contact {
            usize::from(self.max_scrolls.min(3))
        } else {
            1
        }
    }
    pub fn need_detail(&self) -> bool {
        self.fetch_detail || self.auto_contact || !self.requirement_block_keywords.is_empty()
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub title: String,
    pub salary: String,
    pub area: String,
    pub experience: String,
    pub education: String,
    pub company: String,
    pub tags: String,
    pub link: String,
    pub company_profile: Company,
    pub hr: Hr,
    pub detail: Detail,
    pub status: String,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Company {
    pub stage: String,
    pub industry: String,
    pub scale: String,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Hr {
    pub name: String,
    pub title: String,
    pub active: String,
    pub kind: String,
    pub activity_bucket: String,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Detail {
    pub skills: String,
    pub description: String,
    pub benefits: String,
    pub address: String,
    pub status: String,
}

pub fn job_url(link: &str) -> Option<Url> {
    let mut url = Url::parse(link).ok()?;
    if url.origin().ascii_serialization() != "https://www.zhipin.com"
        || !url.username().is_empty()
        || url.password().is_some()
        || !JOB_PATH.is_match(url.path())
    {
        return None;
    }
    url.set_fragment(None);
    url.set_query(None);
    Some(url)
}

static JOB_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/job_detail/[a-zA-Z0-9_-]+\.html$").unwrap());
static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)([KW千万]?)[-~～至－—](\d+(?:\.\d+)?)([KW千万]?)").unwrap()
});
static SINGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+(?:\.\d+)?)([KW千万])").unwrap());
static OTHER_PAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[/／](天|日|时|小时|周|年)|年薪|日薪|时薪").unwrap());

fn to_k(s: &str, unit: &str) -> Option<f64> {
    let n = s.parse::<f64>().ok()?;
    match unit {
        "K" | "千" => Some(n),
        "万" | "W" => Some(n * 10.),
        "" if n >= 1000. => Some(n / 1000.),
        _ => None,
    }
}

pub fn decode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{e031}'..='\u{e03a}' => char::from(b'0' + (c as u32 - 0xe031) as u8),
            _ => c,
        })
        .collect()
}

pub fn salary(s: &str) -> Option<(f64, f64)> {
    let text = decode(s)
        .replace(char::is_whitespace, "")
        .to_uppercase()
        .replace('Ｋ', "K");
    if OTHER_PAY.is_match(&text) {
        return None;
    }
    if let Some(cap) = RANGE.captures(&text) {
        let low = to_k(&cap[1], if cap[2].is_empty() { &cap[4] } else { &cap[2] })?;
        let high = to_k(&cap[3], if cap[4].is_empty() { &cap[2] } else { &cap[4] })?;
        return Some((low.min(high), low.max(high)));
    }
    let cap = SINGLE.captures(&text)?;
    let n = to_k(&cap[1], &cap[2])?;
    Some((n, n))
}

fn level(text: &str, labels: &[&str]) -> Option<usize> {
    let alt = match text {
        "在校" | "应届" | "应届生" | "在校生" => "在校/应届",
        "1年内" => "1年以内",
        "初中" => "初中及以下",
        "中专" | "中技" => "中专/中技",
        _ => text,
    };
    labels.iter().position(|s| alt.contains(s))
}
fn accepts(text: &str, choices: &[String], labels: &[&str]) -> bool {
    choices.is_empty()
        || choices.iter().any(|choice| match choice.as_str() {
            "不限" => true,
            "经验不限" => text.contains("经验不限"),
            _ => {
                text.contains("不限")
                    || matches!((level(text,labels),level(choice,labels)),(Some(a),Some(b)) if a<=b)
            }
        })
}

static STALE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\d+个?月|几个月|半年|一年)前(?:活跃|在线)|活跃于").unwrap());
static HALF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\d+个?月内|近?半年内?)(?:活跃|在线)").unwrap());

impl Hr {
    pub fn refresh(&mut self) {
        let text = format!("{} {} {}", self.name, self.title, self.active).to_lowercase();
        if text.contains("猎头") {
            self.kind = "猎头".into();
        } else if self.kind.is_empty() || self.kind == "未知" {
            self.kind = if ["hr", "招聘", "人事"].iter().any(|k| text.contains(k)) {
                "招聘方"
            } else {
                "未知"
            }
            .into();
        }
        let active = if self.active.is_empty() {
            &text
        } else {
            &self.active
        };
        if STALE.is_match(active) {
            self.activity_bucket = "较久活跃".into();
        } else if HALF.is_match(active) {
            self.activity_bucket = "半年活跃".into();
        } else if active.contains("活跃") || active.contains("在线") {
            self.activity_bucket = "最近活跃".into();
        } else if self.activity_bucket.is_empty() {
            self.activity_bucket = "未知".into();
        }
    }

    pub fn reject(&self, opt: &Options) -> Option<&'static str> {
        if opt.skip_headhunters && self.kind == "猎头" {
            return Some("跳过：猎头");
        }
        match (opt.hr_activity_mode.as_str(), self.activity_bucket.as_str()) {
            ("仅最近活跃", "半年活跃" | "较久活跃") => Some("跳过：HR 活跃不符"),
            ("跳过较久活跃", "较久活跃") => Some("跳过：HR 活跃过旧"),
            _ => None,
        }
    }
}

impl Job {
    pub fn key(&self) -> String {
        job_url(&self.link)
            .map(|u| u.path().to_owned())
            .unwrap_or_else(|| {
                format!(
                    "{}|{}|{}|{}",
                    self.title, self.company, self.area, self.salary
                )
            })
    }
    pub fn reject(&self, opt: &Options) -> Option<String> {
        let title = self.title.to_lowercase();
        let mut hits = opt
            .title_keywords
            .iter()
            .map(|s| title.contains(&s.to_lowercase()));
        if !opt.title_keywords.is_empty()
            && !(if opt.keyword_mode == "包含全部关键词" {
                hits.all(|b| b)
            } else {
                hits.any(|b| b)
            })
        {
            return Some("岗位名未满足关键词".into());
        }
        if opt.salary_mode != "不限" {
            let Some((low, high)) = salary(&self.salary) else {
                return Some(format!("无法解析月薪 {}", self.salary));
            };
            let target = opt.salary_k as f64;
            if opt.salary_mode == "最低薪资不低于" && low < target {
                return Some(format!("起薪 {low}K 低于 {target}K"));
            }
            if opt.salary_mode == "薪资范围包含" && !(low..=high).contains(&target) {
                return Some(format!("薪资不含 {target}K"));
            }
            if opt.salary_max_enabled && high >= opt.salary_max as f64 {
                return Some(format!("最高薪资 {high}K 达到排除上限"));
            }
        }
        if !accepts(&self.experience, &opt.experiences, EXP) {
            return Some(format!("经验不符 {}", self.experience));
        }
        if !accepts(&self.education, &opt.educations, EDU) {
            return Some(format!("学历不符 {}", self.education));
        }
        None
    }
    pub fn block_word<'a>(&self, opt: &'a Options) -> Option<&'a String> {
        let text = format!(
            "{}\n{}\n{}",
            self.detail.description, self.detail.skills, self.detail.benefits
        )
        .to_lowercase();
        opt.requirement_block_keywords
            .iter()
            .find(|s| text.contains(&s.to_lowercase()))
    }
}
