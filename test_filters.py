import main
import json
from dataclasses import replace
from tempfile import TemporaryDirectory
from pathlib import Path
from PySide6.QtWidgets import QApplication
from main import (
    Job,
    JobWorker,
    SearchOptions,
    append_contact_history,
    boss_browser_options,
    CONTACT_LIMIT_STATUS,
    decode_boss_text,
    detail_rejection_reason,
    job_from_history_record,
    job_matches,
    hr_rejection_reason,
    refresh_hr_status,
    parse_keywords,
    parse_line_keywords,
    parse_monthly_salary,
    search_queries,
)


def options(**changes: object) -> SearchOptions:
    values = {
        "city": "杭州",
        "city_code": "101210100",
        "query": "Python",
        "title_keywords": ("全栈", "Python后端"),
        "keyword_mode": "包含任一关键词",
        "salary_k": 12,
        "salary_mode": "最低薪资不低于",
        "salary_max_enabled": False,
        "salary_max": 0,
        "experiences": ("3-5年",),
        "educations": ("本科",),
        "max_results": 100,
        "max_scrolls": 30,
        "auto_contact": True,
        "contact_interval": 8,
    }
    values.update(changes)
    return SearchOptions(**values)


def test_salary_parser() -> None:
    assert parse_monthly_salary("12-20K·13薪") == (12, 20)
    assert parse_monthly_salary("200-300元/天") is None
    assert decode_boss_text("\ue033\ue031-\ue035\ue031K") == "20-40K"
    assert parse_monthly_salary(decode_boss_text("\ue033\ue031-\ue035\ue031K")) == (20, 40)
    assert decode_boss_text("1\ue03a-35K") == "19-35K"
    assert parse_monthly_salary("12000-17000元/月") == (12, 17)


def test_salary_parser_units() -> None:
    assert parse_monthly_salary("20K-30K") == (20, 30)
    assert parse_monthly_salary("1.5-2万") == (15, 20)
    assert parse_monthly_salary("8千-1.2万") == (8, 12)
    assert parse_monthly_salary("15K") == (15, 15)
    assert parse_monthly_salary("面议") is None
    assert parse_monthly_salary("13薪") is None
    assert parse_monthly_salary("50万/年") is None
    assert parse_monthly_salary("500-800") is None


def test_keyword_parser() -> None:
    assert parse_keywords("Python, 全栈，Python后端") == (
        "Python",
        "全栈",
        "Python后端",
    )


def test_line_keyword_parser() -> None:
    assert parse_line_keywords("springboot\n spring boot \n\nOpenAI") == (
        "springboot",
        "spring boot",
        "OpenAI",
    )


def test_search_queries_include_title_keywords_once() -> None:
    assert search_queries(
        options(query=" Python ", title_keywords=("python", "全栈", "Python后端"))
    ) == ("Python", "全栈", "Python后端")


def test_job_filters() -> None:
    job = Job("Python后端开发", "12-20K·13薪", "杭州·西湖区", "3-5年", "本科", "示例科技", "Python", "https://example.com")
    assert job_matches(job, options())
    assert not job_matches(job, options(salary_k=15))
    assert job_matches(job, options(salary_k=15, salary_mode="薪资范围包含"))
    assert job_matches(job, options(title_keywords=("PYTHON后端",)))
    assert job_matches(job, options(title_keywords=("python后端",)))


def test_salary_upper_bound_excludes_hits() -> None:
    job = Job("Python后端开发", "12-20K·13薪", "杭州·西湖区", "3-5年", "本科", "示例科技", "Python", "https://example.com")
    assert not job_matches(job, options(salary_max_enabled=True, salary_max=20))
    assert job_matches(
        Job("Python后端开发", "12-19K·13薪", "杭州·西湖区", "3-5年", "本科", "示例科技", "Python", "https://example.com"),
        options(salary_max_enabled=True, salary_max=20),
    )


def test_salary_upper_bound_can_be_disabled() -> None:
    job = Job("Python后端开发", "12-20K·13薪", "杭州·西湖区", "3-5年", "本科", "示例科技", "Python", "https://example.com")
    assert job_matches(job, options(salary_max_enabled=False, salary_max=20))


def test_hr_filters_skip_headhunters_and_stale_activity() -> None:
    assert hr_rejection_reason(
        Job("Python后端", hr_title="猎头顾问", hr_kind="猎头", hr_active="刚刚活跃", hr_activity_bucket="最近活跃"),
        options(),
    ) == "HR 身份为猎头：猎头顾问"
    assert hr_rejection_reason(
        Job("Python后端", hr_title="招聘者", hr_kind="招聘方", hr_active="半年前活跃", hr_activity_bucket="较久活跃"),
        options(),
    ) == "HR 活跃状态不够新：半年前活跃"
    assert hr_rejection_reason(
        Job("Python后端", hr_title="招聘者", hr_kind="招聘方", hr_active="近半年活跃", hr_activity_bucket="半年活跃"),
        options(),
    ) == "HR 活跃状态不够新：近半年活跃"
    assert hr_rejection_reason(
        Job("Python后端", hr_title="招聘者", hr_kind="招聘方", hr_active="本周活跃", hr_activity_bucket="最近活跃"),
        options(),
    ) is None


