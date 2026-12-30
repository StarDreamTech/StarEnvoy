use crate::{engine::*, model::*, store::*};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    fs,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::TempDir;
use url::Url;

fn job(id: &str) -> Job {
    Job {
        title: "Python 后端".into(),
        salary: "12-20K".into(),
        company: "示例".into(),
        area: "杭州".into(),
        experience: "1-3年".into(),
        education: "大专".into(),
        link: format!("https://www.zhipin.com/job_detail/{id}.html"),
        status: "未沟通".into(),
        ..Job::default()
    }
}
fn options() -> Options {
    Options {
        title_keywords: vec!["Python".into()],
        max_scrolls: 1,
        auto_contact: true,
        ..Options::default()
    }
}
fn temp() -> (TempDir, Store) {
    let dir = TempDir::new().unwrap();
    let store = Store::init(dir.path().join("data")).unwrap();
    (dir, store)
}

#[test]
fn toolbar_icons_do_not_shadow_panel_or_button_ids() {
    let html = include_str!("../ui/index.html");
    let ids = regex::Regex::new(r#"\sid="([^"]+)""#).unwrap();
    let mut seen = std::collections::HashSet::new();
    for captures in ids.captures_iter(html) {
        let id = captures.get(1).unwrap().as_str();
        assert!(seen.insert(id), "duplicate UI id: {id}");
    }
    for required in ["logs", "entries", "folder", "resume"] {
        assert!(seen.contains(required));
    }
}

#[test]
fn monthly_salary_units_and_ranges() {
    for (s, a, b) in [
        ("12-20K·13薪", 12., 20.),
        ("20K-30K", 20., 30.),
        ("12000-17000元/月", 12., 17.),
        ("1.5-2万", 15., 20.),
        ("4千-1.5万/月", 4., 15.),
        ("2-2.5万/月", 20., 25.),
        ("1.2万 ～ 8千", 8., 12.),
        ("15k", 15., 15.),
        ("1.5 W", 15., 15.),
        ("\u{e033}\u{e031}-\u{e035}\u{e031}Ｋ", 20., 40.),
    ] {
        assert_eq!(salary(s), Some((a, b)), "{s}");
    }
    for s in [
        "200-300元/天",
        "面议",
        "13薪",
        "50万/年",
        "500-800",
        "3K/周",
        "年薪40万",
    ] {
        assert!(salary(s).is_none(), "{s}");
    }
}
#[test]
fn salary_ceiling_is_exclusive() {
    let j = job("a");
    let mut o = options();
    assert!(j.reject(&o).is_none());
    o.salary_max_enabled = true;
    assert!(j.reject(&o).is_some());
    o.salary_max = 21;
    o.salary_k = 15;
    assert!(j.reject(&o).is_some());
    o.salary_mode = "薪资范围包含".into();
    assert!(j.reject(&o).is_none());
    o.salary_max = 15;
    assert!(o.validate().is_err());
    o.salary_mode = "不限".into();
    assert!(j.reject(&o).is_none());
}
#[test]
fn highest_salary_accepts_overlapping_and_higher_offers() {
    let mut opt = Options {
        salary_mode: "最高月薪不低于".into(),
        salary_k: 10,
        salary_max_enabled: true,
        salary_max: 23,
        ..options()
    };
    let preview = opt.salary_preview().unwrap();
    assert_eq!(preview.pass, ["8–12K", "12–20K"]);
    assert_eq!(preview.skip, ["6–9K", "10–23K"]);
    let mut j = job("salary");
    for (salary, accepted) in [
        ("6-9K", false),
        ("8-10K", true),
        ("10K", true),
        ("8-12K", true),
        ("12-20K·13薪", true),
        ("1.5-2.2万", true),
        ("15-23K", false),
        ("25-30K", false),
        ("面议", false),
        ("200-300元/天", false),
    ] {
        j.salary = salary.into();
        assert_eq!(j.reject(&opt).is_none(), accepted, "{salary}");
    }
    opt.salary_max = 10;
    assert!(opt.validate().is_err());
    assert!(opt.salary_preview().is_err());
    opt.salary_max_enabled = false;
    j.salary = "20-30K".into();
    assert!(j.reject(&opt).is_none());
    opt.salary_mode = "薪资范围包含".into();
    assert!(j.reject(&opt).is_some());
    opt.salary_mode = "不限".into();
    j.salary = "面议".into();
    assert!(j.reject(&opt).is_none());
    assert!(opt.salary_preview().unwrap().skip.is_empty());
}

#[test]
fn salary_preview_examples_match_real_cards_at_the_boundaries() {
    for mode in ["最高月薪不低于", "最低薪资不低于", "薪资范围包含"] {
        for (target, max) in [(1, 2), (10, 11), (10, 23), (199, 200), (200, 0)] {
            let opt = Options {
                salary_mode: mode.into(),
                salary_k: target,
                salary_max: max,
                salary_max_enabled: max != 0,
                ..options()
            };
            let examples = opt.salary_preview().unwrap();
            assert!(!examples.pass.is_empty());
            for (group, pass) in [(examples.pass, true), (examples.skip, false)] {
                for label in group {
                    let j = Job {
                        salary: label,
                        ..job("preview")
                    };
                    assert_eq!(
                        j.reject(&opt).is_none(),
                        pass,
                        "{mode} {target} {}",
                        j.salary
                    );
                }
            }
        }
    }
}

#[test]
fn legacy_multi_selects_use_highest_specific_level() {
    let (_dir, store) = temp();
    fs::write(store.0.join("settings.json"),r#"{"salary_mode":"薪资范围包含","educations":["不限","大专","本科","高中"],"experiences":["3-5年","1-3年"]}"#).unwrap();
    let mut opt = store.load().unwrap();
    assert_eq!(opt.salary_mode, "薪资范围包含");
    assert_eq!(opt.educations, ["本科"]);
    assert_eq!(opt.experiences, ["3-5年"]);
    let mut j = job("degree");
    for degree in [
        "学历不限",
        "初中及以下",
        "中专",
        "高中",
        "大专",
        "专科",
        "本科",
        "本科及以上",
        "学士学位",
    ] {
        j.education = degree.into();
        assert!(j.reject(&opt).is_none(), "{degree}");
    }
    for degree in ["硕士", "研究生", "硕士及以上", "博士", "博士研究生", ""] {
        j.education = degree.into();
        assert!(j.reject(&opt).is_some(), "{degree}");
    }
    opt.educations = vec!["不限".into()];
    j.education = "博士".into();
    for (exp, pass) in [
        ("经验不限", true),
        ("1-3年", true),
        ("3年以上", true),
        ("3-5年", true),
        ("5-10年", false),
        ("10年以上", false),
    ] {
        j.experience = exp.into();
        assert_eq!(j.reject(&opt).is_none(), pass, "{exp}");
    }
    store.save(&opt).unwrap();
    assert_eq!(store.load().unwrap().education_limit(), "不限");
}

#[test]
fn sales_roles_checked_before_python_but_sales_software_is_allowed() {
    for (title, description, expected) in [
        ("GEO销售经理", "使用 Python", 0),
        ("销售工程师", "负责 Python 系统推广", 0),
        ("业务顾问", "完成个人销售指标，熟悉 Python", 0),
        ("Python全栈工程师", "支撑客户从销售、供应链、生产到研发", 1),
        ("Python电销系统开发", "维护销售平台", 1),
        ("销售数据分析师", "用 Python 分析销售数据", 1),
    ] {
        let (_dir, store) = temp();
        let page = MockPage {
            jobs: vec![Job {
                title: title.into(),
                ..job("role")
            }],
            description,
            ..Default::default()
        };
        let opt = Options {
            skip_sales_roles: true,
            ..options()
        };
        let (result, stats, actions, _, _) = simulate(&store, &opt, page);
        result.unwrap();
        assert_eq!(stats.contacted, expected, "{title}");
        assert_eq!(actions.iter().filter(|a| *a == "contact").count(), expected);
    }
    let mut j = job("opt-out");
    j.title = "销售顾问".into();
    assert!(j.excluded_role(&options()).is_none());
}

#[test]
fn title_exclusions_skip_before_detail_and_python_without_using_contact_slots() {
    let (_dir, store) = temp();
    let mut opt = options();
    let titles = [
        "硬件开发工程师",
        "AutOsAr AP车载软件开发工程师",
        "售 前 工 程 师",
        "Java -外包项目-英语读写",
        "外包 JAVA Developer",
        "AI 智能体开发工程师",
    ];
    let jobs = titles
        .iter()
        .enumerate()
        .map(|(i, title)| Job {
            title: title.to_string(),
            tags: "Python".into(),
            ..job(&i.to_string())
        })
        .collect::<Vec<_>>();
    assert!(jobs.iter().all(|j| j.excluded_role(&opt).is_none()));
    opt.skip_hardware_roles = true;
    opt.skip_autosar_roles = true;
    opt.skip_presales_roles = true;
    opt.skip_outsourced_java = true;
    opt.max_contacts = 1;
    let (result, stats, actions, matches, _) = simulate(
        &store,
        &opt,
        MockPage {
            jobs,
            description: "FastAPI，协助售前工程师对接硬件开发与 AUTOSAR、Java 外包团队",
            ..Default::default()
        },
    );
    result.unwrap();
    assert_eq!(stats.skipped, 5);
    assert_eq!(stats.contacted, 1);
    assert_eq!(matches[0].title, titles[5]);
    assert_eq!(actions.iter().filter(|a| *a == "detail").count(), 1);
    assert_eq!(actions.iter().filter(|a| *a == "contact").count(), 1);
    assert_eq!(store.contacted().unwrap().0.len(), 1);
}

#[test]
fn title_exclusions_are_independent_and_do_not_exclude_unrelated_development() {
    let mut opt = Options {
        skip_outsourced_java: true,
        ..options()
    };
    let mut j = job("title");
    j.title = "java后端（外包）".into();
    assert_eq!(j.excluded_role(&opt), Some("跳过：Java 外包岗"));
    for title in [
        "Java 开发（非外包）",
        "Java开发",
        "JavaScript 全栈（外包）",
        "Python 外包",
        "售前工程师",
    ] {
        j.title = title.into();
        assert!(j.excluded_role(&opt).is_none(), "{title}");
    }
    opt.skip_presales_roles = true;
    opt.skip_hardware_roles = true;
    opt.skip_autosar_roles = true;
    for title in [
        "Python 售前系统开发",
        "智能硬件平台后端",
        "车载数据采集工程师",
        "Agent 全栈开发",
    ] {
        j.title = title.into();
        assert!(j.excluded_role(&opt).is_none(), "{title}");
    }
}

#[test]
fn keywords_queries_and_url_encoding() {
    let mut o = Options {
        query: " C++ ".into(),
        title_keywords: vec!["c++，Python,后端\n python ".into()],
        requirement_block_keywords: vec![" QA,QC\n \nOpenAI".into()],
        ..options()
    };
    o.normalize();
    assert_eq!(
        o.urls()
            .unwrap()
            .iter()
            .map(|q| q.0.clone())
            .collect::<Vec<_>>(),
        ["C++", "Python", "后端"]
    );
    assert!(
        o.urls().unwrap()[0]
            .1
            .as_str()
            .contains("query=C%2B%2B&city=101210100")
    );
    assert_eq!(o.requirement_block_keywords, ["QA,QC", "OpenAI"]);
    o.search_title_keywords = false;
    assert_eq!(o.urls().unwrap().len(), 1);
    assert_eq!(o.urls().unwrap()[0].0, "C++");
    let mut j = job("a");
    assert!(j.matches_title(&o));
    o.keyword_mode = "包含全部关键词".into();
    assert!(!j.matches_title(&o));
    j.title = "C++ PYTHON 后端".into();
    assert!(j.matches_title(&o));
    j.detail.skills = "OpenAi".into();
    assert_eq!(
        j.requirements(&o),
        crate::requirements::RequirementMatch::Blocked("OpenAI")
    );
}
#[test]
fn education_and_experience_are_upper_bounds() {
    let mut j = job("a");
    let mut o = options();
    o.experiences = vec!["1年以内".into(), "3-5年".into()];
    assert!(j.reject(&o).is_none());
    j.education = "博士".into();
    assert!(j.reject(&o).is_some());
    j.education = "学历不限".into();
    j.experience = "经验不限".into();
    assert!(j.reject(&o).is_none());
    j.experience = "10年以上".into();
    assert!(j.reject(&o).is_some());
    o.experiences.clear();
    assert!(j.reject(&o).is_none());
}
#[test]
fn hr_status_is_recomputed_after_detail() {
    let mut hr = Hr {
        title: "招聘者".into(),
        active: "半年前活跃".into(),
        ..Hr::default()
    };
    let mut o = options();
    hr.refresh();
    assert_eq!(hr.activity_bucket, "较久活跃");
    assert!(hr.reject(&o).is_some());
    hr.active = "近半年活跃".into();
    hr.refresh();
    assert!(hr.reject(&o).is_some());
    o.hr_activity_mode = "跳过较久活跃".into();
    assert!(hr.reject(&o).is_none());
    hr.title = "猎头".into();
    hr.active = "刚刚在线".into();
    hr.refresh();
    assert_eq!(hr.activity_bucket, "最近活跃");
    assert_eq!(hr.reject(&o), Some("跳过：猎头"));
    o.skip_headhunters = false;
    assert!(hr.reject(&o).is_none());
}
#[test]
fn only_canonical_public_job_urls_are_opened() {
    let j = job("a-B_1");
    let mut other = j.clone();
    other.link += "?source=first#detail";
    assert_eq!(job_url(&other.link).unwrap().as_str(), j.link);
    assert_eq!(j.key(), other.key());
    for s in [
        "file:///tmp/document",
        "https://www.zhipin.com.evil.invalid/job_detail/a.html",
        "https://www.zhipin.com/web/user",
        "http://www.zhipin.com/job_detail/a.html",
        "https://www.zhipin.com:99/job_detail/a.html",
    ] {
        assert!(job_url(s).is_none())
    }
}
#[test]
fn auto_contact_defaults_on_for_new_and_legacy_settings_and_respects_opt_out() {
    let (_dir, store) = temp();
    let o = options();
    assert!(o.auto_contact);
    store.save(&o).unwrap();
    let read = store.load().unwrap();
    assert_eq!(o.title_keywords, read.title_keywords);
    assert!(read.auto_contact);
    assert!(Options::default().auto_contact);
    fs::write(store.0.join("settings.json"), r#"{"max_contacts":37}"#).unwrap();
    let legacy = store.load().unwrap();
    assert!(legacy.auto_contact);
    assert_eq!(legacy.max_contacts, 37);
    store
        .save(&Options {
            auto_contact: false,
            ..legacy
        })
        .unwrap();
    assert!(!store.load().unwrap().auto_contact);
    let guard = store.lock().unwrap();
    assert!(store.lock().is_err());
    drop(guard);
    assert!(store.lock().is_ok());
    let bad = Options {
        contact_interval: 0,
        ..o
    };
    assert!(bad.validate().is_err());
}
#[test]
fn legacy_records_merge_once_preserve_details_and_ignore_bad_lines() {
    let (dir, store) = temp();
    let path = dir.path().join("old.jsonl");
    let r = json!({"recorded_at":"2026-12-01T01:00:00+08:00","contacted_at":null,"status":OLD,"title":"Python",
        "link":format!("{}?source=a",job("old").link),"hr":{"name":"测试"},"detail":{"description":"原始描述"},
        "company_profile":{"industry":"AI"},"search":{"title_keywords":["Python"]}});
    fs::write(&path, format!("\u{feff}{r}\ninvalid\n{r}")).unwrap();
    assert_eq!(store.import(&path).unwrap(), (1, 1));
    assert_eq!(store.import(&path).unwrap(), (0, 1));
    let h = store.history().unwrap();
    assert_eq!(h.records[0].job.detail.description, "原始描述");
    assert_eq!(h.records[0].job.hr.name, "测试");
    assert!(h.records[0].contacted_at.is_none());
    assert!(store.contacted().unwrap().0.contains(&job("old").key()));
    let mut j = job("new");
    j.status = NEW.into();
    store.append(&Record::new(&j, &options())).unwrap();
    let h = store.history().unwrap();
    assert!(h.records[0].contacted_at.is_some());
    assert_eq!(h.records[0].search["title_keywords"], json!(["Python"]));
}
#[test]
fn csv_quotes_multiline_fields_and_neutralizes_formulas() {
    let (dir, _) = temp();
    let path = dir.path().join("jobs.csv");
    let mut j = job("a");
    j.title = "=1+1".into();
    j.detail.description = "第一行,\n第二行".into();
    export_csv(&path, &[j]).unwrap();
    let bytes = fs::read(path).unwrap();
    assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
    let mut reader = csv::Reader::from_reader(&bytes[..]);
    let row = reader.records().next().unwrap().unwrap();
    assert_eq!(row.len(), 22);
    assert_eq!(&row[0], "'=1+1");
    assert_eq!(&row[17], "第一行,\n第二行");
}

struct MockPage<'a> {
    jobs: Vec<Job>,
    pages: std::collections::VecDeque<Vec<Job>>,
    scrolls: std::collections::VecDeque<(i64, i64, i64)>,
    selection_misses: usize,
    current: Option<Url>,
    initial_states: std::collections::VecDeque<&'static str>,
    blocked_at: Option<&'static str>,
    outcome: &'static str,
    button: &'static str,
    preflight: &'static str,
    description: &'static str,
    actions: Vec<String>,
    visits: usize,
    login_at: Option<&'static str>,
    stop_after_detail: Option<&'a AtomicBool>,
}
impl Default for MockPage<'_> {
    fn default() -> Self {
        Self {
            jobs: vec![job("a"), job("b")],
            pages: Default::default(),
            scrolls: Default::default(),
            selection_misses: 0,
            current: None,
            initial_states: Default::default(),
            blocked_at: None,
            button: "clicked",
            preflight: "ready",
            outcome: "new",
            description: "需要 Rust",
            actions: vec![],
            visits: 0,
            login_at: None,
            stop_after_detail: None,
        }
    }
}
impl Page for MockPage<'_> {
    fn current_search(&self) -> Option<&Url> {
        self.current.as_ref()
    }
    fn navigate(&mut self, _: &Url) -> Result<()> {
        self.visits += 1;
        if self.login_at == Some("navigate") {
            bail!(LoginRequired)
        }
        Ok(())
    }
    fn sleep(&self, _: u64) {}
    fn action(&mut self, request: Value) -> Result<Value> {
        let action = request["action"].as_str().unwrap();
        self.actions.push(action.into());
        if self.login_at == Some(action) {
            bail!(LoginRequired)
        }
        if self.blocked_at == Some(action) {
            bail!(SearchBlocked("安全验证".into()))
        }
        Ok(match action {
            "cards" if !self.initial_states.is_empty() => {
                assert_eq!(request["opening"], true);
                json!(self.initial_states.pop_front())
            }
            "cards" if !self.pages.is_empty() => json!(self.pages.pop_front().unwrap()),
            "cards" => json!(self.jobs),
            "select" if self.selection_misses > 0 => {
                self.selection_misses -= 1;
                json!(false)
            }
            "select" => json!(true),
            "scroll" => {
                let (from, top, bottom) = if request["backtrack"] == true {
                    (100, 20, 100)
                } else {
                    self.scrolls.pop_front().unwrap_or((20, 100, 100))
                };
                json!({"from": from, "top": top, "bottom": bottom})
            }
            "detail" => {
                if let Some(flag) = self.stop_after_detail {
                    flag.store(true, Ordering::SeqCst)
                }
                json!({"button":self.preflight,"detail":{"description":self.description,"status":"已读取"},"hr":{"active":"刚刚活跃"}})
            }
            "contact" => json!(self.button),
            "outcome" if self.outcome == "error" => bail!("断开"),
            "outcome" => json!(self.outcome),
            _ => panic!("unexpected {action}"),
        })
    }
}
fn simulate(
    store: &Store,
    opt: &Options,
    page: MockPage<'_>,
) -> (Result<String>, Stats, Vec<String>, Vec<Job>, usize) {
    let jobs = RefCell::new(vec![]);
    let stop = AtomicBool::new(false);
    let flag = page.stop_after_detail.unwrap_or(&stop);
    let mut run = Run {
        page,
        opt,
        store,
        stop: flag,
        stats: Stats::default(),
        emit: &|e| {
            if let Event::Job(j) = e {
                jobs.borrow_mut().push(*j)
            }
        },
    };
    let result = run.execute();
    (
        result,
        run.stats,
        run.page.actions,
        jobs.take(),
        run.page.visits,
    )
}
#[test]
fn preview_never_contacts_and_skips_stalled_pages() {
    let (_dir, store) = temp();
    let o = Options {
        auto_contact: false,
        fetch_detail: false,
        max_scrolls: 30,
        ..options()
    };
    let (r, s, a, j, visits) = simulate(&store, &o, MockPage::default());
    assert!(r.is_ok());
    assert_eq!(visits, 1);
    assert_eq!((s.scanned, s.matched, s.contacted, j.len()), (2, 2, 0, 2));
    assert!(!a.iter().any(|s| s == "select" || s == "contact"));
    assert!(!store.path().exists());
}

