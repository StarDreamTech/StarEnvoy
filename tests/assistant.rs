use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn run(dir: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_starenvoy"))
        .env("STARENVOY_DATA_DIR", dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn cli(dir: &Path, args: &[&str], params: Value) -> Value {
    let out = run(dir, args, &params.to_string());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("settings.json"),
        json!({
            "city":"深圳","personal_browser":true,"auto_contact":false,
            "requirement_block_keywords":["外包"],"query":"Python，python",
            "title_keywords":["全栈","Python"]
        })
        .to_string(),
    )
    .unwrap();
    dir
}

#[test]
fn preview_apply_preserves_unrelated_fields_and_detects_competing_writers() {
    let temp = fixture();
    let dir = temp.path();
    let file = dir.join("settings.json");
    let before = fs::read(&file).unwrap();
    let patch = json!({"salary_mode":"最高月薪不低于","salary_k":10,"salary_max_enabled":true,
        "salary_max":23,"append_exclusions":[" 外包 ","夜班"],"educations":["本科"],"city":"上海"});
    let preview = cli(dir, &["config", "preview", "-"], json!({"patch":patch}));
    assert_eq!(preview["search_order"], json!(["Python", "全栈"]));
    assert_eq!(preview["salary"]["pass"], json!(["8–12K", "12–20K"]));
    assert_eq!(
        preview["changes"]["city"],
        json!({"from":"深圳","to":"上海"})
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    let apply = json!({"patch":patch,"preview_id":preview["preview_id"]});
    let mut changed = apply.clone();
    changed["patch"]["city"] = json!("杭州");
    assert!(
        !run(dir, &["config", "apply", "-"], &changed.to_string())
            .status
            .success()
    );
    let lock = fs::File::create(dir.join("run.lock")).unwrap();
    lock.try_lock().unwrap();
    assert!(
        !run(dir, &["config", "apply", "-"], &apply.to_string())
            .status
            .success()
    );
    drop(lock);
    assert_eq!(fs::read(&file).unwrap(), before);
    let result = cli(dir, &["config", "apply", "-"], apply.clone());
    assert_eq!(result["applied"], true);
    let read = cli(dir, &["config", "get"], Value::Null);
    assert_eq!(read["filters"], preview["filters"]);
    assert_eq!(
        read["filters"]["requirement_block_keywords"],
        json!(["外包", "夜班"])
    );
    assert_eq!(read["personal_browser"], true);
    assert_eq!(read["auto_contact"], false);
    assert!(
        !run(dir, &["config", "apply", "-"], &apply.to_string())
            .status
            .success()
    );
    assert!(!dir.join("contact_history.jsonl").exists());
}

#[test]
fn title_exclusions_and_query_only_search_round_trip_without_rewriting_titles() {
    let temp = fixture();
    let dir = temp.path();
    let current = cli(dir, &["config", "get"], Value::Null);
    assert_eq!(current["filters"]["search_title_keywords"], true);
    assert_eq!(current["filters"]["skip_outsourced_java"], false);
    let patch = json!({"query":"AI开发，FastAPI，fastapi","search_title_keywords":false,
        "skip_hardware_roles":true,"skip_autosar_roles":true,
        "skip_presales_roles":true,"skip_outsourced_java":true});
    let preview = cli(dir, &["config", "preview", "-"], json!({"patch":patch}));
    assert_eq!(preview["search_order"], json!(["AI开发", "FastAPI"]));
    assert_eq!(
        preview["filters"]["title_keywords"],
        current["filters"]["title_keywords"]
    );
    assert_eq!(preview["changes"].as_object().unwrap().len(), 6);
    cli(
        dir,
        &["config", "apply", "-"],
        json!({"patch":patch,"preview_id":preview["preview_id"]}),
    );
    let read = cli(dir, &["config", "get"], Value::Null);
    assert_eq!(read["filters"], preview["filters"]);
    assert_eq!(read["search_order"], preview["search_order"]);
}

#[test]
fn invalid_fields_cannot_silently_change_settings() {
    let temp = fixture();
    let dir = temp.path();
    let file = dir.join("settings.json");
    let before = fs::read(&file).unwrap();
    for edits in [
        json!({}),
        json!({"city":"不存在"}),
        json!({"auto_contact":true}),
        json!({"personal_browser":false}),
        json!({"salary_k":"10"}),
        json!({"salary_max_enabled":true,"salary_max":10,"salary_k":10}),
        json!({"max_scrolls":0}),
        json!({"educations":["不限","本科"]}),
        json!({"append_titles":["前端"],"title_keywords":[]}),
        json!({"query":" \n "}),
        json!({"salary_k":10,"salry_k":10}),
    ] {
        let out = run(
            dir,
            &["config", "preview", "-"],
            &json!({"patch":edits}).to_string(),
        );
        assert!(!out.status.success(), "{edits}");
        assert!(out.stdout.is_empty());
        assert!(serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"].is_string());
    }
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[test]
fn mcp_stdio_recovers_from_errors_and_shares_cli_settings() {
    let temp = fixture();
    let dir = temp.path();
    let patch = json!({"city":"成都"});
    let id = cli(dir, &["config", "preview", "-"], json!({"patch":patch}))["preview_id"].clone();
    let requests = [
        json!({"id":0,"method":"tools/list"}),
        json!({"id":"init","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"tests","version":"1"}}}),
        json!({"method":"notifications/initialized"}),
        json!({"id":2,"method":"tools/list"}),
        json!({"method":"tools/call","params":{"name":"starenvoy_apply","arguments":{"patch":patch,"preview_id":id}}}),
        json!({"id":3,"method":"tools/call","params":{"name":"starenvoy_get"}}),
        json!({"id":4,"method":"tools/call","params":{"name":"starenvoy_apply","arguments":{"patch":patch}}}),
        json!({"id":5,"method":"tools/call","params":{"name":"starenvoy_apply","arguments":{"patch":patch,"preview_id":id}}}),
        json!({"id":6,"method":"tools/call","params":{"name":"unknown"}}),
        json!({"id":7,"method":"ping"}),
    ];
    let mut input = String::from("bad json\n");
    for mut req in requests {
        req["jsonrpc"] = json!("2.0");
        input.push_str(&format!("{req}\n"));
    }
    let out = run(dir, &["mcp"], &input);
    assert!(out.status.success());
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), 9);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["error"]["code"], -32002);
    assert_eq!(replies[2]["id"], "init");
    assert_eq!(replies[2]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[3]["result"]["tools"].as_array().unwrap().len(), 11);
    assert_eq!(
        replies[4]["result"]["structuredContent"]["filters"]["city"],
        "深圳"
    );
    assert_eq!(replies[5]["result"]["isError"], true);
    assert_eq!(replies[6]["result"]["structuredContent"]["applied"], true);
    assert_eq!(replies[7]["error"]["code"], -32602);
    assert_eq!(replies[8]["result"], json!({}));
    assert_eq!(
        cli(dir, &["config", "get"], Value::Null)["filters"]["city"],
        "成都"
    );
}

#[test]
fn skill_install_is_repeatable_and_protects_customizations() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let cmd = ["skill", "install", dir.to_str().unwrap()];
    let first = cli(dir, &cmd, Value::Null);
    assert_eq!(first, cli(dir, &cmd, Value::Null));
    let target = dir.join("starenvoy-assistant/SKILL.md");
    assert!(
        fs::read_to_string(&target)
            .unwrap()
            .contains("starenvoy_preview")
    );
    assert!(dir.join("starenvoy-assistant/agents/openai.yaml").is_file());
    fs::write(&target, "local").unwrap();
    assert!(!run(dir, &cmd, "").status.success());
    assert_eq!(fs::read_to_string(target).unwrap(), "local");
    assert!(!dir.join("settings.json").exists());
}

#[test]
fn legacy_history_is_available_without_new_runs_or_recruiter_details() {
    let temp = fixture();
    let dir = temp.path();
    let history = dir.join("contact_history.jsonl");
    fs::write(&history,"bad json\n{\"recorded_at\":\"2026-01-02\",\"title\":\"Python 全栈\",\"status\":\"已发起沟通\",\"hr\":{\"name\":\"姓名\"},\"link\":\"https://www.zhipin.com/job_detail/mock.html?test=1\"}\n").unwrap();
    let paths = cli(dir, &["data", "paths"], Value::Null);
    assert_eq!(paths["history"], json!(history));
    assert_eq!(cli(dir, &["data", "runs"], Value::Null)["total"], 0);
    let old = cli(dir, &["data", "history", "-"], json!({"query":"全栈"}));
    assert_eq!(old["total"], 1);
    assert_eq!(old["invalid"], 1);
    assert!(!old.to_string().contains("姓名"));
    assert!(!old.to_string().contains("test=1"));
    assert!(!run(dir, &["data", "summary"], "").status.success());
    assert!(!dir.join("runs").exists());
}

#[test]
fn boss_native_filters_round_trip_and_validate_via_cli() {
    let temp = fixture();
    let dir = temp.path();
    let current = cli(dir, &["config", "get"], Value::Null);
    assert_eq!(current["filters"]["use_boss_filters"], true);
    assert_eq!(current["filters"]["boss_salary"], "自动");
    assert_eq!(current["filters"]["job_type"], "不限");
    assert_eq!(current["filters"]["company_scales"], json!([]));

    let patch = json!({
        "job_type": "全职",
        "boss_salary": "10-20K",
        "company_scales": ["1000-9999人", "100-499人"]
    });
    let preview = cli(dir, &["config", "preview", "-"], json!({"patch":patch}));
    assert_eq!(
        preview["filters"]["company_scales"],
        json!(["100-499人", "1000-9999人"])
    );
    assert!(
        preview["boss_filters"]
            .as_str()
            .unwrap()
            .contains("求职类型=全职")
    );
    assert!(
        preview["boss_filters"]
            .as_str()
            .unwrap()
            .contains("薪资=10-20K")
    );
    cli(
        dir,
        &["config", "apply", "-"],
        json!({"patch":patch,"preview_id":preview["preview_id"]}),
    );

    // Clearing company_scales with an empty array works.
    let clear = json!({"company_scales": [], "use_boss_filters": false});
    let p2 = cli(dir, &["config", "preview", "-"], json!({"patch":clear}));
    cli(
        dir,
        &["config", "apply", "-"],
        json!({"patch":clear,"preview_id":p2["preview_id"]}),
    );
    let read = cli(dir, &["config", "get"], Value::Null);
    assert_eq!(read["filters"]["company_scales"], json!([]));
    assert_eq!(read["filters"]["use_boss_filters"], false);

    for bad in [
        json!({"job_type": "实习"}),
        json!({"boss_salary": "15-25K"}),
        json!({"company_scales": ["50-100人"]}),
    ] {
        assert!(
            !run(
                dir,
                &["config", "preview", "-"],
                &json!({"patch":bad}).to_string()
            )
            .status
            .success(),
            "{bad}"
        );
    }
}

#[test]
fn platform_change_is_previewed_and_persisted_without_overwriting_boss_preferences() {
    let tmp = fixture();
    let dir = tmp.path();
    let patch = json!({"platform":"yupao"});
    let plan = cli(dir, &["config", "preview", "-"], json!({"patch":patch}));
    assert_eq!(
        plan["changes"]["platform"],
        json!({"from":"boss","to":"yupao"})
    );
    cli(
        dir,
        &["config", "apply", "-"],
        json!({"patch":patch,"preview_id":plan["preview_id"]}),
    );
    let saved: Value =
        serde_json::from_slice(&fs::read(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["platform"], "yupao");
    assert_eq!(saved["city"], "深圳");
    assert_eq!(saved["auto_contact"], false);
    assert!(
        !run(
            dir,
            &["config", "preview", "-"],
            r#"{"patch":{"platform":"other"}}"#
        )
        .status
        .success()
    );
}

#[test]
fn recommendation_preview_lists_separate_sources_and_preserves_keywords() {
    let tmp = fixture();
    let dir = tmp.path();
    for (source, plan) in [
        ("recommend", json!(["BOSS 推荐"])),
        ("recommend_first", json!(["BOSS 推荐", "Python", "全栈"])),
    ] {
        let patch = json!({"platform":"both","boss_source":source});
        let p = cli(dir, &["config", "preview", "-"], json!({"patch":patch}));
        assert_eq!(p["search_order"], plan);
        assert_eq!(p["yupao_search_order"], json!(["Python", "全栈"]));
        let saved = cli(
            dir,
            &["config", "apply", "-"],
            json!({"patch":patch,"preview_id":p["preview_id"]}),
        );
        assert_eq!(saved["filters"]["boss_source"], source);
        assert_eq!(saved["filters"]["query"], "Python，python");
        assert_eq!(saved["auto_contact"], false);
    }
    assert!(
        !run(
            dir,
            &["config", "preview", "-"],
            r#"{"patch":{"boss_source":"forged"}}"#
        )
        .status
        .success()
    );
}

#[test]
fn both_sites_share_the_search_order_but_show_independent_limits() {
    let dir = fixture();
    let plan = cli(
        dir.path(),
        &["config", "preview", "-"],
        json!({"patch":{"platform":"both","max_results":100}}),
    );
    assert_eq!(plan["filters"]["platform"], "both");
    assert_eq!(plan["search_order"], json!(["Python", "全栈"]));
    assert_eq!(plan["limits_per_platform"]["matched"], 100);
    assert_eq!(plan["limits_per_platform"]["contacted"], 0);
}

#[test]
fn native_yupao_preview_and_apply_preserve_boss_and_enforce_ranges() {
    let tmp = fixture();
    let dir = tmp.path();
    let patch = json!({"platform":"both","yupao_salary":"1万-2万","yupao_settlement":"月结","use_yupao_filters":true,"use_boss_filters":false});
    let plan = cli(dir, &["config", "preview", "-"], json!({"patch":patch}));
    assert!(plan["yupao_filters"].as_str().unwrap().contains("月结"));
    cli(
        dir,
        &["config", "apply", "-"],
        json!({"patch":patch,"preview_id":plan["preview_id"]}),
    );
    let read = cli(dir, &["config", "get"], Value::Null);
    assert_eq!(read["filters"]["yupao_salary"], "1万-2万");
    assert_eq!(read["filters"]["use_boss_filters"], false);
    for key in ["yupao_salary", "yupao_settlement"] {
        assert!(
            !run(
                dir,
                &["config", "preview", "-"],
                &json!({"patch":{(key):"invalid"}}).to_string()
            )
            .status
            .success()
        );
    }
}
