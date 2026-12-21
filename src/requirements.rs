use crate::model::{Job, Options};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, PartialEq)]
pub enum RequirementMatch<'a> {
    Clear,
    PythonAlternative,
    Blocked(&'a str),
}

impl Job {
    pub fn requirements<'a>(&self, opt: &'a Options) -> RequirementMatch<'a> {
        let words = &opt.requirement_block_keywords;
        if words.is_empty() {
            return RequirementMatch::Clear;
        }
        let body = self.detail.description.to_lowercase();
        let skills = self.detail.skills.to_lowercase();
        let benefits = self.detail.benefits.to_lowercase();
        let optional = std::cell::LazyCell::new(|| {
            opt.allow_python_alternatives && python_option(&body, &self.title, &skills)
        });
        let mut result = RequirementMatch::Clear;
        for word in words {
            let key = word.to_lowercase();
            if benefits.contains(&key) {
                return RequirementMatch::Blocked(word);
            }
            if !body.contains(&key) && !skills.contains(&key) {
                continue;
            }
            if matches!(key.as_str(), "spring boot" | "springboot") && *optional {
                result = RequirementMatch::PythonAlternative;
                continue;
            }
            return RequirementMatch::Blocked(word);
        }
        result
    }
}

// Only excuse the particular framework list that contains a Python choice.
// A second occurrence in a separate requirement must still be considered.
static FRAMEWORK_LIST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:springboot|django|fastapi|flask)(?:(?:、|，|,|/|／|或者|或)(?:springboot|django|fastapi|flask))+").unwrap()
});
static LANGUAGE_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:(?:python(?:或|/|、)java|java(?:或|/|、)python)(?:至少一门|任选其一|任选一种|至少一种)(?:后端开发)?(?:语言|技术栈)?|(?:至少一种|任选一种)(?:服务端|后端)(?:开发)?语言(?:及框架)?)[：:]$").unwrap()
});
static STACK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:java|python|go|node\.?js|php|\.net|ruby|c#)(?:[：:/／])").unwrap()
});
static LANGUAGE_CHOICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"python或者?java|java或者?python|(?:python[/、]java|java[/、]python)(?:至少一门|至少一种|任选其一|任选一种)").unwrap()
});
static MANDATORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"双栈|均需|都需要|同时掌握|缺一不可|(?:必须|必需|必备|强制|硬性要求|精通|熟悉|掌握|熟练使用|主力|主要使用|基于)[^，,。；;\n]{0,10}java(?:[^a-z]|$)|java(?:为主|必须|必备|是硬性要求|不可替代|优先考虑|开发经验)|springboot(?:必须|必备|为主|不可替代)").unwrap()
});

fn python_framework(text: &str) -> bool {
    ["django", "fastapi", "flask"]
        .iter()
        .any(|name| text.contains(name))
}

fn mandatory(line: &str) -> bool {
    MANDATORY.is_match(&LANGUAGE_CHOICE.replace_all(line, "可选语言"))
}

fn inline_option(line: &str) -> bool {
    let mut count = 0;
    for list in FRAMEWORK_LIST.find_iter(line) {
        let text = list.as_str();
        if !text.contains("springboot") || !python_framework(text) {
            continue;
        }
        let before = &line[..list.start()];
        let after = &line[list.end()..];
        let example = before
            .trim_end_matches(['：', ':', '（', '('])
            .ends_with('如');
        let choice = text.contains('或')
            || ["至少一种", "任选其一", "任选一种", "任一", "之一"]
                .iter()
                .any(|m| {
                    before.ends_with(m)
                        || after.starts_with(m)
                        || after.starts_with(&format!("中的{m}"))
                });
        if (example || choice)
            && !["均需", "都要", "都需", "全部", "均要", "都必须"]
                .iter()
                .any(|m| after.starts_with(m))
        {
            count += text.matches("springboot").count();
        }
    }
    count > 0 && count == line.matches("springboot").count()
}

fn python_option(body: &str, title: &str, skills: &str) -> bool {
    let lines: Vec<String> = body
        .lines()
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_whitespace() && *c != '*')
                .collect::<String>()
                .trim_start_matches(['-', '•'])
                .to_owned()
        })
        .filter(|s| !s.is_empty())
        .collect();
    let title = title.to_lowercase().replace(' ', "");
    if title.contains("springboot")
        || title.replace("javascript", "").contains("java") && !title.contains("python")
        || mandatory(&title)
        || mandatory(&skills.replace(' ', ""))
    {
        return false;
    }
    let mut accepted = false;
    let mut index = 0;
    while index < lines.len() {
        let line = &lines[index];
        if LANGUAGE_HEADER.is_match(line) && !line.contains("springboot") && !mandatory(line) {
            let options: Vec<_> = lines[index + 1..]
                .iter()
                .take(6)
                .take_while(|s| STACK.is_match(s))
                .collect();
            if options
                .iter()
                .any(|s| s.starts_with("python") && python_framework(s))
                && options
                    .iter()
                    .any(|s| s.starts_with("java") && s.contains("springboot"))
                && options.iter().all(|s| {
                    !MANDATORY.is_match(s)
                        && (!s.contains("springboot")
                            || (s.starts_with("java") && s.matches("springboot").count() == 1))
                })
            {
                accepted = true;
                index += options.len() + 1;
                continue;
            }
        }
        if mandatory(line) {
            return false;
        }
        if line.contains("springboot") {
            if !inline_option(line) {
                return false;
            }
            accepted = true;
        }
        index += 1;
    }
    accepted
}