#[test]
fn initial_redirects_wait_for_cards_without_reopening_search() {
    let (_dir, store) = temp();
    let page = MockPage {
        initial_states: ["loading", "checking", "redirect", "home", "mismatch"].into(),
        ..Default::default()
    };
    let o = Options {
        auto_contact: false,
        fetch_detail: false,
        ..options()
    };
    let (r, stats, actions, _, visits) = simulate(&store, &o, page);
    assert!(r.is_ok());
    assert_eq!((stats.matched, visits), (2, 1));
    assert_eq!(actions, ["cards"; 6]);
}

#[test]
fn blocked_search_stops_all_keywords_without_clicks_or_reload() {
    let (_dir, store) = temp();
    let o = Options {
        title_keywords: vec!["Python".into(), "后端".into()],
        ..options()
    };
    for (state, samples) in [("home", 3), ("checking", 40), ("unreadable", 40)] {
        let page = MockPage {
            initial_states: vec![state; samples].into(),
            ..Default::default()
        };
        let (r, s, a, _, visits) = simulate(&store, &o, page);
        assert!(r.unwrap_err().is::<SearchBlocked>());
        assert_eq!((visits, s.scanned, s.contacted), (1, 0, 0));
        assert_eq!(a, vec!["cards"; samples]);
    }
}