def test_hr_filters_are_configurable() -> None:
    headhunter = Job("Python后端", hr_title="猎头顾问", hr_kind="猎头")
    stale = Job("Python后端", hr_title="招聘者", hr_active="半年前活跃", hr_activity_bucket="较久活跃")
    half_year = Job("Python后端", hr_title="招聘者", hr_active="近半年活跃", hr_activity_bucket="半年活跃")
    assert hr_rejection_reason(headhunter, options(skip_headhunters=False)) is None
    assert hr_rejection_reason(half_year, options(hr_activity_mode="跳过较久活跃")) is None
    assert hr_rejection_reason(stale, options(hr_activity_mode="跳过较久活跃")) == "HR 活跃状态过旧：半年前活跃"
    assert hr_rejection_reason(stale, options(hr_activity_mode="不限")) is None


def test_detail_requirement_block_keywords_are_case_insensitive() -> None:
    job = Job(
        "Python后端",
        description="负责 OpenAI API 接入，参与 OnCall 支持。",
    )
    assert (
        detail_rejection_reason(
            job,
            options(requirement_block_keywords=("openai",)),
        )
        == "岗位要求命中跳过词：openai"
    )
    assert (
        detail_rejection_reason(
            job,
            options(requirement_block_keywords=("区块链",)),
        )
        is None
    )


def test_detail_hr_activity_recomputes_unknown_bucket() -> None:
    job = refresh_hr_status(
        Job(
            "Python后端",
            hr_title="招聘者",
            hr_active="半年前活跃",
            hr_kind="招聘方",
            hr_activity_bucket="未知",
        )
    )
    assert job.hr_activity_bucket == "较久活跃"
    assert hr_rejection_reason(job, options()) == "HR 活跃状态不够新：半年前活跃"


def test_unlimited_requirements_are_accepted() -> None:
    job = Job(
        "Python后端开发",
        "12-20K",
        "杭州·西湖区",
        "经验不限",
        "学历不限",
        "示例科技",
        "Python",
        "https://example.com",
    )
    assert job_matches(job, options())


def test_lower_requirements_are_accepted() -> None:
    """岗位要求低于所选档位时也应通过（本科可投大专岗）。"""
    job = Job(
        "Python后端开发",
        "12-20K",
        "杭州·西湖区",
        "1-3年",
        "大专",
        "示例科技",
        "Python",
        "https://example.com",
    )
    assert job_matches(job, options())
    assert not job_matches(job, options(experiences=("1年以内",), educations=("大专",)))
    assert not job_matches(job, options(educations=("高中",)))


def test_multiple_requirement_choices_are_or_matched() -> None:
    job = Job(
        "Python后端开发",
        "12-20K",
        "杭州·西湖区",
        "3-5年",
        "大专",
        "示例科技",
        "Python",
        "https://example.com",
    )
    assert job_matches(job, options(experiences=("1-3年", "3-5年"), educations=("大专", "本科")))
    assert not job_matches(job, options(experiences=("1年以内", "1-3年"), educations=("本科",)))


class ContactPage:
    def __init__(self, *states: str, label="立即沟通", selected=True) -> None:
        self.states = iter(states)
        self.text = label
        self.selected = selected
        self.clicks = 0
        self.checks = []

    def ele(self, selector: str, **kwargs):
        assert selector == "css:.op-btn-chat"
        return self

    def click(self):
        self.clicks += 1

    def run_js(self, script, *args):
        if script == main.CONTACT_DIALOG_SCRIPT:
            self.checks.append(args)
            return next(self.states, "clear")
        return self.selected


def test_contact_actions(monkeypatch):
    monkeypatch.setattr(main.time, "sleep", lambda seconds: None)
    job = Job("测试岗位", link="https://example.com/job")
    for states, expected in [
        (("clear", "stay", "sent", "clear"), "已发起沟通"),
        (("clear", "ack", "clear"), "已发起沟通"),
        (("clear", "limit"), CONTACT_LIMIT_STATUS),
        (("clear",), "沟通结果待核实"),
    ]:
        page = ContactPage(*states)
        worker = JobWorker(options())
        assert worker._contact(page, job) == expected
        assert page.clicks == 1
        assert worker._stop_requested == (expected == "沟通结果待核实")

    for page, expected in [
        (ContactPage(label="继续沟通"), "此前已沟通"),
        (ContactPage(selected=False), "未找到岗位卡片"),
        (ContactPage("sent"), "未沟通（已有弹窗）"),
        (ContactPage("limit"), CONTACT_LIMIT_STATUS),
    ]:
        assert JobWorker(options())._contact(page, job) == expected
        assert not page.clicks


