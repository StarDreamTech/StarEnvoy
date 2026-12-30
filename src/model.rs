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
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    #[default]
    Boss,
    Yupao,
    Both,
}
impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Self::Boss => "BOSS 直聘",
            Self::Yupao => "鱼泡直聘",
            Self::Both => "BOSS 和鱼泡",
        }
    }
    pub fn origin(self) -> &'static str {
        match self {
            Self::Boss => "https://www.zhipin.com",
            Self::Yupao => "https://www.yupao.com",
            Self::Both => unreachable!("select a single platform before navigating"),
        }
    }
    pub fn login_url(self) -> &'static str {
        match self {
            Self::Boss => "https://www.zhipin.com/web/user/?ka=header-login",
            Self::Yupao => "https://www.yupao.com/",
            Self::Both => unreachable!("open one login tab per platform"),
        }
    }
}
const YUPAO_CITIES: &[(&str, &str)] = &[
    ("全国", "1"),
    ("北京", "2"),
    ("上海", "25"),
    ("广州", "76"),
    ("深圳", "77"),
    ("杭州", "383"),
    ("南京", "220"),
    ("苏州", "221"),
    ("成都", "322"),
    ("武汉", "180"),
    ("西安", "311"),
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
pub const JOB_TYPES: &[(&str, &str)] = &[("不限", ""), ("全职", "1901"), ("兼职", "1903")];
pub const BOSS_SALARIES: &[(&str, &str)] = &[
    ("自动", ""),
    ("不限", ""),
    ("3K以下", "402"),
    ("3-5K", "403"),
    ("5-10K", "404"),
    ("10-20K", "405"),
    ("20-50K", "406"),
    ("50K以上", "407"),
];
// Native URL segments published by the Yupao search menus.
pub const YUPAO_SALARIES: &[(&str, &str)] = &[
    ("自动", ""),
    ("不限", ""),
    ("3千以下", "0_3000"),
    ("3千-5千", "3000_5000"),
    ("5千-1万", "5000_10000"),
    ("1万-2万", "10000_20000"),
    ("2万-3万", "20000_30000"),
    ("3万-4万", "30000_40000"),
    ("4万-5万", "40000_50000"),
    ("5万以上", "50000_1"),
];
pub const SETTLEMENTS: &[(&str, &str)] = &[
    ("不限", ""),
    ("日结", "3005"),
    ("周结", "3006"),
    ("月结", "3007"),
    ("完工结算", "3336"),
];
pub const SCALES: &[(&str, &str)] = &[
    ("0-20人", "301"),
    ("20-99人", "302"),
    ("100-499人", "303"),
    ("500-999人", "304"),
    ("1000-9999人", "305"),
    ("10000人以上", "306"),
];
pub const NEW: &str = "已发起沟通";
pub const OLD: &str = "此前已沟通";
pub const LIMIT: &str = "未沟通（今日沟通已达上限）";
pub const UNKNOWN: &str = "结果待核实";
pub const BLOCKED: &str = "跳过：岗位要求命中";
pub const BOSS_RECOMMEND: &str = "BOSS 推荐";

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BossSource {
    #[default]
    Search,
    RecommendFirst,
    Recommend,
}

// Only use the trusted planned URL here. A missing query on the live page
// must never turn an authorized keyword search into a recommendation task.
pub fn is_recommendation(url: &Url) -> bool {
    url.origin().ascii_serialization() == Platform::Boss.origin()
        && url.path() == "/web/geek/jobs"
        && !url.query_pairs().any(|(k, _)| k == "query")
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Options {
    pub platform: Platform,
    pub boss_source: BossSource,
    pub city: String,
    pub query: String,
    pub title_keywords: Vec<String>,
    pub search_title_keywords: bool,
    pub keyword_mode: String,
    pub salary_mode: String,
    pub salary_k: u16,
    pub salary_max_enabled: bool,
    pub salary_max: u16,
    pub use_boss_filters: bool,
    pub use_yupao_filters: bool,
    pub yupao_salary: String,
    pub yupao_settlement: String,
    pub boss_salary: String,
    pub job_type: String,
    pub company_scales: Vec<String>,
    pub experiences: Vec<String>,
    pub educations: Vec<String>,
    pub skip_headhunters: bool,
    pub skip_kids_coding_teachers: bool,
    pub skip_sales_roles: bool,
    pub skip_hardware_roles: bool,
    pub skip_autosar_roles: bool,
    pub skip_presales_roles: bool,
    pub skip_outsourced_java: bool,
    pub hr_activity_mode: String,
    pub requirement_block_keywords: Vec<String>,
    pub allow_python_alternatives: bool,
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
            platform: Platform::Boss,
            boss_source: BossSource::Search,
            city: "杭州".into(),
            query: "Python".into(),
            title_keywords: vec!["全栈".into(), "Python".into(), "Python后端".into()],
            search_title_keywords: true,
            keyword_mode: "包含任一关键词".into(),
            salary_mode: "最低薪资不低于".into(),
            salary_k: 12,
            salary_max_enabled: false,
            salary_max: 20,
            use_boss_filters: true,
            use_yupao_filters: true,
            yupao_salary: "自动".into(),
            yupao_settlement: "不限".into(),
            boss_salary: "自动".into(),
            job_type: "不限".into(),
            company_scales: vec![],
            experiences: vec!["1-3年".into()],
            educations: vec!["本科".into()],
            skip_headhunters: true,
            skip_kids_coding_teachers: true,
            skip_sales_roles: false,
            skip_hardware_roles: false,
            skip_autosar_roles: false,
            skip_presales_roles: false,
            skip_outsourced_java: false,
            hr_activity_mode: "仅最近活跃".into(),
            requirement_block_keywords: vec![],
            allow_python_alternatives: true,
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
    pub fn education_limit(&self) -> &'static str {
        highest(&self.educations, EDU)
    }

    pub fn experience_limit(&self) -> &'static str {
        highest(&self.experiences, EXP)
    }

    // Older multi-selects could contain both "不限" and a specific level.
    pub fn normalize_limits(&mut self) {
        for (selected, labels) in [(&mut self.educations, EDU), (&mut self.experiences, EXP)] {
            if selected.iter().all(|s| labels.contains(&s.as_str())) {
                *selected = vec![highest(selected, labels).into()];
            }
        }
    }

    pub fn normalize(&mut self) {
        self.normalize_limits();
        if self
            .company_scales
            .iter()
            .all(|s| SCALES.iter().any(|(name, _)| name == s))
        {
            self.company_scales = SCALES
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| self.company_scales.iter().any(|s| s == name))
                .map(str::to_owned)
                .collect();
        }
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
            !self.needs_keywords()
                || self
                    .query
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
            self.experiences.iter().all(|s| EXP.contains(&s.as_str()))
                && self.educations.iter().all(|s| EDU.contains(&s.as_str())),
            "经验或学历选项无效"
        );
        ensure!(
            JOB_TYPES.iter().any(|(name, _)| *name == self.job_type),
            "求职类型选项无效"
        );
        ensure!(
            BOSS_SALARIES
                .iter()
                .any(|(name, _)| *name == self.boss_salary),
            "BOSS 薪资预筛选项无效"
        );
        ensure!(
            self.company_scales
                .iter()
                .all(|s| SCALES.iter().any(|(name, _)| name == s)),
            "公司规模选项无效"
        );
        ensure!(
            (1..=1000).contains(&self.max_results) && (1..=100).contains(&self.max_scrolls),
            "匹配数限 1–1000，滚动轮数限 1–100"
        );
        ensure!(
            (3..=300).contains(&self.contact_interval) && (1..=1000).contains(&self.max_contacts),
            "沟通间隔限 3–300 秒，单次沟通数限 1–1000"
        );
        self.validate_salary()
    }

    fn validate_salary(&self) -> Result<()> {
        ensure!(
            YUPAO_SALARIES
                .iter()
                .any(|(name, _)| *name == self.yupao_salary),
            "鱼泡薪资档位无效"
        );
        ensure!(
            SETTLEMENTS
                .iter()
                .any(|(name, _)| *name == self.yupao_settlement),
            "鱼泡结算方式无效"
        );
        ensure!(
            matches!(
                self.salary_mode.as_str(),
                "最高月薪不低于" | "最低薪资不低于" | "薪资范围包含" | "不限"
            ),
            "薪资模式无效"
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

    pub fn salary_summary(&self) -> String {
        let label = match self.salary_mode.as_str() {
            "最高月薪不低于" => "最高月薪至少",
            "最低薪资不低于" => "起薪至少",
            "薪资范围包含" => "月薪区间必须包含",
            _ => return "不限月薪".into(),
        };
        let mut summary = format!("{label} {}K", self.salary_k);
        if self.salary_max_enabled {
            summary.push_str(&format!("，最高月薪须低于 {}K", self.salary_max));
        }
        summary
    }

    fn reject_pay(&self, low: f64, high: f64) -> Option<String> {
        let target = f64::from(self.salary_k);
        match self.salary_mode.as_str() {
            "不限" => None,
            "最高月薪不低于" if high < target => {
                Some(format!("最高月薪 {high}K 低于目标 {target}K"))
            }
            "最低薪资不低于" if low < target => {
                Some(format!("起薪 {low}K 低于目标 {target}K"))
            }
            "薪资范围包含" if !(low..=high).contains(&target) => Some(format!(
                "{low}–{high}K 不含目标 {target}K，当前要求区间包含目标"
            )),
            _ if self.salary_max_enabled && high >= f64::from(self.salary_max) => Some(format!(
                "最高月薪 {high}K 达到或超过排除上限 {}K",
                self.salary_max
            )),
            _ => None,
        }
    }

    pub fn boss_salary_bucket(&self) -> Option<(&'static str, &'static str)> {
        if self.platform == Platform::Yupao || !self.use_boss_filters {
            return None;
        }
        self.salary_band(&self.boss_salary, BOSS_SALARIES, &[0, 3, 5, 10, 20, 50])
    }

    // A single native band is safe only if every accepted offer intersects it.
    // Boundary-only overlap is ambiguous on the two sites.
    fn salary_band(
        &self,
        choice: &str,
        bands: &'static [(&'static str, &'static str)],
        floors: &[u16],
    ) -> Option<(&'static str, &'static str)> {
        if choice != "自动" {
            return bands
                .iter()
                .copied()
                .find(|(name, code)| *name == choice && !code.is_empty());
        }
        let target = self.salary_k;
        let ceiling = if self.salary_max_enabled {
            self.salary_max
        } else {
            u16::MAX
        };
        let i = floors.iter().enumerate().position(|(i, &lo)| {
            let hi = floors.get(i + 1).copied().unwrap_or(u16::MAX);
            match self.salary_mode.as_str() {
                "薪资范围包含" => lo < target && target < hi,
                "最低薪资不低于" => lo <= target && ceiling <= hi,
                "最高月薪不低于" => lo < target && ceiling <= hi,
                _ => false,
            }
        })?;
        bands.get(i + 2).copied()
    }

    pub fn yupao_salary_bucket(&self) -> Option<(&'static str, &'static str)> {
        if self.platform == Platform::Boss || !self.use_yupao_filters {
            return None;
        }
        self.salary_band(
            &self.yupao_salary,
            YUPAO_SALARIES,
            &[0, 3, 5, 10, 20, 30, 40, 50],
        )
    }
    fn settlement_code(&self) -> &'static str {
        SETTLEMENTS
            .iter()
            .find(|(label, _)| *label == self.yupao_settlement)
            .map_or("", |(_, code)| *code)
    }
    fn yupao_path(&self, city: &str) -> String {
        let mut path = format!("/topic/a{city}c0/");
        if self.use_yupao_filters {
            let payment = self.settlement_code();
            if !payment.is_empty() {
                path.push_str(&format!("p_{payment}"));
            }
            if let Some((_, code)) = self.yupao_salary_bucket() {
                path.push_str(&format!("s_{code}"));
            }
            if !path.ends_with('/') {
                path.push('/');
            }
        }
        path
    }

    pub fn yupao_filters(&self) -> serde_json::Value {
        if !self.use_yupao_filters || self.platform == Platform::Boss {
            return serde_json::Value::Null;
        }
        serde_json::json!({
            "salary":self.yupao_salary_bucket().map_or("",|(_,code)|code),
            "settlement":self.settlement_code(),
            "education":self.education_limit(), "experience":self.experience_limit(),
            "scales":self.company_scales, "jobType":self.job_type, "activity":self.hr_activity_mode
        })
    }
    pub fn yupao_filter_summary(&self) -> String {
        if self.platform == Platform::Boss {
            return "未启用鱼泡".into();
        }
        if !self.use_yupao_filters {
            return "已关闭网页筛选，仅在本地复核".into();
        }
        format!(
            "网页筛选 · 薪资{} · 结算{} · 学历{} · 经验{} · 求职类型{} · 招聘者{} · 规模{}",
            self.yupao_salary_bucket()
                .map_or("不限", |(label, _)| label),
            self.yupao_settlement,
            self.education_limit(),
            self.experience_limit(),
            self.job_type,
            self.hr_activity_mode,
            if self.company_scales.is_empty() {
                "不限".into()
            } else {
                self.company_scales.join("、")
            }
        )
    }

    pub fn boss_filter_params(&self) -> Vec<(&'static str, String)> {
        if self.platform == Platform::Yupao || !self.use_boss_filters {
            return vec![];
        }
        let mut out = vec![];
        if let Some((_, code)) = JOB_TYPES
            .iter()
            .find(|(name, code)| *name == self.job_type && !code.is_empty())
        {
            out.push(("jobType", (*code).to_owned()));
        }
        if let Some((_, code)) = self.boss_salary_bucket() {
            out.push(("salary", code.to_owned()));
        }
        let exp = match self.experience_limit() {
            "经验不限" => Some("101"),
            "在校/应届" => Some("101,108,102"),
            "1年以内" => Some("101,108,102,103"),
            "1-3年" => Some("101,108,102,103,104"),
            "3-5年" => Some("101,108,102,103,104,105"),
            "5-10年" => Some("101,108,102,103,104,105,106"),
            _ => None,
        };
        if let Some(codes) = exp {
            out.push(("experience", codes.to_owned()));
        }
        let degree = match self.education_limit() {
            "初中及以下" => Some("209"),
            "中专/中技" => Some("209,208"),
            "高中" => Some("209,208,206"),
            "大专" => Some("209,208,206,202"),
            "本科" => Some("209,208,206,202,203"),
            "硕士" => Some("209,208,206,202,203,204"),
            _ => None,
        };
        if let Some(codes) = degree {
            out.push(("degree", codes.to_owned()));
        }
        let scales: Vec<&str> = SCALES
            .iter()
            .filter_map(|(name, code)| {
                self.company_scales
                    .iter()
                    .any(|s| s == name)
                    .then_some(*code)
            })
            .collect();
        if !scales.is_empty() && scales.len() < SCALES.len() {
            out.push(("scale", scales.join(",")));
        }
        out
    }

    pub fn boss_filter_summary(&self) -> String {
        if self.platform == Platform::Yupao {
            return "未启用 BOSS".into();
        }
        if !self.use_boss_filters {
            return "已关闭（仅按网页文本筛选）".into();
        }
        let mut parts = vec![];
        if self.job_type != "不限" {
            parts.push(format!("求职类型={}", self.job_type));
        }
        if let Some((label, _)) = self.boss_salary_bucket() {
            parts.push(format!("薪资={label}"));
        }
        let exp = self.experience_limit();
        if !matches!(exp, "不限" | "10年以上") {
            let text = if exp == "经验不限" {
                "经验=经验不限".into()
            } else {
                format!("经验≤{exp}")
            };
            parts.push(text);
        }
        let edu = self.education_limit();
        if !matches!(edu, "不限" | "博士") {
            parts.push(format!("学历≤{edu}"));
        }
        let scales: Vec<&str> = SCALES
            .iter()
            .filter_map(|(name, _)| {
                self.company_scales
                    .iter()
                    .any(|s| s == name)
                    .then_some(*name)
            })
            .collect();
        if !scales.is_empty() && scales.len() < SCALES.len() {
            parts.push(format!("规模={}", scales.join("/")));
        }
        if parts.is_empty() {
            "不限（当前条件无需页面预筛）".into()
        } else {
            parts.join(" · ")
        }
    }

    pub fn salary_preview(&self) -> Result<SalaryPreview> {
        self.validate_salary()?;
        ensure!(
            BOSS_SALARIES
                .iter()
                .any(|(name, _)| *name == self.boss_salary),
            "BOSS 薪资预筛选项无效"
        );
        let boss_filter = if self.platform == Platform::Yupao {
            String::new()
        } else if !self.use_boss_filters {
            "BOSS 页面预筛：已关闭，仅按网页文本精确筛选".into()
        } else if let Some((label, _)) = self.boss_salary_bucket() {
            let mode = if self.boss_salary == "自动" {
                "自动选"
            } else {
                "指定"
            };
            if self.salary_mode == "不限" {
                format!("BOSS 页面预筛：{mode}「{label}」（本地不限月薪）")
            } else {
                format!("BOSS 页面预筛：{mode}「{label}」，本地继续按精确月薪复核")
            }
        } else if self.salary_mode == "不限" {
            "BOSS 页面预筛：不限薪资".into()
        } else if self.boss_salary == "不限" {
            "BOSS 页面预筛：不限档位，仅由本地精确筛选".into()
        } else {
            "BOSS 页面预筛：自动不限档位（跨多个 BOSS 档位，避免漏掉高薪岗）".into()
        };
        let mut preview = SalaryPreview {
            summary: self.salary_summary(),
            boss_filter,
            yupao_filter: if self.platform == Platform::Boss {
                String::new()
            } else if !self.use_yupao_filters {
                "鱼泡网页筛选已关闭".into()
            } else if let Some((name, _)) = self.yupao_salary_bucket() {
                format!("鱼泡薪资档位 · {name}")
            } else if self.salary_mode != "不限" && self.yupao_salary == "自动" {
                "鱼泡跨档，按实际月薪筛选".into()
            } else {
                "鱼泡薪资档位不限".into()
            },
            ..Default::default()
        };
        if self.salary_mode == "不限" {
            return Ok(preview);
        }
        let t = self.salary_k;
        let top = if self.salary_max_enabled {
            self.salary_max - 1
        } else {
            t + 10
        };
        let mut sample = |low: u16, high: u16| {
            let examples = if self.reject_pay(low.into(), high.into()).is_none() {
                &mut preview.pass
            } else {
                &mut preview.skip
            };
            let label = if low == high {
                format!("{low}K")
            } else {
                format!("{low}–{high}K")
            };
            if !examples.contains(&label) {
                examples.push(label);
            }
        };
        sample(t.saturating_sub(2).max(1), (t + 2).min(top));
        if top > t {
            sample((t + 2).min(top), (t + 10).min(top));
        } else {
            sample(t, t);
        }
        if t > 1 {
            sample(t.saturating_sub(4).max(1), t - 1);
        }
        if self.salary_max_enabled {
            sample(t, self.salary_max);
        }
        Ok(preview)
    }

    pub fn on(&self, platform: Platform) -> Self {
        Self {
            platform,
            ..self.clone()
        }
    }

    pub fn city_code(&self) -> Option<&str> {
        let cities = match self.platform {
            Platform::Boss | Platform::Both => CITIES,
            Platform::Yupao => YUPAO_CITIES,
        };
        cities
            .iter()
            .find(|(name, _)| *name == self.city)
            .map(|(_, code)| *code)
    }
    pub fn needs_keywords(&self) -> bool {
        self.platform != Platform::Boss || self.boss_source != BossSource::Recommend
    }

    pub fn search_words(&self) -> Vec<String> {
        if !self.needs_keywords() {
            return vec![];
        }
        let titles = if self.search_title_keywords {
            self.title_keywords.as_slice()
        } else {
            &[]
        };
        unique(
            self.query
                .split([',', '，', '\n'])
                .chain(titles.iter().map(String::as_str)),
        )
    }
    pub fn urls(&self) -> Result<Vec<(String, Url)>> {
        self.validate()?;
        ensure!(
            self.platform != Platform::Both,
            "请分别生成两个平台的搜索地址"
        );
        let recommend = self.platform == Platform::Boss && self.boss_source != BossSource::Search;
        let mut queries = self.search_words();
        if recommend {
            queries.insert(0, BOSS_RECOMMEND.into());
        }
        let filters = self.boss_filter_params();
        let mut out = vec![];
        for (index, query) in queries.into_iter().enumerate() {
            let city = self.city_code().unwrap();
            let mut url = Url::parse(self.platform.origin())?;
            if self.platform == Platform::Yupao {
                url.set_path(&self.yupao_path(city));
                url.query_pairs_mut().append_pair("keywords", &query);
            } else {
                url.set_path("/web/geek/jobs");
                let mut pairs = url.query_pairs_mut();
                if !recommend || index != 0 {
                    pairs.append_pair("query", &query);
                }
                pairs.append_pair("city", city);
                for (k, v) in &filters {
                    pairs.append_pair(k, v);
                }
            }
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

#[derive(Default, Serialize)]
pub struct SalaryPreview {
    pub summary: String,
    pub boss_filter: String,
    pub yupao_filter: String,
    pub pass: Vec<String>,
    pub skip: Vec<String>,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub recommended: bool,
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
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let origin = url.origin().ascii_serialization();
    if origin == Platform::Yupao.origin() {
        let id = YUPAO_JOB_PATH.captures(url.path())?.get(1)?.as_str();
        url.set_path(&format!("/zhaogong/{id}.html"));
    } else if origin != Platform::Boss.origin() || !JOB_PATH.is_match(url.path()) {
        return None;
    }
    url.set_fragment(None);
    url.set_query(None);
    Some(url)
}

static YUPAO_JOB_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^/zhaogong/([1-9][0-9]{0,19})(?:/[a-zA-Z0-9_-]+)?\.html$").unwrap()
});
static JOB_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/job_detail/[a-zA-Z0-9_-]+\.html$").unwrap());
static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)([KW千万]?)[-~～至－—–](\d+(?:\.\d+)?)([KW千万]?)").unwrap()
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