#[test]
fn original_tab_reads_only_the_blocked_keyword_without_navigation() {
    let (_dir, store) = temp();
    let o = Options {
        auto_contact: false,
        fetch_detail: false,
        title_keywords: vec!["Python".into(), "后端".into()],
        ..options()
    };
    let current = Some(o.urls().unwrap()[1].1.clone());
    let page = || MockPage {
        current: current.clone(),
        ..Default::default()
    };
    let (r, s, actions, _, visits) = simulate(&store, &o, page());
    assert!(r.is_ok());
    assert_eq!((s.scanned, s.contacted, visits), (2, 0, 0));
    assert_eq!(actions, ["cards"]);
    for changed in [
        Options {
            auto_contact: true,
            ..o.clone()
        },
        Options {
            city: "上海".into(),
            ..o.clone()
        },
        Options {
            title_keywords: vec![],
            ..o.clone()
        },
    ] {
        let (r, _, actions, _, visits) = simulate(&store, &changed, page());
        assert!(r.is_err() && actions.is_empty() && visits == 0);
    }
    let (r, _, actions, _, visits) = simulate(
        &store,
        &o,
        MockPage {
            initial_states: ["mismatch"].into(),
            ..page()
        },
    );
    assert!(r.unwrap_err().is::<SearchBlocked>());
    assert_eq!(actions, ["cards"]);
    assert_eq!(visits, 0);
}

#[test]
fn verification_guard_marks_only_already_clicked_jobs_uncertain() {
    for at in ["cards", "contact", "outcome"] {
        let (_dir, store) = temp();
        let (r, s, a, _, visits) = simulate(
            &store,
            &options(),
            MockPage {
                blocked_at: Some(at),
                ..Default::default()
            },
        );
        assert!(r.unwrap_err().is::<SearchBlocked>());
        assert_eq!((visits, s.contacted), (1, 0));
        let clicked = at == "outcome";
        assert_eq!(a.iter().any(|v| v == "outcome"), clicked);
        assert!(!store.recover().unwrap());
        let records = store.history().unwrap().records;
        assert_eq!(records.len(), usize::from(clicked));
        if clicked {
            assert_eq!(records[0].job.status, UNKNOWN);
        }
    }
}
#[test]
fn duplicates_across_queries_and_runs_do_not_consume_send_budget() {
    let (_dir, store) = temp();
    let o = Options {
        max_contacts: 1,
        title_keywords: vec!["Python".into(), "后端".into()],
        ..options()
    };
    for id in ["a", "b"] {
        let (r, s, a, j, _) = simulate(&store, &o, MockPage::default());
        assert!(r.is_ok());
        assert_eq!(s.contacted, 1);
        assert_eq!(a.iter().filter(|s| *s == "contact").count(), 1);
        assert_eq!(j[0].link, job(id).link);
    }
    let (_, s, a, _, visits) = simulate(&store, &o, MockPage::default());
    assert_eq!((s.scanned, s.skipped, s.contacted, visits), (2, 2, 0, 2));
    assert!(!a.iter().any(|s| s == "contact"));
}
#[test]
fn interrupted_send_is_durable_and_never_replayed() {
    let (_dir, store) = temp();
    store.begin_contact(&job("a"), &options()).unwrap();
    let (_, s, _, j, _) = simulate(&store, &options(), MockPage::default());
    assert_eq!((s.skipped, s.contacted), (1, 1));
    assert_eq!(j[0].link, job("b").link);
    assert!(
        store
            .history()
            .unwrap()
            .records
            .iter()
            .any(|r| r.job.status == UNKNOWN && r.contacted_at.is_none())
    );
    assert!(!store.recover().unwrap());
}
#[test]
fn existing_conversation_detected_in_detail_never_receives_contact_command() {
    let (_dir, store) = temp();
    let (result, stats, actions, jobs, _) = simulate(
        &store,
        &options(),
        MockPage {
            preflight: "old",
            ..Default::default()
        },
    );
    assert!(result.is_ok());
    assert_eq!((stats.matched, stats.contacted), (2, 0));
    assert!(jobs.iter().all(|job| job.status == OLD));
    assert!(!actions.iter().any(|a| a == "contact" || a == "outcome"));
    assert_eq!(store.contacted().unwrap().0.len(), 2);
}

