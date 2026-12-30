use crate::{
    model::{
        BOSS_SALARIES, CITIES, EDU, EXP, JOB_TYPES, Options, SCALES, SETTLEMENTS, YUPAO_SALARIES,
    },
    store::Store,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

// A version marker for optimistic concurrency, never used for authorization.
pub fn revision(value: &impl serde::Serialize) -> String {
    let mut hasher = DefaultHasher::new();
    serde_json::to_vec(value)
        .expect("serializable settings")
        .hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub fn check_revision(store: &Store, expected: &str) -> Result<()> {
    ensure!(
        revision(&store.load()?) == expected,
        "条件已在其他窗口更新，请刷新条件后再操作"
    );
    Ok(())
}

fn choices(description: &str, labels: &[&str]) -> Value {
    json!({"type":"string","description":description,"enum":labels})
}
fn level(description: &str, labels: &[&str]) -> Value {
    json!({"type":"array","description":description,"items":choices("请选择一个档位", labels),"minItems":1,"maxItems":1})
}
fn multi_choices(description: &str, labels: &[&str]) -> Value {
    json!({"type":"array","description":description,"items":choices("可选档位", labels),"minItems":0,"maxItems":labels.len()})
}
fn words(description: &str) -> Value {
    json!({"type":"array","description":description,"items":{"type":"string","minLength":1}})
}
fn toggle(description: &str) -> Value {
    json!({"type":"boolean","description":description})
}
fn number(description: &str, maximum: u16) -> Value {
    json!({"type":"integer","description":description,"minimum":1,"maximum":maximum})
}

pub fn schema() -> Value {
    json!({"type":"object","additionalProperties":false,"minProperties":1,"properties":{
        "platform":choices("招聘平台。boss 为 BOSS 直聘，yupao 为鱼泡直聘，both 同时运行，每个平台独立计算上限", &["boss","yupao","both"]),
        "boss_source":choices("BOSS 岗位来源。search 仅搜索，recommend_first 先推荐再搜索，recommend 仅网页推荐。鱼泡始终按词搜索", &["search","recommend_first","recommend"]),
        "city":choices("工作城市", &CITIES.iter().map(|p| p.0).collect::<Vec<_>>()),
        "query":{"type":"string","minLength":1,"maxLength":300,"description":"搜索词，用逗号分隔。不会限制标题"},
        "title_keywords":words("替换标题关键词。空数组取消标题限制"),
        "search_title_keywords":toggle("将岗位名关键词加入搜索。关闭后只搜索 query，仍按岗位名筛选"),
        "append_titles":words("追加标题关键词，保留原有词"),
        "keyword_mode":choices("标题匹配方式", &["包含任一关键词","包含全部关键词"]),
        "salary_mode":choices("月薪门槛。能给到目标用最高月薪不低于，不限会同时关闭上下限", &["最高月薪不低于","最低薪资不低于","薪资范围包含","不限"]),
        "salary_k":number("目标月薪，单位 K",200),
        "salary_max_enabled":toggle("启用最高月薪排除线"),
        "salary_max":number("最高月薪达到该值就跳过，需高于目标，单位 K",200),
        "use_yupao_filters":toggle("同步鱼泡网页筛选，保留本地精筛"),
        "yupao_salary":choices("鱼泡原生单选档位，自动时只选可覆盖目标的档位", &YUPAO_SALARIES.iter().map(|p|p.0).collect::<Vec<_>>()),
        "yupao_settlement":choices("鱼泡结算方式，默认不限",&SETTLEMENTS.iter().map(|p|p.0).collect::<Vec<_>>()),
        "use_boss_filters":toggle("联动 BOSS 搜索页原生筛选栏（求职类型、薪资档位、经验、学历、公司规模），同时保留星使本地文本精筛"),
        "boss_salary":choices("BOSS 页面薪资预筛档位。自动表示仅在单一档位能无损覆盖目标时才勾选，避免漏掉高薪岗", &BOSS_SALARIES.iter().map(|p| p.0).collect::<Vec<_>>()),
        "job_type":choices("求职类型，按网站可用选项同步", &JOB_TYPES.iter().map(|p| p.0).collect::<Vec<_>>()),
        "company_scales":multi_choices("网站公司规模多选预筛，空数组表示不限", &SCALES.iter().map(|p| p.0).collect::<Vec<_>>()),
        "experiences":level("本人经验档位。经验不限仅接受无经验要求，不限表示不过滤", EXP),
        "educations":level("本人最高学历，接受该档及以下或学历不限", EDU),
        "skip_headhunters":toggle("跳过猎头"),
        "skip_kids_coding_teachers":toggle("排除少儿编程教学岗"),
        "skip_sales_roles":toggle("排除销售岗"),
        "skip_hardware_roles":toggle("按岗位名排除硬件开发、研发、设计及硬件工程师"),
        "skip_autosar_roles":toggle("按岗位名排除 AUTOSAR 岗位"),
        "skip_presales_roles":toggle("按岗位名排除售前工程师、售前顾问等岗位"),
        "skip_outsourced_java":toggle("岗位名同时标明 Java 和外包才排除，保留非外包及 JavaScript 岗位"),
        "hr_activity_mode":choices("招聘人活跃度", &["仅最近活跃","跳过较久活跃","不限"]),
        "requirement_block_keywords":words("替换全部岗位要求排除词。空数组清空"),
        "append_exclusions":words("追加岗位要求排除词，保留已有排除词"),
        "allow_python_alternatives":toggle("启用提到 Python 技术栈就匹配，具体优先级见 guide"),
        "fetch_detail":toggle("读取岗位详情。开启自动沟通或设置排除词时仍会读取"),
        "max_results":number("每个平台的匹配上限",1000),
        "max_scrolls":number("推荐列表和每个搜索词各自最多滚动轮数",100)
    }})
}

// Use the same allowlist and bounds for the CLI, MCP declarations and writes.
// Options::validate checks the resulting cross-field constraints.
fn check_field(key: &str, value: &Value, spec: &Value) -> Result<()> {
    let valid = match spec["type"].as_str() {
        Some("boolean") => value.is_boolean(),
        Some("integer") => value
            .as_u64()
            .is_some_and(|v| (1..=spec["maximum"].as_u64().unwrap()).contains(&v)),
        Some("string") => value.as_str().is_some_and(|s| {
            if let Some(values) = spec["enum"].as_array() {
                values.contains(value)
            } else {
                !s.trim().is_empty() && !s.contains(['\r', '\n']) && s.encode_utf16().count() <= 300
            }
        }),
        Some("array") => value.as_array().is_some_and(|items| {
            if let Some(values) = spec["items"]["enum"].as_array() {
                let min = spec["minItems"].as_u64().unwrap_or(0) as usize;
                let max = spec["maxItems"].as_u64().unwrap_or(u64::MAX) as usize;
                (min..=max).contains(&items.len()) && items.iter().all(|v| values.contains(v))
            } else {
                items.iter().all(|v| {
                    v.as_str()
                        .is_some_and(|s| !s.trim().is_empty() && !s.contains(['\n', '\r']))
                })
            }
        }),
        _ => false,
    };
    ensure!(valid, "条件 {key} 不符合要求，请参照 {spec}");
    Ok(())
}

fn patch(current: &Options, edits: &Value) -> Result<Options> {
    let fields = edits
        .as_object()
        .filter(|m| !m.is_empty())
        .context("patch 必须是非空对象")?;
    let rules = schema();
    let mut candidate = json!(current);
    for (key, value) in fields {
        let spec = rules["properties"]
            .get(key)
            .with_context(|| format!("未知或不可修改的条件 {key}"))?;
        check_field(key, value, spec)?;
        match key.as_str() {
            "append_exclusions" | "append_titles" => {
                let target = if key == "append_titles" {
                    "title_keywords"
                } else {
                    "requirement_block_keywords"
                };
                ensure!(!fields.contains_key(target), "不能同时追加和替换 {target}");
                candidate[target]
                    .as_array_mut()
                    .unwrap()
                    .extend_from_slice(value.as_array().unwrap());
            }
            _ => candidate[key] = value.clone(),
        }
    }
    let mut updated: Options = serde_json::from_value(candidate)?;
    updated.normalize();
    updated.validate()?;
    // Preserve fields not included in the patch, including unnormalized GUI drafts.
    if !fields.contains_key("query") {
        updated.query.clone_from(&current.query);
    }
    if !fields.contains_key("title_keywords") && !fields.contains_key("append_titles") {
        updated.title_keywords.clone_from(&current.title_keywords);
    }
    if !fields.contains_key("requirement_block_keywords")
        && !fields.contains_key("append_exclusions")
    {
        updated
            .requirement_block_keywords
            .clone_from(&current.requirement_block_keywords);
    }
    Ok(updated)
}

fn visible(opt: &Options) -> Value {
    let mut v = json!(opt);
    let rules = schema();
    v.as_object_mut()
        .unwrap()
        .retain(|k, _| rules["properties"].get(k).is_some());
    v
}

fn describe(opt: &Options) -> Value {
    let mut result = json!({
        "filters":visible(opt),
        "boss_filters":opt.boss_filter_summary(),
        "yupao_filters":opt.yupao_filter_summary(),
        "auto_contact":opt.auto_contact,
        "personal_browser":opt.personal_browser
    });
    let plan = if opt.platform == crate::model::Platform::Both {
        result["limits_per_platform"] = json!({"matched":opt.max_results,"contacted":if opt.auto_contact {opt.max_contacts} else {0}});
        result["yupao_search_order"] = json!(opt.search_words());
        opt.on(crate::model::Platform::Boss).urls()
    } else {
        opt.urls()
    };
    match opt.validate().and(plan) {
        Ok(plan) => {
            result["search_order"] = json!(plan.into_iter().map(|(q, _)| q).collect::<Vec<_>>());
            result["salary"] = json!(opt.salary_preview().unwrap());
        }
        Err(e) => result["validation_error"] = json!(e.to_string()),
    }
    result
}

pub fn get(store: &Store) -> Result<Value> {
    let mut opt = store.load()?;
    opt.normalize();
    Ok(describe(&opt))
}

pub fn change(store: &Store, edits: &Value, expected: Option<&str>) -> Result<Value> {
    let _lock = if expected.is_some() {
        std::fs::create_dir_all(&store.0)?;
        Some(store.lock()?)
    } else {
        None
    };
    let current = store.load()?;
    let next = patch(&current, edits)?;
    let preview_id = revision(&(&current, &next));
    let mut old = current;
    old.normalize();
    let before = visible(&old);
    let mut normalized = next.clone();
    normalized.normalize();
    let mut result = describe(&normalized);
    let mut changes = json!({});
    for (key, value) in result["filters"].as_object().unwrap() {
        if before[key] != *value {
            changes[key] = json!({"from":before[key],"to":value});
        }
    }
    if let Some(id) = expected {
        ensure!(id == preview_id, "条件或修改内容已变化，请重新读取并预览");
        if changes != json!({}) {
            store.save(&next)?;
        }
    }
    result["changes"] = changes;
    result["applied"] = json!(expected.is_some());
    result["preview_id"] = json!(preview_id);
    Ok(result)
}
