use crate::model::{Job, Options};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, PartialEq)]
pub enum RequirementMatch<'a> {
    Clear,
    PythonStack(&'a str),
    Blocked(&'a str),
}

static PYTHON_STACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)python|fast[ \t-]*api|django|flask").unwrap());

// A product for children, a school's name or a mention of a teacher is not a teaching role.
static TEACHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"老师|教师|讲师|助教|教练|教员|辅导员|导师|授课|培训师|教学岗|编程教学$").unwrap()
});
static CHILDREN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)少儿|儿童|幼儿|青少年|小学|中学生|初高中|初中生|高中生|小朋友|孩子|小初高|学龄前|低龄|k[- ]?12|(?:^|[^0-9])(?:[3-9]|1[0-7])\s*[-~至到—]\s*(?:[4-9]|1[0-8])\s*岁").unwrap()
});
static CODING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)编程|程序设计|python|c\+\+|信息学|信奥|机器人|编码课程").unwrap()
});
static KIDS_COURSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)scratch|wedo|信奥|信息学奥赛|图形化编程").unwrap());
static TEACHING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?:负责|承担|开展|进行|担任|带班|辅导|指导)[^。；\n]{0,40}(?:授课|教学实施|课堂教学|课程教学|编程教学|上课|代课|带课|讲课)",
        r"|(?:为|给|面向|针对)[^。；\n]{0,24}(?:授课|教授|讲授|上课)",
        r"|(?:教授|讲授|教孩子|教小朋友)[^。；\n]{0,16}(?:编程|python|scratch|c\+\+)",
        r"|(?:编程|python|机器人)课程.{0,6}授课",
    )).unwrap()
});
static SOFTWARE_ROLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"开发|研发|后端|前端|全栈|工程师|产品经理|教师端|老师端|教学平台|教学系统").unwrap()
});

pub const SKIP_KIDS_CODING: &str = "跳过：少儿编程教学岗";
static SALES_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"销售(?:经理|代表|顾问|专员|主管|总监|工程师|助理|人员|岗|员|精英)|(?:电话|广告|渠道|网络|大客户|课程|软件)销售|销售(?:$|[（(【/·-])|业务员|电销").unwrap()
});
static SALES_DUTIES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:完成|达成|承担|负责)(?:公司下达的|个人|每月|月度|年度|团队|公司)?销售(?:任务|指标|业绩|目标)(?:[，。,、；！\s]|$)").unwrap()
});
static HARDWARE_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"硬件(?:开发|研发|设计|工程师|架构师)").unwrap());
static PRESALES_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"售前(?:技术|支持|工程师|顾问|咨询|架构|方案|解决方案|经理|专家|岗|$|[（(【/·-])")
        .unwrap()
});
static JAVA_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z])java(?:[^a-z]|$)").unwrap());
static NOT_OUTSOURCED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:非|不(?:是|属(?:于)?|做)?|无|拒绝)外包").unwrap());

impl Job {
    pub fn excluded_role(&self, opt: &Options) -> Option<&'static str> {
        // Check the role itself before a matching skill can qualify the job.
        let title = self.title.replace(char::is_whitespace, "");
        if opt.skip_hardware_roles && HARDWARE_TITLE.is_match(&title) {
            return Some("跳过：硬件开发岗");
        }
        if opt.skip_autosar_roles && title.to_ascii_lowercase().contains("autosar") {
            return Some("跳过：AUTOSAR 岗");
        }
        if opt.skip_presales_roles && PRESALES_TITLE.is_match(&title) {
            return Some("跳过：售前岗");
        }
        if opt.skip_outsourced_java
            && title.contains("外包")
            && JAVA_TITLE.is_match(&self.title)
            && !NOT_OUTSOURCED.is_match(&title)
        {
            return Some("跳过：Java 外包岗");
        }
        if opt.skip_kids_coding_teachers && self.kids_coding_teacher(&title) {
            return Some(SKIP_KIDS_CODING);
        }
        if opt.skip_sales_roles
            && ((SALES_TITLE.is_match(&title)
                && (!SOFTWARE_ROLE.is_match(&title)
                    || title.contains("销售工程师")
                    || title.ends_with("销售")))
                || (!SOFTWARE_ROLE.is_match(&title)
                    && SALES_DUTIES.is_match(&self.detail.description)))
        {
            return Some("跳过：销售岗");
        }
        None
    }

    fn kids_coding_teacher(&self, title: &str) -> bool {
        let teacher = TEACHER.is_match(title);
        if SOFTWARE_ROLE.is_match(title)
            && !["老师", "讲师", "教师", "教练", "助教"]
                .iter()
                .any(|role| title.ends_with(role))
        {
            return false;
        }
        let course = |text: &str| {
            KIDS_COURSE.is_match(text)
                || ((CHILDREN.is_match(text) || title.contains("初中") || title.contains("高中"))
                    && CODING.is_match(text))
        };
        if teacher && course(title) {
            return true;
        }
        let description = &self.detail.description;
        if description.is_empty() {
            return false;
        }
        // Require teaching duties for generic titles. A skills tag alone is insufficient.
        if !teacher && !TEACHING.is_match(description) {
            return false;
        }
        course(&format!("{title}\n{description}"))
    }

    pub fn requirements<'a>(&'a self, opt: &'a Options) -> RequirementMatch<'a> {
        // Never infer skills from the search term, employer or benefits.
        let stack = if opt.allow_python_alternatives {
            [
                &self.title,
                &self.tags,
                &self.detail.description,
                &self.detail.skills,
            ]
            .into_iter()
            .find_map(|field| PYTHON_STACK.find(field).map(|m| m.as_str()))
        } else {
            None
        };
        if !opt.requirement_block_keywords.is_empty() {
            let text = format!(
                "{}\n{}\n{}",
                self.detail.description, self.detail.skills, self.detail.benefits
            )
            .to_lowercase();
            for word in &opt.requirement_block_keywords {
                let key = word.to_lowercase();
                if stack.is_some() && matches!(key.as_str(), "spring boot" | "springboot") {
                    continue;
                }
                if text.contains(&key) {
                    return RequirementMatch::Blocked(word);
                }
            }
        }
        stack.map_or(RequirementMatch::Clear, RequirementMatch::PythonStack)
    }
}