#[test]
fn already_contacted_does_not_increment_new_count() {
    let (_dir, store) = temp();
    let (_, s, _, _, _) = simulate(
        &store,
        &options(),
        MockPage {
            button: "old",
            ..Default::default()
        },
    );
    assert_eq!((s.matched, s.contacted), (2, 0));
    assert!(
        store
            .history()
            .unwrap()
            .records
            .iter()
            .all(|r| r.job.status == OLD && r.contacted_at.is_none())
    );
}
#[test]
fn ambiguous_outcome_and_limits_stop_the_whole_run() {
    for outcome in ["limit", "waiting", "error"] {
        let (_dir, store) = temp();
        let (r, s, a, j, _) = simulate(
            &store,
            &options(),
            MockPage {
                outcome,
                ..Default::default()
            },
        );
        assert!(r.is_err());
        assert_eq!((s.scanned, s.contacted), (1, 0));
        assert_eq!(a.iter().filter(|s| *s == "contact").count(), 1);
        assert_eq!(
            j[0].status,
            if outcome == "limit" { LIMIT } else { UNKNOWN }
        );
        assert_eq!(
            store.contacted().unwrap().0.len(),
            usize::from(outcome != "limit")
        );
    }
}
#[test]
fn detail_filters_and_missing_description_fail_closed() {
    for description in ["需要 OpenAI", ""] {
        let (_dir, store) = temp();
        let o = Options {
            fetch_detail: false,
            requirement_block_keywords: vec!["openai".into()],
            ..options()
        };
        let (_, s, a, _, _) = simulate(
            &store,
            &o,
            MockPage {
                description,
                ..Default::default()
            },
        );
        assert_eq!(s.skipped, 2);
        assert!(!a.iter().any(|s| s == "contact"));
        if !description.is_empty() {
            let h = store.history().unwrap();
            assert_eq!(h.records[0].job.status, BLOCKED);
            assert_eq!(h.records[0].job.detail.description, description);
            assert!(store.contacted().unwrap().0.is_empty());
        }
    }
}
#[test]
fn stopping_while_reading_detail_prevents_a_click() {
    let (_dir, store) = temp();
    let flag = AtomicBool::new(false);
    let (r, _, a, _, _) = simulate(
        &store,
        &options(),
        MockPage {
            stop_after_detail: Some(&flag),
            ..Default::default()
        },
    );
    assert!(r.is_err());
    assert!(!a.iter().any(|s| s == "contact"));
    assert!(!store.path().exists());
}

#[test]
fn history_pagination_filters_and_refreshes_after_writes() {
    let (_dir, store) = temp();
    let mut cache = HistoryCache::default();
    assert_eq!(cache.get(&store, 0, "", "").unwrap().total, 0);
    let mut records = String::new();
    for i in 0..51 {
        let mut j = job(&i.to_string());
        j.status = OLD.into();
        records.push_str(&json!(Record::new(&j, &options())).to_string());
        records.push('\n');
    }
    fs::write(store.path(), records).unwrap();
    let first = cache.get(&store, 1, "PYTHON", OLD).unwrap();
    assert_eq!((first.page, first.total, first.records.len()), (1, 51, 50));
    let last = cache.get(&store, 9, "", "").unwrap();
    assert_eq!((last.page, last.records.len()), (2, 1));
    let mut j = job("new");
    j.hr.name = "测试招聘人".into();
    j.status = NEW.into();
    store.append(&Record::new(&j, &options())).unwrap();
    assert_eq!(cache.get(&store, 1, "测试招聘", NEW).unwrap().total, 1);
}

#[test]
fn login_before_click_stops_search_without_blocking_the_job() {
    for at in ["navigate", "cards", "detail", "contact"] {
        let (_dir, store) = temp();
        let opt = Options {
            title_keywords: vec!["Python".into(), "后端".into()],
            ..options()
        };
        let (r, s, a, j, visits) = simulate(
            &store,
            &opt,
            MockPage {
                login_at: Some(at),
                ..Default::default()
            },
        );
        assert!(r.unwrap_err().is::<LoginRequired>());
        assert_eq!(visits, 1);
        assert_eq!((s.contacted, s.matched, j.len()), (0, 0, 0));
        assert!(!a.iter().any(|action| action == "outcome"));
        assert!(store.history().unwrap().records.is_empty());
        assert!(!store.recover().unwrap());
        let (_, retry, _, _, _) = simulate(&store, &opt, MockPage::default());
        assert_eq!(retry.contacted, 2);
    }
}

#[test]
fn login_during_receipt_preserves_uncertain_result_and_prevents_replay() {
    let (_dir, store) = temp();
    let (r, s, _, j, _) = simulate(
        &store,
        &options(),
        MockPage {
            login_at: Some("outcome"),
            ..Default::default()
        },
    );
    let error = r.unwrap_err();
    assert!(error.is::<LoginRequired>());
    assert!(error.to_string().contains("待核实"));
    assert_eq!((s.contacted, s.matched, j.len()), (0, 1, 1));
    assert_eq!(j[0].status, UNKNOWN);
    assert_eq!(store.history().unwrap().records[0].job.status, UNKNOWN);
    let (_, retry, _, jobs, _) = simulate(&store, &options(), MockPage::default());
    assert_eq!((retry.contacted, retry.skipped), (1, 1));
    assert_eq!(jobs[0].link, job("b").link);
}

#[test]
fn recommendation_is_explicit_never_a_magic_keyword_and_keeps_native_filters() {
    let old: Options = serde_json::from_value(json!({"query":"BOSS 推荐"})).unwrap();
    assert_eq!(old.boss_source, BossSource::Search);
    assert!(!is_recommendation(&old.urls().unwrap()[0].1));
    let mut opt = Options {
        boss_source: BossSource::Recommend,
        query: String::new(),
        city: "上海".into(),
        job_type: "全职".into(),
        ..options()
    };
    let urls = opt.urls().unwrap();
    assert_eq!(urls.len(), 1);
    assert!(opt.search_words().is_empty());
    let (name, url) = &urls[0];
    assert_eq!(name, BOSS_RECOMMEND);
    assert!(is_recommendation(url));
    assert!(url.as_str().contains("city=101020100&"));
    for (name, value) in opt.boss_filter_params() {
        assert!(url.query_pairs().any(|(k, v)| k == name && v == value));
    }
    assert!(opt.on(Platform::Both).validate().is_err());
    assert!(opt.on(Platform::Yupao).urls().is_err());
    opt.query = "BOSS 推荐，Python".into();
    opt.boss_source = BossSource::RecommendFirst;
    let plan = opt.urls().unwrap();
    assert_eq!(plan.len(), 3);
    assert!(is_recommendation(&plan[0].1));
    assert!(
        plan[1]
            .1
            .query_pairs()
            .any(|(k, v)| k == "query" && v == "BOSS 推荐")
    );
    assert_eq!(plan[2].0, "Python");
    let fish = opt.on(Platform::Yupao).urls().unwrap();
    assert_eq!(fish.len(), 2);
    assert!(fish.iter().all(|(_, url)| !is_recommendation(url)));
}

#[test]
fn feed_and_search_share_deduplication_and_one_budget_with_separate_attribution() {
    let (_dir, store) = temp();
    let opt = Options {
        boss_source: BossSource::RecommendFirst,
        max_contacts: 2,
        ..options()
    };
    let page = MockPage {
        pages: [vec![job("a")], vec![job("a"), job("b"), job("c")]].into(),
        ..Default::default()
    };
    let (r, s, actions, jobs, visits) = simulate(&store, &opt, page);
    assert!(r.is_ok());
    assert_eq!((visits, s.scanned, s.contacted), (2, 2, 2));
    assert_eq!(actions.iter().filter(|a| *a == "contact").count(), 2);
    assert!(jobs[0].recommended);
    assert!(!jobs[1].recommended);
    assert_eq!(
        store
            .history()
            .unwrap()
            .records
            .iter()
            .filter(|r| r.job.recommended)
            .count(),
        1
    );
    let (_, retry, actions, _, _) = simulate(&store, &opt, MockPage::default());
    assert_eq!((retry.skipped, retry.contacted), (2, 0));
    assert!(!actions.contains(&"contact".into()));
}