def test_waits_for_both_dialogs_without_reclicking(monkeypatch):
    monkeypatch.setattr(main.time, "sleep", lambda seconds: None)
    page = ContactPage("ack", "quota", "stay", "sent", "clear")
    worker = JobWorker(options())
    assert worker._wait_for_receipt(page) == "已发起沟通"
    assert not worker._stop_requested
    assert page.checks == [
        (False, False), (False, True), (False, True), (True, True), (True, True),
    ]


def test_stop_after_click_does_not_retry_or_advance(monkeypatch):
    worker = JobWorker(options())
    page = ContactPage("clear", "stay", "clear")
    monkeypatch.setattr(main.time, "sleep", lambda seconds: worker.stop())
    assert worker._contact(page, Job("测试岗位")) == "已发起沟通"
    assert worker._stop_requested and page.clicks == 1
    assert "未确认弹窗关闭" in worker._stop_reason


def test_next_job_starts_only_after_receipt_closes(monkeypatch):
    monkeypatch.setattr(main.time, "sleep", lambda seconds: None)
    monkeypatch.setattr(main, "boss_browser_options", lambda: None)
    for stuck in (False, True):
        tail = ["sent"] * 40 if stuck else ["sent", "clear", "clear", "stay", "clear"]
        page = ContactPage("clear", "stay", *tail)
        worker = JobWorker(options(title_keywords=(), fetch_detail=False, max_results=2))
        history = []
        events = []
        monkeypatch.setattr(main, "append_contact_history",
                            lambda job, opts: history.append(job.contact_status))
        monkeypatch.setattr(main, "record_skipped_job", lambda *args: events.append("skip"))
        monkeypatch.setattr(main, "Chromium", lambda **kwargs: page)
        monkeypatch.setattr(page, "new_tab", lambda url: page, raising=False)
        monkeypatch.setattr(worker, "_login_required", lambda page: False)
        monkeypatch.setattr(worker, "_wait_for_cards", lambda page: True)
        monkeypatch.setattr(worker, "_read_cards", lambda page: [
            {"title": "Python", "company": "示例", "salary": "12-20K", "link": str(i),
             "education": "本科", "experience": "3-5年"}
            for i in (1, 2)
        ])
        monkeypatch.setattr(worker, "_wait_contact_interval",
                            lambda: events.append(("interval", page.clicks)))
        worker.failed.connect(lambda message: events.append(("failed", message)))
        worker.completed.connect(lambda count: events.append(("done", count)))
        worker.run()
        assert events == ([("done", 1)] if stuck else [("interval", 1), ("done", 2)])
        assert page.clicks == (1 if stuck else 2)
        assert history == ["已发起沟通"] * page.clicks
        assert worker._stop_requested == stuck


def test_login_required_detection() -> None:
    class Page:
        def __init__(self, value: bool) -> None:
            self.value = value

        def run_js(self, _script: str) -> bool:
            return self.value

    assert JobWorker._login_required(Page(True))
    assert not JobWorker._login_required(Page(False))


def test_cards_then_login_prompt_stops_before_collecting() -> None:
    class Page:
        checks = 0

        def eles(self, *_args: object, **_kwargs: object) -> list[object]:
            return [object()]

        def run_js(self, _script: str) -> bool:
            self.checks += 1
            return self.checks > 1

    worker = JobWorker(options())
    main.time.sleep = lambda _seconds: None
    page = Page()

    assert worker._wait_for_cards(page)
    assert not worker._login_required(page)
    assert worker._login_required(page)


def test_read_detail() -> None:
    """详情面板标题与岗位一致时读取字段，并从 HR 文本补出职位。"""

    class Page:
        def __init__(self, detail: dict[str, str] | None) -> None:
            self.detail = detail

        def run_js(self, script: str, *args: object) -> object:
            # 第一次调用是点击卡片的脚本，带 link 参数。
            return True if args else self.detail

    job = Job("python 工程师", "14-28K", "杭州", "经验不限", "本科", "橙风信息", "", "https://e.com/1")
    worker = JobWorker(options())
    main.time.sleep = lambda _seconds: None

    detail = worker._read_detail(
        Page(
            {
                "title": "python 工程师",
                "skills": "PyTorch / Docker / MySQL",
                "description": "1. 熟练掌握Python语言。\n2. 了解大模型优先。",
                "benefits": "五险一金 / 加班补助",
                "address": "杭州萧山区天人大厦33",
                "hr_name": "",
                "hr_text": "刘晨 刚刚活跃\n杭州橙风信息科技 · hr",
                "hr_active": "刚刚活跃",
            }
        ),
        job,
    )
    assert detail["detail_status"] == "已读取"
    assert detail["skills"] == "PyTorch / Docker / MySQL"
    assert detail["address"] == "杭州萧山区天人大厦33"
    assert detail["hr_name"] == "刘晨 刚刚活跃"
    assert detail["hr_title"] == "hr"
    assert detail["hr_active"] == "刚刚活跃"
    assert "了解大模型优先" in detail["description"]
    assert "hr_text" not in detail

    assert worker._read_detail(Page(None), job)["detail_status"] == "未出现详情面板"
    no_desc = worker._read_detail(Page({"title": "python 工程师", "description": ""}), job)
    assert no_desc["detail_status"] == "无职位描述"