fn highest(choices: &[String], labels: &[&'static str]) -> &'static str {
    labels
        .iter()
        .rev()
        .copied()
        .find(|label| choices.iter().any(|s| s == label))
        .unwrap_or("不限")
}

fn level(text: &str, labels: &[&str]) -> Option<usize> {
    let alt = match text {
        "在校" | "应届" | "应届生" | "在校生" => "在校/应届",
        "1年内" => "1年以内",
        "1年以上" | "2年以上" => "1-3年",
        "3年以上" | "4年以上" => "3-5年",
        "5年以上" | "6年以上" | "7年以上" | "8年以上" | "9年以上" => "5-10年",
        "初中" => "初中及以下",
        "中专" | "中技" => "中专/中技",
        s if s.starts_with("专科") => "大专",
        s if s.starts_with("学士") => "本科",
        s if s.contains("研究生") && !s.contains("博士") && !s.contains("本科") => "硕士",
        _ => text,
    };
    labels.iter().position(|s| *s != "不限" && alt.contains(s))
}
fn accepts(text: &str, limit: &str, labels: &[&str]) -> bool {
    limit == "不限"
        || matches!(text, "不限" | "学历不限" | "经验不限")
        || matches!((level(text, labels),level(limit, labels)),(Some(a),Some(b)) if a<=b)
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
    pub fn matches_title(&self, opt: &Options) -> bool {
        let title = self.title.to_lowercase();
        let mut hits = opt
            .title_keywords
            .iter()
            .map(|s| title.contains(&s.to_lowercase()));
        opt.title_keywords.is_empty()
            || if opt.keyword_mode == "包含全部关键词" {
                hits.all(|b| b)
            } else {
                hits.any(|b| b)
            }
    }

    pub fn reject(&self, opt: &Options) -> Option<String> {
        if opt.salary_mode != "不限" {
            let Some((low, high)) = salary(&self.salary) else {
                return Some(format!("无法解析月薪 {}", self.salary));
            };
            if let Some(reason) = opt.reject_pay(low, high) {
                return Some(reason);
            }
        }
        let experience = opt.experience_limit();
        if !accepts(&self.experience, experience, EXP) {
            return Some(format!(
                "经验要求「{}」不符合所选档位「{experience}」",
                self.experience
            ));
        }
        let limit = opt.education_limit();
        if !accepts(&self.education, limit, EDU) {
            return Some(format!(
                "学历要求「{}」不符合我的学历「{limit}」",
                self.education
            ));
        }
        if !opt.company_scales.is_empty()
            && opt.company_scales.len() < SCALES.len()
            && !self.company_profile.scale.is_empty()
            && !opt
                .company_scales
                .iter()
                .any(|s| s == &self.company_profile.scale)
        {
            return Some(format!(
                "公司规模「{}」不在所选范围内",
                self.company_profile.scale
            ));
        }
        None
    }
}