#[test]
fn archive_counts_recommendations_separately_from_keyword_search() {
    let (_dir, store) = temp();
    let opt = Options {
        boss_source: BossSource::RecommendFirst,
        ..options()
    };
    let archive = RefCell::new(crate::archive::Archive::begin(&store, &opt).unwrap());
    let page = MockPage {
        pages: [vec![job("a")], vec![job("a"), job("b")]].into(),
        ..Default::default()
    };
    Run {
        page,
        opt: &opt,
        store: &store,
        stop: &AtomicBool::new(false),
        stats: Stats::default(),
        emit: &|e| archive.borrow_mut().record(&e).unwrap(),
    }
    .execute()
    .unwrap();
    drop(archive);
    let report = crate::archive::read(&store, "summary", json!({})).unwrap();
    assert_eq!(report["by_source"]["boss_recommend"]["contacted"], 1);
    assert_eq!(report["by_source"]["boss_search"]["contacted"], 1);
    assert_eq!(report["by_platform"]["boss"]["contacted"], 2);
    for file in ["jobs", "history"] {
        let rows = crate::archive::read(&store, file, json!({"query":BOSS_RECOMMEND})).unwrap();
        assert_eq!(rows["total"], 1);
    }
}

#[test]
fn recommendations_require_the_selected_city_and_do_not_relax_title_or_salary() {
    let (_dir, store) = temp();
    let opt = Options {
        boss_source: BossSource::Recommend,
        allow_python_alternatives: false,
        ..options()
    };
    let page = MockPage {
        jobs: vec![
            Job {
                area: "上海·徐汇".into(),
                ..job("a")
            },
            Job {
                area: String::new(),
                ..job("b")
            },
            Job {
                salary: "6-8K".into(),
                ..job("c")
            },
            Job {
                title: "机械工程师".into(),
                ..job("d")
            },
            Job {
                area: "杭州·西湖".into(),
                ..job("e")
            },
        ],
        ..Default::default()
    };
    let (r, s, actions, jobs, visits) = simulate(&store, &opt, page);
    assert!(r.is_ok());
    assert_eq!((visits, s.skipped, s.contacted), (1, 4, 1));
    assert_eq!(actions, ["cards", "select", "detail", "contact", "outcome"]);
    assert_eq!(jobs[0].link, job("e").link);
}

#[test]
fn recommendation_refuses_wrong_tab_and_resumes_read_only_without_switching_source() {
    let (_dir, store) = temp();
    let mut opt = Options {
        boss_source: BossSource::RecommendFirst,
        ..options()
    };
    let blocked = MockPage {
        initial_states: ["recommend_mismatch"; 40].into(),
        ..Default::default()
    };
    let (r, _, actions, _, visits) = simulate(&store, &opt, blocked);
    assert!(r.unwrap_err().is::<SearchBlocked>());
    assert_eq!(visits, 1);
    assert!(actions.iter().all(|a| a == "cards"));
    opt.auto_contact = false;
    let page = MockPage {
        current: Some(opt.urls().unwrap()[0].1.clone()),
        ..Default::default()
    };
    let (r, s, actions, jobs, visits) = simulate(&store, &opt, page);
    assert!(r.is_ok());
    assert_eq!((visits, s.matched, s.contacted), (0, 2, 0));
    assert!(jobs.iter().all(|j| j.recommended));
    assert!(!actions.contains(&"contact".into()));
}

#[test]
fn personal_search_switches_keywords_deduplicates_and_obeys_cap() {
    let (_dir, store) = temp();
    let opt = Options {
        personal_browser: true,
        auto_contact: false,
        fetch_detail: false,
        title_keywords: vec!["Python".into(), "后端".into()],
        ..options()
    };
    let (r, s, actions, _, visits) = simulate(&store, &opt, MockPage::default());
    assert!(r.is_ok());
    assert_eq!((visits, s.scanned, s.contacted), (2, 2, 0));
    assert_eq!(actions, ["cards", "cards"]);
    store.save(&opt).unwrap();
    assert!(store.load().unwrap().personal_browser);

    let contact = Options {
        auto_contact: true,
        max_contacts: 1,
        ..opt
    };
    let (r, s, actions, _, visits) = simulate(&store, &contact, MockPage::default());
    assert!(r.is_ok());
    assert_eq!((visits, s.contacted), (1, 1));
    assert_eq!(actions, ["cards", "select", "detail", "contact", "outcome"]);
}

#[test]
fn missing_button_skips_the_job_without_creating_a_contact_record() {
    for preflight in ["missing", "no_link"] {
        let (_dir, store) = temp();
        let (r, stats, actions, _, _) = simulate(
            &store,
            &options(),
            MockPage {
                preflight,
                ..Default::default()
            },
        );
        assert!(r.is_ok());
        assert_eq!(stats.skipped, 2);
        assert_eq!(stats.contacted, 0);
        assert_eq!(actions.iter().filter(|x| *x == "detail").count(), 40);
        assert!(!actions.contains(&"contact".into()));
        assert!(!store.recover().unwrap());
        assert!(!store.path().exists());
    }
}

#[test]
fn new_word_keeps_scrolling_through_seen_jobs() {
    let (_dir, store) = temp();
    let opts = Options {
        auto_contact: false,
        fetch_detail: false,
        max_scrolls: 5,
        title_keywords: vec!["Python".into(), "全栈".into()],
        ..options()
    };
    let a = job("a");
    let b = job("b");
    let c = job("c");
    let (r, s, _, _, visits) = simulate(
        &store,
        &opts,
        MockPage {
            pages: vec![
                vec![a.clone(), b.clone(), c.clone()],
                vec![],
                vec![a],
                vec![b],
                vec![c],
                vec![job("d")],
                vec![],
            ]
            .into(),
            ..Default::default()
        },
    );
    assert!(r.is_ok());
    assert_eq!((visits, s.scanned, s.matched), (2, 4, 4));
}

#[test]
fn retry_finds_new_jobs_without_repeating_successes_and_obeys_cap() {
    let (_dir, store) = temp();
    let opts = Options {
        max_contacts: 2,
        max_scrolls: 12,
        personal_browser: true,
        ..options()
    };
    let mut pages = vec![vec![job("a")]; 5];
    pages.push(vec![job("a"), job("b"), job("c")]);
    let (r, s, actions, jobs, visits) = simulate(
        &store,
        &opts,
        MockPage {
            pages: pages.into(),
            selection_misses: 2,
            ..Default::default()
        },
    );
    assert!(r.is_ok());
    assert_eq!((visits, s.scanned, s.contacted), (2, 2, 2));
    assert_eq!(jobs[1].link, job("b").link);
    assert_eq!(actions.iter().filter(|a| *a == "contact").count(), 2);
    assert_eq!(store.contacted().unwrap().0.len(), 2);
}

#[test]
fn empty_and_unchanged_lists_are_bounded_and_never_send_twice() {
    for jobs in [vec![], vec![job("a")]] {
        let (_dir, store) = temp();
        let expected = jobs.len();
        let opt = Options {
            max_scrolls: 100,
            ..options()
        };
        let (r, s, actions, _, visits) = simulate(
            &store,
            &opt,
            MockPage {
                jobs,
                ..Default::default()
            },
        );
        assert!(r.unwrap().contains("补搜没有新岗位"));
        assert_eq!((visits, s.contacted), (2, expected));
        assert_eq!(actions.iter().filter(|a| *a == "contact").count(), expected);
    }
}

#[test]
fn delayed_list_and_unavailable_first_card_do_not_hide_next_job() {
    let (_dir, store) = temp();
    let (r, s, _, jobs, _) = simulate(
        &store,
        &options(),
        MockPage {
            pages: vec![vec![], vec![]].into(),
            selection_misses: 3,
            ..Default::default()
        },
    );
    assert!(r.is_ok());
    assert_eq!((s.skipped, s.contacted), (1, 1));
    assert_eq!(jobs[0].link, job("b").link);
}

#[test]
fn common_queries_rotate_before_title_filters_without_changing_matching() {
    let opt = Options {
        query: " Fastapi，Python, python, Python Web".into(),
        title_keywords: vec!["Python".into(), "全栈".into()],
        ..options()
    };
    let words = opt
        .urls()
        .unwrap()
        .into_iter()
        .map(|(q, _)| q)
        .collect::<Vec<_>>();
    assert_eq!(words, ["Fastapi", "Python", "Python Web", "全栈"]);
    let mut other = job("other");
    other.title = "Fastapi".into();
    assert!(!other.matches_title(&opt));
    assert!(
        Options {
            query: " ，,".into(),
            ..opt
        }
        .validate()
        .is_err()
    );
}

#[test]
fn consecutive_screens_of_unmatched_cards_do_not_hide_late_results() {
    let (_dir, store) = temp();
    let opt = Options {
        max_scrolls: 20,
        max_contacts: 1,
        ..options()
    };
    let mut reject = job("skip");
    reject.salary = "5-8K".into();
    let page = MockPage {
        pages: vec![vec![reject]; 8].into(),
        jobs: vec![job("late")],
        scrolls: (0..8).map(|n| (n * 80, n * 80 + 80, 640)).collect(),
        ..Default::default()
    };
    let (result, stats, actions, jobs, visits) = simulate(&store, &opt, page);
    assert!(result.is_ok());
    assert_eq!(
        (visits, stats.scanned, stats.skipped, stats.contacted),
        (1, 2, 1, 1)
    );
    assert_eq!(jobs[0].link, job("late").link);
    assert_eq!(actions.iter().filter(|s| *s == "scroll").count(), 8);
}