def test_build_job_ignores_unknown_fields() -> None:
    job = main.build_job(
        {
            "title": "Python后端",
            "salary": "-K",
            "scale": "100-499人",
            "unexpected": "忽略",
        }
    )
    assert job.salary == "12-20K"
    assert job.scale == "100-499人"
    assert job.detail_status == "未读取"


def test_history_record_keeps_detail_description() -> None:
    job = job_from_history_record(
        {
            "title": "Python后端",
            "salary": "20-40K",
            "link": "https://example.com/job",
            "company_profile": {"industry": "AI", "scale": "100-499人"},
            "hr": {"name": "沈盼盼", "title": "招聘者"},
            "detail": {
                "status": "已读取",
                "skills": "Python / MySQL",
                "description": "岗位职责：写 Python。",
                "address": "杭州钱塘区",
            },
        }
    )
    assert job.description == "岗位职责：写 Python。"
    assert job.detail_status == "已读取"
    assert job.address == "杭州钱塘区"
    assert job.hr_name == "沈盼盼"


def test_history_record_keeps_hr_status_fields() -> None:
    job = job_from_history_record(
        {
            "title": "Python后端",
            "hr": {
                "name": "沈盼盼",
                "title": "招聘者",
                "active": "本周活跃",
                "kind": "招聘方",
                "activity_bucket": "最近活跃",
            },
        }
    )
    assert job.hr_kind == "招聘方"
    assert job.hr_activity_bucket == "最近活跃"


def test_browser_options_reuses_only_live_saved_port() -> None:
    with TemporaryDirectory() as directory:
        path = Path(directory) / "browser_port.txt"
        path.write_text("9222", encoding="utf-8")

        first = boss_browser_options(
            path,
            port_factory=lambda: 9333,
            alive_check=lambda port: port == 9222,
        )
        assert first.address == "127.0.0.1:9222"
        assert path.read_text(encoding="utf-8") == "9222"

        second = boss_browser_options(
            path,
            port_factory=lambda: 9444,
            alive_check=lambda _port: False,
        )
        assert second.address == "127.0.0.1:9444"
        assert path.read_text(encoding="utf-8") == "9444"


def test_contact_history() -> None:
    job = Job("Python后端", "12-20K", "杭州", "3-5年", "本科", "示例科技", "Python", "https://example.com/job")
    with TemporaryDirectory() as directory:
        path = Path(directory) / "history.jsonl"
        append_contact_history(replace(job, contact_status="已发起沟通"), options(), path)
        append_contact_history(replace(job, contact_status="此前已沟通"), options(), path)
        records = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
        assert len(records) == 2
        assert records[0]["contacted_at"]
        assert records[1]["contacted_at"] is None
        assert records[0]["title"] == "Python后端"
        assert records[0]["search"]["title_keywords"] == ["全栈", "Python后端"]


def test_skipped_requirement_history_keeps_detail_and_keywords() -> None:
    job = Job(
        "Python后端",
        "12-20K",
        "杭州",
        "3-5年",
        "本科",
        "示例科技",
        "Python",
        "https://example.com/job",
        description="需要熟悉 OpenAI API。",
    )
    with TemporaryDirectory() as directory:
        path = Path(directory) / "history.jsonl"
        main.record_skipped_job(
            job,
            options(requirement_block_keywords=("openai",)),
            "岗位要求命中跳过词：openai",
            path,
        )
        record = json.loads(path.read_text(encoding="utf-8"))
        assert record["status"] == "跳过：岗位要求命中"
        assert record["detail"]["description"] == "需要熟悉 OpenAI API。"
        assert record["search"]["requirement_block_keywords"] == ["openai"]


def test_main_window_initializes(monkeypatch, tmp_path) -> None:
    settings = main.QSettings(str(tmp_path / "test.ini"), main.QSettings.IniFormat)
    monkeypatch.setattr(main, "QSettings", lambda *args: settings)
    app = QApplication.instance() or QApplication([])
    window = main.MainWindow()
    assert window.table.columnCount() == len(window.HEADERS)
    window.close()
