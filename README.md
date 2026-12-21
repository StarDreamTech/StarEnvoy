<img src="assets/app-icon.png" alt="星使应用图标" width="104" height="104" />

# 星使 / StarEnvoy

星使用 Rust 和 Tauri 2 实现 BOSS 直聘岗位筛选与沟通。可以只收集匹配岗位，也可以在确认条件后，由星使点击符合要求的新岗位上的「立即沟通」。应用沿用网站的打招呼方式，不会另发自定义消息。

![星使采集设置](assets/desktop.png)

## 第一次使用

1. 安装 Chrome、Chromium 或 Microsoft Edge，在 macOS 上打开 `StarEnvoy.app`。运行打包后的应用无需 Python、Node.js 或 Rust。
2. 点击 **登录 BOSS**，在星使打开的专用浏览器里手动登录。登录与安全验证都在浏览器里完成。采集时请保留任务标签页，不要切换其中的筛选条件。
3. 有旧记录时，在 **沟通记录 → 导入旧记录** 选择旧版星使或 BossPilot 的 `data/contact_history.jsonl`。导入按记录时间、岗位和状态去重，保留源文件。
4. 选择城市、搜索词和岗位条件。默认只采集，点击 **开始采集** 可先在 **岗位结果** 核对匹配情况。在 **采集日志** 可以查看排除原因。
5. 确认要发起沟通时，打开 **匹配后自动沟通**，设置本次上限和间隔，再点击 **开始沟通** 确认。初始上限为 10 个岗位，间隔 8 秒。任务结束后会关闭自动沟通。

如果星使显示 **BOSS 未登录**，请直接在已打开的浏览器中登录，回到星使点击 **重新采集**。登录页已关闭时，可以点右上角的 **登录 BOSS** 重新打开。登录后不会自动恢复沟通。

请遵守平台服务条款、频率限制和隐私要求。遇到登录、安全验证或平台沟通上限会停止任务。点击停止后，已经发出的操作无法撤回，星使会继续等待该次操作的回执。

## 筛选与记录

- 搜索词和岗位名称关键词会按顺序轮流搜索，忽略大小写去重。岗位名关键词可用换行或逗号分隔，选择「任一」或「全部」。职位要求排除词每行一个，匹配描述、技能与福利。
- 月薪按 K 计算，支持千、万和整元区间。启用排除上限后，最高薪资达到上限的岗位也会排除。学历和经验允许多选，岗位要求不高于所选档位即可通过。
- 自动沟通或设置排除词时会读取岗位详情。无法核实描述时会跳过，发起沟通前还会核对岗位链接、招聘人及详情内容。已联系或结果待核实的岗位不会自动重发。去重范围是当前数据目录中的岗位链接，同一招聘人的不同岗位仍是独立岗位。
- 「新沟通」只统计本次收到成功回执的岗位。点击后未取得明确回执会停止任务，标记为「结果待核实」。意外退出时未完成的操作在下次运行时恢复为待核实，请在 BOSS 内查看实际情况。
- 点击表格行可查看详情并打开岗位链接。CSV 导出包含本次全部匹配岗位和所有字段，包含界面隐藏列。历史记录可按岗位、公司、招聘人或状态筛选，每页 50 条。

## 本地数据

通过窗口底部的 **数据目录** 查看文件。打包的 macOS 应用默认使用 `~/Library/Application Support/com.stardreamfly.starenvoy/`。在仓库用 Cargo 直接运行时，默认使用项目下的 `data/`，以兼容原 Python 版。可用 `STARENVOY_DATA_DIR` 指定数据目录，或用 `STARENVOY_BROWSER` 指定浏览器可执行文件的完整路径。

设置保存在 `settings.json`。macOS 首次启动会尝试从旧版星使或 BossPilot 的 Qt 偏好设置读取筛选条件，自动沟通始终默认关闭。沟通记录追加到 `contact_history.jsonl`。请勿公开数据目录，也不要同时运行新旧版操作同一份数据。

## 开发与验证

安装 [Rustup](https://rustup.rs/) 和 [Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/)。仓库固定 Rust 1.90.0，界面使用随应用内嵌的 HTML、CSS 和 JavaScript，无需前端构建步骤。

```sh
cargo run --locked
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

在 macOS 上运行 `./scripts/package-macos.sh`，生成 `dist/StarEnvoy.app` 和对应架构的 ZIP。脚本使用本机临时签名，未做 Apple 公证。

浏览器交互测试使用 `tests/page.html` 内的模拟卡片和计数器。把 `tests/page.html` 与 `src/page.js` 按相同相对路径放入独立的本地静态服务目录，打开 `/tests/page.html` 查看检查结果。该测试无需账号，不会发起真实沟通。BOSS 页面结构可能更新，相关选择器集中在 `src/page.js`。

旧版 Python 入口 `main.py` 和对应的 uv 文件保留供回退。

### 更新图标

窗口左上角直接使用 [SVG 母版](ui/brand.svg)。修改母版后，按 [图标生成脚本](scripts/render-icons.cjs) 开头的两条命令重新导出 `assets/app-icon.png` 和 `assets/logo.png`，再运行 `./scripts/package-macos.sh`。小图版本放大了四芒星，用于 16 和 32 像素的系统图标以及旧版窗口。只有重新导出 PNG 时需要 Node.js。
