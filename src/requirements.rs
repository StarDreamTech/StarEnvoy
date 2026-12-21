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

impl Job {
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