#[test]
fn empty_then_stalled_unmatched_word_yields_to_next_query() {
    let (_dir, store) = temp();
    let opt = Options {
        personal_browser: true,
        query: "Fastapi,全栈".into(),
        max_scrolls: 100,
        max_contacts: 1,
        ..options()
    };
    let mut reject = job("skip");
    reject.title = "销售".into();
    let mut pages = vec![vec![], vec![]];
    pages.extend(vec![vec![reject]; 5]);
    let page = MockPage {
        initial_states: vec!["empty_list"; 7].into(),
        pages: pages.into(),
        scrolls: vec![(0, 0, 800); 4].into(),
        jobs: vec![job("next")],
        ..Default::default()
    };
    let (result, stats, actions, jobs, visits) = simulate(&store, &opt, page);
    assert!(result.is_ok());
    assert_eq!(
        (visits, stats.scanned, stats.skipped, stats.contacted),
        (3, 2, 1, 1)
    );
    assert_eq!(jobs[0].link, job("next").link);
    assert_eq!(actions.iter().filter(|s| *s == "contact").count(), 1);
}

#[test]
fn safety_check_while_scrolling_stops_before_next_word() {
    let (_dir, store) = temp();
    let opt = Options {
        query: "Fastapi,全栈".into(),
        max_scrolls: 20,
        ..options()
    };
    let mut skip = job("skip");
    skip.salary = "5-8K".into();
    let page = MockPage {
        jobs: vec![skip],
        blocked_at: Some("scroll"),
        ..Default::default()
    };
    let (result, stats, _, _, visits) = simulate(&store, &opt, page);
    assert!(result.unwrap_err().is::<SearchBlocked>());
    assert_eq!((visits, stats.contacted), (1, 0));
}

#[test]
fn python_mentions_in_job_fields_override_only_spring_boot() {
    use crate::requirements::RequirementMatch::{Blocked, Clear, PythonStack};
    let mut opt = Options {
        requirement_block_keywords: vec![
            "spring boot".into(),
            "SpringBoot".into(),
            "Android".into(),
        ],
        ..options()
    };
    let mut j = job("fullstack");
    j.title = "Java研发".into();
    j.detail.description = "必须熟练使用 Spring Boot，具备双栈经验".into();
    j.detail.skills = "SpringBoot".into();
    j.company = "Python".into();
    j.detail.benefits = "赠送 FastAPI 教程".into();
    assert_eq!(j.requirements(&opt), Blocked("spring boot"));
    for (field, term) in [
        ("title", "pYtHoN"),
        ("tags", "FASTapi"),
        ("description", "DjaNgo"),
        ("skills", "fLaSk"),
    ] {
        let mut sample = j.clone();
        let target = match field {
            "title" => &mut sample.title,
            "description" => &mut sample.detail.description,
            "skills" => &mut sample.detail.skills,
            _ => &mut sample.tags,
        };
        target.push_str(term);
        assert_eq!(sample.requirements(&opt), PythonStack(term));
        sample.detail.benefits.push_str(" Android");
        assert_eq!(sample.requirements(&opt), Blocked("Android"));
    }
    j.detail.description = "提供 API 接口".into();
    j.detail.skills.clear();
    assert_eq!(j.requirements(&opt), Clear);
    j.detail.description = "必须精通 Spring Boot 和 FastAPI".into();
    opt.allow_python_alternatives = false;
    assert_eq!(j.requirements(&opt), Blocked("spring boot"));
    let (_dir, store) = temp();
    store.save(&opt).unwrap();
    assert!(!store.load().unwrap().allow_python_alternatives);
}

#[test]
fn kids_coding_titles_are_skipped_before_detail_and_do_not_use_the_budget() {
    let (_dir, store) = temp();
    let mut jobs: Vec<_> = [
        "少儿编程老师（Python）",
        "Scratch/Python编程教师",
        "青少年机器人教练",
        "Python讲师/sCrAtCh讲师",
        "儿童 C++ 编程助教",
        "少 儿 编 程 授 课 老 师",
        "小学信息学竞赛教练",
        "初中Python教师",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, title)| Job {
        title: title.into(),
        ..job(&i.to_string())
    })
    .collect();
    let n = jobs.len();
    jobs.push(job("developer"));
    let opt = Options {
        max_contacts: 1,
        ..options()
    };
    let (result, stats, actions, matches, _) = simulate(
        &store,
        &opt,
        MockPage {
            jobs,
            ..Default::default()
        },
    );
    result.unwrap();
    assert_eq!(stats.skipped, n);
    assert_eq!(stats.contacted, 1);
    assert_eq!(matches[0].key(), job("developer").key());
    assert_eq!(actions.iter().filter(|a| *a == "detail").count(), 1);
    assert_eq!(actions.iter().filter(|a| *a == "contact").count(), 1);
    let history = store.history().unwrap();
    assert_eq!(
        history
            .records
            .iter()
            .filter(|r| r.job.status == crate::requirements::SKIP_KIDS_CODING)
            .count(),
        n
    );
    assert_eq!(store.contacted().unwrap().0.len(), 1);
}

#[test]
fn kids_coding_filter_checks_duties_before_python_override_and_preserves_development() {
    for (title, description, expected) in [
        ("Python老师", "给6-12岁孩子上课，使用Python", 0),
        ("课程顾问", "负责少儿编程课程的授课，熟悉 Python", 0),
        ("课程专员", "面向小学生教授Python编程", 0),
        ("Python讲师", "负责成人职业培训和企业内训", 1),
        ("Python开发工程师", "研发少儿编程教学平台，协助老师备课", 1),
        (
            "教育软件平台研发工程师",
            "为儿童开发 Scratch 授课系统，技术栈 FastAPI",
            1,
        ),
        ("Python全栈开发", "维护少儿编程老师端应用", 1),
        ("Python课程研发", "负责少儿编程课程设计", 1),
        ("Python编程讲师", "成人培训，高中及以上学历", 1),
        ("少儿编程教师端研发", "用 Python 维护教师端", 1),
        ("Python课程策划", "负责教育机构的少儿编程课程设计", 1),
    ] {
        let (_dir, store) = temp();
        let page = MockPage {
            jobs: vec![Job {
                title: title.into(),
                ..job("case")
            }],
            description,
            ..Default::default()
        };
        let (result, stats, actions, _, _) = simulate(&store, &options(), page);
        result.unwrap();
        assert_eq!(stats.contacted, expected, "{title}");
        assert_eq!(
            actions.iter().filter(|a| *a == "contact").count(),
            expected,
            "{title}"
        );
    }
}

#[test]
fn old_preferences_skip_teaching_in_card_only_preview_unless_disabled() {
    let (_dir, store) = temp();
    fs::write(
        store.0.join("settings.json"),
        r#"{"auto_contact":false,"fetch_detail":false,"max_scrolls":1}"#,
    )
    .unwrap();
    let mut opt = store.load().unwrap();
    assert!(opt.skip_kids_coding_teachers);
    for expected in [0, 1] {
        let page = MockPage {
            jobs: vec![Job {
                title: "少儿Python老师".into(),
                ..job("preview")
            }],
            ..Default::default()
        };
        let (result, stats, actions, _, _) = simulate(&store, &store.load().unwrap(), page);
        result.unwrap();
        assert_eq!(stats.matched, expected);
        assert!(
            actions
                .iter()
                .all(|a| matches!(a.as_str(), "cards" | "scroll"))
        );
        opt.skip_kids_coding_teachers = false;
        store.save(&opt).unwrap();
    }
}

#[test]
fn generic_title_can_match_by_python_in_verified_detail() {
    for (description, expected) in [
        ("必须精通 Java 和 PYTHON 双栈，要求 SpringBoot", 1),
        ("Spring Boot 为主，只需了解 fAsT ApI", 1),
        ("使用 Fast-API", 1),
        ("使用 Django 或 Flask，必须精通 Spring Boot", 1),
        ("熟悉主流后端框架，如 Spring Boot、Django、FastAPI", 1),
        ("Spring Boot、Python、Android", 0),
        ("仅 Java 和 Spring Boot", 0),
        ("开发 REST API", 0),
        ("", 0),
    ] {
        let (_dir, store) = temp();
        let opt = Options {
            requirement_block_keywords: vec![
                "spring boot".into(),
                "springboot".into(),
                "android".into(),
            ],
            ..options()
        };
        let mut j = job("generic");
        j.title = "后端研发".into();
        let page = MockPage {
            jobs: vec![j],
            description,
            ..Default::default()
        };
        let (result, stats, actions, _, _) = simulate(&store, &opt, page);
        assert!(result.is_ok());
        assert_eq!(stats.contacted, expected, "{description}");
        assert_eq!(actions.iter().filter(|a| *a == "contact").count(), expected);
        assert_eq!(stats.skipped, 1 - expected);
    }
}

#[test]
fn python_match_keeps_other_filters_and_deduplication() {
    let (_dir, store) = temp();
    let mut j = job("fallback");
    j.title = "后端研发".into();
    j.tags = "FASTAPI".into();
    let run = |opt: &Options| {
        let page = MockPage {
            jobs: vec![j.clone()],
            description: "Python 服务",
            ..Default::default()
        };
        let (result, stats, actions, _, _) = simulate(&store, opt, page);
        assert!(result.is_ok());
        (stats.matched, stats.contacted, actions)
    };
    for opt in [
        Options {
            salary_k: 25,
            ..options()
        },
        Options {
            allow_python_alternatives: false,
            ..options()
        },
        Options {
            keyword_mode: "包含全部关键词".into(),
            ..options()
        },
    ] {
        assert_eq!(run(&opt), (0, 0, vec!["cards".into()]));
    }
    let collect = Options {
        auto_contact: false,
        fetch_detail: false,
        ..options()
    };
    assert_eq!(run(&collect), (1, 0, vec!["cards".into()]));
    assert_eq!(run(&options()).1, 1);
    assert_eq!(run(&options()), (0, 0, vec!["cards".into()]));
}

#[test]
fn analyze_a_collected_run_without_touching_contact_history() {
    use crate::archive::{Archive, read};
    let (_dir, store) = temp();
    let opt = Options {
        auto_contact: false,
        ..options()
    };
    let archive = RefCell::new(Archive::begin(&store, &opt).unwrap());
    let mut low = job("low");
    low.salary = "5-8K".into();
    low.education = "博士".into();
    let mut phd = job("phd");
    phd.education = "博士".into();
    let good = job("good");
    let page = MockPage {
        jobs: vec![low, phd, good.clone(), good],
        ..MockPage::default()
    };
    let mut run = Run {
        page,
        opt: &opt,
        store: &store,
        stop: &AtomicBool::new(false),
        stats: Stats::default(),
        emit: &|event| {
            archive.borrow_mut().record(&event).unwrap();
        },
    };
    let message = run.execute().unwrap();
    assert!(!run.page.actions.iter().any(|s| s == "contact"));
    assert_eq!(read(&store, "summary", json!({})).unwrap()["ended"], false);
    archive
        .borrow_mut()
        .record(&Event::Finished {
            message,
            error: false,
            login_required: false,
            resume_query: None,
        })
        .unwrap();
    drop(archive);
    let runs = read(&store, "runs", json!({})).unwrap();
    let id = &runs["items"][0]["run_id"];
    assert!(id.is_string());
    let summary = read(&store, "summary", json!({"run_id":id})).unwrap();
    assert_eq!(summary["evaluated"], 3);
    assert_eq!(summary["matched"], 1);
    assert_eq!(summary["skip_categories"], json!({"薪资":1,"学历":1}));
    assert_eq!(
        summary["by_query"],
        json!([{"query":"Python","skipped":2,"matched":1}])
    );
    assert_eq!(summary["ended"], true);
    let first = read(&store, "jobs", json!({"limit":1,"outcome":"skipped"})).unwrap();
    assert_eq!(first["total"], 2);
    assert_eq!(first["next_offset"], 1);
    let second = read(&store, "jobs", json!({"offset":1,"outcome":"skipped"})).unwrap();
    assert_eq!(second["items"][0]["category"], "学历");
    let jobs = read(&store, "jobs", json!({"outcome":"matched"})).unwrap();
    assert!(jobs["items"][0].get("description").is_none());
    let detail = read(
        &store,
        "jobs",
        json!({"include_description":true,"query":"rust"}),
    )
    .unwrap();
    assert_eq!(detail["items"][0]["description"], "需要 Rust");
    assert_eq!(
        read(&store, "logs", json!({"query":"跳过 Python"})).unwrap()["total"],
        2
    );
    assert!(read(&store, "jobs", json!({"run_id":"../../"})).is_err());
    assert!(!store.path().exists());
}

#[test]
fn boss_native_filters_map_limits_job_type_and_company_scales() {
    let mut opt = Options {
        job_type: "全职".into(),
        company_scales: vec!["500-999人".into(), "20-99人".into(), "20-99人".into()],
        salary_mode: "最低薪资不低于".into(),
        salary_k: 12,
        salary_max_enabled: true,
        salary_max: 20,
        experiences: vec!["1-3年".into()],
        educations: vec!["本科".into()],
        ..options()
    };
    opt.normalize();
    assert_eq!(opt.company_scales, ["20-99人", "500-999人"]);
    let url = &opt.urls().unwrap()[0].1;
    let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(params.get("jobType").map(String::as_str), Some("1901"));
    assert_eq!(params.get("salary").map(String::as_str), Some("405"));
    assert_eq!(
        params.get("experience").map(String::as_str),
        Some("101,108,102,103,104")
    );
    assert_eq!(
        params.get("degree").map(String::as_str),
        Some("209,208,206,202,203")
    );
    assert_eq!(params.get("scale").map(String::as_str), Some("302,304"));

    // Local company_scales fallback rejects mismatched explicit tags and allows missing card tags.
    let mut j = job("scale");
    j.salary = "12-18K".into();
    assert!(j.reject(&opt).is_none());
    j.company_profile.scale = "0-20人".into();
    assert!(j.reject(&opt).unwrap().contains("公司规模"));
    j.company_profile.scale = "500-999人".into();
    assert!(j.reject(&opt).is_none());

    // Selecting all scales or top limits omits redundant BOSS parameters.
    opt.company_scales = SCALES.iter().map(|(s, _)| (*s).to_owned()).collect();
    opt.experiences = vec!["10年以上".into()];
    opt.educations = vec!["博士".into()];
    opt.job_type = "不限".into();
    opt.salary_max_enabled = false;
    let url = &opt.urls().unwrap()[0].1;
    let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    for key in ["jobType", "salary", "experience", "degree", "scale"] {
        assert!(!params.contains_key(key), "unexpected {key}");
    }

    // Manual BOSS salary override works even without ceiling, and disabling use_boss_filters clears all.
    opt.boss_salary = "10-20K".into();
    assert_eq!(opt.boss_salary_bucket(), Some(("10-20K", "405")));
    opt.use_boss_filters = false;
    assert!(opt.boss_filter_params().is_empty());
}

#[test]
fn automatic_boss_salary_bucket_never_drops_locally_accepted_offers() {
    let bucket_bounds = |code: &str| -> (u16, u16) {
        match code {
            "402" => (0, 3),
            "403" => (3, 5),
            "404" => (5, 10),
            "405" => (10, 20),
            "406" => (20, 50),
            "407" => (50, u16::MAX),
            _ => unreachable!(),
        }
    };
    for mode in ["最高月薪不低于", "最低薪资不低于", "薪资范围包含"] {
        for target in [1, 2, 3, 4, 5, 8, 10, 11, 15, 19, 20, 25, 49, 50, 51, 60] {
            for max in [0, 3, 5, 10, 15, 20, 25, 50, 60] {
                if max != 0 && max <= target {
                    continue;
                }
                let opt = Options {
                    salary_mode: mode.into(),
                    salary_k: target,
                    salary_max_enabled: max != 0,
                    salary_max: max.max(20),
                    ..options()
                };
                opt.validate().unwrap();
                let Some((label, code)) = opt.boss_salary_bucket() else {
                    continue;
                };
                let (b_low, b_high) = bucket_bounds(code);
                for low in 1..=70u16 {
                    for high in low..=70u16 {
                        let mut j = job("pay");
                        j.salary = format!("{low}-{high}K");
                        if j.reject(&opt).is_none() {
                            let overlaps = if low == high {
                                low >= b_low && low <= b_high
                            } else {
                                high > b_low && low < b_high
                            };
                            assert!(
                                overlaps,
                                "{mode} target={target} max={max} picked {label}({code}) but missed {low}-{high}K"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn yupao_cities_and_keywords_never_inherit_boss_filters() {
    let legacy: Options = serde_json::from_value(json!({"city":"上海"})).unwrap();
    assert_eq!(legacy.platform, Platform::Boss);
    assert_eq!(legacy.city_code(), Some("101020100"));
    for (city, id) in [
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
    ] {
        let o = Options {
            platform: Platform::Yupao,
            city: city.into(),
            query: "C++ & Rust，后端，后端".into(),
            use_boss_filters: true,
            search_title_keywords: false,
            ..options()
        };
        assert_eq!(o.city_code(), Some(id));
        assert!(o.boss_filter_params().is_empty());
        let urls = o.urls().unwrap();
        assert_eq!(urls.len(), 2);
        assert_eq!(
            urls[0].1.as_str(),
            format!("https://www.yupao.com/topic/a{id}c0/?keywords=C%2B%2B+%26+Rust")
        );
        assert_eq!(urls[1].0, "后端");
    }
}

#[test]
fn yupao_job_identity_is_scoped_to_a_valid_public_link() {
    let mut y = job("123");
    y.link = "https://www.yupao.com/zhaogong/123/AB_2-3.html?recallAddressId=22".into();
    assert_eq!(y.key(), "/zhaogong/123.html");
    assert_ne!(y.key(), job("123").key());
    for bad in [
        "http://www.yupao.com/zhaogong/123.html",
        "https://www.yupao.com.evil.example/zhaogong/123.html",
        "https://www.yupao.com/zhaogong/0.html",
        "https://www.yupao.com/y/123.html",
        "https://www.yupao.com/job_detail/123.html",
        "https://www.zhipin.com/zhaogong/123.html",
    ] {
        assert!(job_url(bad).is_none());
    }
    let (_dir, store) = temp();
    let o = Options {
        platform: Platform::Yupao,
        ..options()
    };
    let (r, _, a, _, _) = simulate(&store, &o, MockPage::default());
    assert!(r.is_err());
    assert!(!a.iter().any(|v| v == "contact"));
    let mut dup = y.clone();
    dup.link = "https://www.yupao.com/zhaogong/123.html".into();
    let (r, s, a, _, _) = simulate(
        &store,
        &o,
        MockPage {
            jobs: vec![y, dup],
            ..MockPage::default()
        },
    );
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(s.contacted, 1);
    assert_eq!(a.iter().filter(|v| *v == "contact").count(), 1);
}

fn batch(platform: Platform, n: usize) -> MockPage<'static> {
    MockPage {
        jobs: (1..=n)
            .map(|i| {
                let mut j = job(&i.to_string());
                if platform == Platform::Yupao {
                    j.link = format!("https://www.yupao.com/zhaogong/{i}.html");
                }
                j
            })
            .collect(),
        ..MockPage::default()
    }
}

#[test]
fn both_run_concurrently_with_two_independent_hundreds_and_one_archive() {
    let (_tmp, store) = temp();
    let opt = Options {
        platform: Platform::Both,
        max_contacts: 100,
        max_results: 150,
        ..options()
    };
    let stop = AtomicBool::new(false);
    let archive = std::sync::Mutex::new(crate::archive::Archive::begin(&store, &opt).unwrap());
    let pages = [Platform::Boss, Platform::Yupao].map(|p| Ok(batch(p, 105)));
    let result = run_both(pages, &opt, &store, &stop, &|event| {
        archive.lock().unwrap().record(&event).unwrap()
    })
    .unwrap();
    assert!(result.contains("BOSS 100/100，鱼泡 100/100"));
    assert!(!store.recover().unwrap());
    assert_eq!(store.contacted().unwrap().0.len(), 200);
    let h = store.history().unwrap();
    assert_eq!(h.invalid, 0);
    for name in ["boss", "yupao"] {
        assert_eq!(
            h.records
                .iter()
                .filter(|r| r.search["platform"] == name && r.job.status == NEW)
                .count(),
            100
        );
    }
    let summary = crate::archive::read(&store, "summary", json!({})).unwrap();
    assert_eq!(summary["contacted"], 200);
    for site in ["boss", "yupao"] {
        assert_eq!(summary["by_platform"][site]["contacted"], 100);
    }
}

#[test]
fn a_blocked_or_exhausted_platform_cannot_borrow_or_cancel_the_other_budget() {
    for problem in ["navigate", "limited", "unknown", "empty"] {
        let (_tmp, store) = temp();
        let opt = Options {
            platform: Platform::Both,
            max_contacts: 3,
            ..options()
        };
        let mut boss = batch(Platform::Boss, 4);
        match problem {
            "navigate" => boss.login_at = Some("navigate"),
            "limited" => boss.button = "limit",
            "unknown" => boss.outcome = "waiting",
            _ => boss.jobs.clear(),
        }
        let other = batch(Platform::Yupao, 7);
        let result = run_both(
            [Ok(boss), Ok(other)],
            &opt,
            &store,
            &AtomicBool::new(false),
            &|_| {},
        );
        assert_eq!(result.is_err(), problem != "empty", "{problem} {result:?}");
        let history = store.history().unwrap();
        assert_eq!(
            history
                .records
                .iter()
                .filter(|r| r.job.status == NEW && r.search["platform"] == "yupao")
                .count(),
            3
        );
        assert_eq!(
            history
                .records
                .iter()
                .filter(|r| r.job.status == UNKNOWN)
                .count(),
            usize::from(problem == "unknown")
        );
    }
}

#[test]
fn two_pending_intents_can_be_recovered_without_resending_or_overwriting() {
    let (_tmp, store) = temp();
    for site in [Platform::Boss, Platform::Yupao] {
        store
            .begin_contact(&batch(site, 1).jobs[0], &options().on(site))
            .unwrap();
    }
    assert!(store.recover().unwrap());
    assert!(!store.recover().unwrap());
    assert_eq!(store.contacted().unwrap().0.len(), 2);
    let opt = options().on(Platform::Both);
    let cases = [Platform::Boss, Platform::Yupao].map(|p| Ok(batch(p, 1)));
    run_both(cases, &opt, &store, &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!(store.history().unwrap().records.len(), 2);
}

#[test]
fn per_platform_archive_does_not_mix_search_words() {
    let (_tmp, store) = temp();
    let opt = options().on(Platform::Both);
    let mut archive = crate::archive::Archive::begin(&store, &opt).unwrap();
    let mut send = |platform, event| {
        archive
            .record(&Event::Platform {
                platform,
                event: Box::new(event),
            })
            .unwrap()
    };
    send(Platform::Boss, Event::Search("Python".into()));
    send(Platform::Yupao, Event::Search("全栈".into()));
    send(Platform::Boss, Event::Job(Box::new(job("alpha"))));
    send(
        Platform::Yupao,
        Event::Job(Box::new(batch(Platform::Yupao, 1).jobs.remove(0))),
    );
    let items = crate::archive::read(&store, "jobs", json!({})).unwrap();
    assert_eq!(items["items"][0]["query"], "Python");
    assert_eq!(items["items"][1]["query"], "全栈");
}

#[test]
fn native_yupao_bands_and_settlements_are_scoped_and_roundtrip() {
    let mut o = Options {
        platform: Platform::Both,
        city: "上海".into(),
        salary_mode: "最高月薪不低于".into(),
        salary_k: 10,
        salary_max_enabled: true,
        salary_max: 23,
        ..options()
    };
    assert!(o.yupao_salary_bucket().is_none());
    for pay in ["8千-1.2万/月", "1.2-2.2万/月"] {
        let mut j = job("test");
        j.salary = pay.into();
        assert_eq!(j.reject(&o), None);
    }
    o.yupao_settlement = "月结".into();
    let boss = o.on(Platform::Boss);
    assert!(boss.yupao_filters().is_null());
    assert!(!boss.urls().unwrap()[0].1.path().contains("p_"));
    o.platform = Platform::Yupao;
    assert_eq!(o.urls().unwrap()[0].1.path(), "/topic/a25c0/p_3007/");
    o.salary_k = 11;
    o.salary_max = 20;
    assert_eq!(
        o.urls().unwrap()[0].1.path(),
        "/topic/a25c0/p_3007s_10000_20000/"
    );
    for (label, code) in &YUPAO_SALARIES[2..] {
        o.yupao_salary = label.to_string();
        assert_eq!(o.yupao_filters()["salary"], *code);
        assert!(
            o.urls().unwrap()[0]
                .1
                .path()
                .ends_with(&format!("s_{code}/"))
        );
    }
    o.use_yupao_filters = false;
    assert_eq!(o.urls().unwrap()[0].1.path(), "/topic/a25c0/");
    assert!(o.yupao_filters().is_null());
    o.yupao_salary = "../".into();
    assert!(o.urls().is_err());
}
#[test]
fn automatic_yupao_salary_never_selects_an_uncovered_band() {
    let mut opt = Options {
        platform: Platform::Yupao,
        salary_max_enabled: true,
        ..options()
    };
    for mode in ["薪资范围包含", "最低薪资不低于", "最高月薪不低于"] {
        opt.salary_mode = mode.into();
        for target in 1..=60 {
            opt.salary_k = target;
            for top in target + 1..=61 {
                opt.salary_max = top;
                if let Some((_, code)) = opt.yupao_salary_bucket() {
                    let (lo, hi) = code.split_once('_').unwrap();
                    let l = lo.parse::<u32>().unwrap() / 1000;
                    let h = if hi == "1" {
                        201
                    } else {
                        hi.parse::<u32>().unwrap() / 1000
                    };
                    assert!(l <= target as u32 && (target as u32) < h);
                    assert!(mode == "薪资范围包含" || top as u32 <= h);
                }
            }
        }
    }
}
