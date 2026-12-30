<img src="assets/app-icon.png" alt="星使应用图标" width="104" height="104" />

# 星使 / StarEnvoy

星使用 Rust 和 Tauri 2 实现 BOSS 直聘与鱼泡直聘的岗位搜索、筛选和沟通。可只采集匹配岗位，也可以在确认条件后让星使点击新岗位的沟通按钮。应用沿用网站的打招呼方式，不会另发自定义消息。

另有[Chrome 应用商店独立侧栏版](store/chrome/README.md)，在已打开的岗位列表自动筛选，联系招聘方由用户在原站确认。侧栏版无需安装桌面端，也不接手桌面任务。

## 安装最新版

**Windows 10 / 11 x64**　[下载 Windows 安装程序（.exe）](https://github.com/StarDreamTech/StarEnvoy/releases/latest/download/StarEnvoy-Windows-x64-setup.exe)。双击安装，按提示完成后从开始菜单打开星使。若缺少 WebView2，安装程序会联网获取。升级时先退出星使，再运行最新版安装程序。

**macOS · Apple Silicon（M 系列）**　请先核对[星使安装配置](https://github.com/StarDreamTech/homebrew-tap/blob/main/Casks/starenvoy.rb)。在已安装 [Homebrew](https://brew.sh/) 的终端粘贴下面一行，只信任并安装星使。

```sh
brew trust --cask stardreamtech/tap/starenvoy && brew install --cask stardreamtech/tap/starenvoy
```

在「应用程序」中打开 StarEnvoy。旧版 Homebrew 若没有 `trust` 命令，可单独执行 `brew install --cask stardreamtech/tap/starenvoy`。更新时先退出星使，执行 `brew update && brew upgrade --cask stardreamtech/tap/starenvoy`。也可以[直接下载 Mac 版 ZIP](https://github.com/StarDreamTech/StarEnvoy/releases/latest/download/StarEnvoy-macOS-arm64.zip)，解压后将应用拖到「应用程序」。

两端都内置 Chrome 扩展，无需安装开发环境。macOS 版采用临时签名，未经 Apple 公证。Windows 安装包未做代码签名。系统可能提示风险或阻止打开，请核对[发行说明与 SHA256SUMS](https://github.com/StarDreamTech/StarEnvoy/releases/latest)。

![星使采集设置](assets/desktop.png)

## 让 AI 帮你填条件和复盘

从 2.6 开始，星使的可执行文件同时提供 CLI 和本地 MCP 服务。桌面底部的 **AI 助手** 会显示程序路径和连接配置。AI 客户端可以读取筛选条件、任务记录和岗位，保存用户要求的筛选修改。客户端可能把查询结果发送给它的模型服务。星使的 AI 工具无法启动任务或切换自动沟通。

**直接复制提示词**。打开「AI 助手 → 提示词」，选「分析投递历史」或「根据简历定制」。可在预览框内补充需求，点「复制提示词」后粘贴到自己的 AI。历史分析默认查看最近三次任务，简历分析需要另附脱敏简历。两种提示词默认只要求建议和预览。

提示词可附带当前电脑的 CLI 可执行文件路径、MCP stdio 配置和 Skill 文档位置。星使本地工具免密。未安装 Skill 时，星使会在数据目录提供随版本内置的文档副本。路径可能包含系统用户名，使用网页 AI 时可取消勾选「附带本机 CLI、MCP 配置和 Skill 文档路径」，自行提供脱敏材料。复制操作只复制预览框中的文字。

1. **连接 MCP**。切换到「连接与数据」，点「复制 MCP 配置」，将 `starenvoy` 项合并到客户端的 `mcpServers`。如果客户端分别填写命令和参数，命令填 `command` 中的可执行文件路径，参数只填 `mcp`，传输方式选 stdio。移动应用后请重新复制。
2. **安装 [星使求职助手 Skill](skills/starenvoy-assistant/SKILL.md)**。在「连接与数据」点「安装 Skill」写入 `~/.agents/skills/starenvoy-assistant`，重启支持该目录的客户端并新建对话。其他客户端可运行 `starenvoy skill install <技能父目录>`，例如 `starenvoy skill install ~/.claude/skills`。重复安装会保留用户修改。Skill 可通过 MCP 或命令行工作。
3. **直接提需求**。例如「我是本科，想在上海找全栈，能给到 10K 即可，追加排除外包。先预览，告诉我会跳过哪些报价。」确认后让 AI 保存。切回星使会同步条件。遇到同时编辑，核对后可放弃窗口中的编辑并刷新。由你在桌面核对账号、模式和条件后启动。
4. **让 AI 复盘**。例如「按最近三次任务统计全栈岗位的跳过原因，列出具体岗位和当时的条件，区分页面故障与条件不匹配。先给调整建议。」详见下方[数据与查询](#查找日志和岗位)。

macOS 版可用 `/Applications/StarEnvoy.app/Contents/MacOS/starenvoy`。Homebrew 安装后可直接输入 `starenvoy`。Codex CLI 也可执行 `codex mcp add starenvoy -- /Applications/StarEnvoy.app/Contents/MacOS/starenvoy mcp`。Windows 在 PowerShell 中按「AI 助手」给出的路径执行，例如 `& "$env:LOCALAPPDATA\StarEnvoy\starenvoy.exe" guide | Out-String`。Windows 图形程序请用管道接收输出，传递中文时使用 UTF-8。

| CLI 命令 | MCP 工具 | 用途 |
| --- | --- | --- |
| `starenvoy guide` | `starenvoy_guide` | 操作指南与筛选说明 |
| `starenvoy config get` | `starenvoy_get` | 当前条件、搜索顺序、薪资示例 |
| `starenvoy config schema` | `starenvoy_schema` | 可改字段、类型、范围和枚举 |
| `starenvoy config preview -` | `starenvoy_preview` | 预览局部修改，返回 changes 和 preview_id |
| `starenvoy config apply -` | `starenvoy_apply` | 按预览保存，更改内容或原设置已变化时请重新预览 |

CLI 的 `-` 表示从标准输入读取一个 JSON 对象，也可直接传 JSON 参数。以下命令只预览。保存时将上一步返回的 `preview_id` 作为 `patch` 同级字段，用 `config apply` 提交。用 `append_exclusions` 和 `append_titles` 追加关键词，直接提交完整数组会替换原值。

```sh
starenvoy config preview '{"patch":{"city":"上海","educations":["本科"],"salary_mode":"最高月薪不低于","salary_k":10,"append_exclusions":["外包"]}}'
```

## 第一次使用

点击星使窗口右上角的 GitHub 图标，系统会用默认浏览器打开[星使仓库](https://github.com/StarDreamTech/StarEnvoy)，可以查看使用说明、下载新版或反馈问题。

### 选择招聘平台

在 **采集设置 → 搜索目标** 分别打开 BOSS 直聘、鱼泡直聘的开关。两个都打开会同时运行，请至少保留一个平台。升级保留原先的选择。CLI 和 MCP 的平台值为 `boss`、`yupao` 或 `both`。

双平台模式一次启动两个任务页，Chrome 只授权一次。两边共用城市、搜索词和本地筛选条件，分别计算沟通上限、匹配上限、每词滚动轮数和沟通间隔。每个平台上限填 100 时，BOSS 和鱼泡各最多新沟通 100 个，合计最多 200 个。缺少匹配岗位或平台额度不足时可能达不到目标，剩余名额不会转给另一边。

进度栏分平台显示，顶部数字为合计。单个平台未登录、限额、回执不明、标签页关闭或搜索结束，另一边仍可继续。点击 **停止任务** 或断开整个 Chrome 扩展连接会停止两边。历史记录按平台和岗位链接去重，日志和岗位附带 `platform`，用 `data summary` 的 `by_platform` 查看分平台统计。

- 两站使用同一套城市、搜索词、薪资、学历、经验、求职类型和公司规模。展开 **岗位要求 → 网页筛选** 可以单独关闭某站的原生筛选，保留本地复核。鱼泡按页面可用的选项同步学历、经验、招聘者活跃状态、求职类型与公司规模，采集日志记录实际选项。网页没有对应选项时，星使只能复核卡片和详情中能看到的信息，无法保证求职类型或规模。
- 薪资档位默认自动选择。条件跨多个档位时，网页不限制薪资，星使按原始报价筛选。例如最高月薪至少 10K 且低于 23K 时，保留 8–12K 和 12–22K。可在 **网页筛选** 手动限定网站档位和鱼泡结算方式，手动收窄范围可能漏掉跨档岗位。
- 鱼泡的岗位列表和详情分列显示。星使核对岗位编号、标题、薪资、详情和招聘人后才尝试「免费聊」或「聊一聊」。不会点「发送简历」或付费确认。已沟通的岗位跳过，点击后没有明确回执时停止并记为待核实。若网页仅打开聊天窗口，请在鱼泡核对。
- 升级后请重新加载扩展，按 Chrome 提示允许访问鱼泡。首次使用可先关闭 **匹配后自动沟通**，核对岗位结果和采集日志。

### BOSS 网页推荐

在 **采集设置 → 搜索目标 → BOSS 岗位来源** 选择模式。升级保留原有搜索方式。网页推荐来自 BOSS「职位 → 推荐」，无需连接手机，内容可能与 App 不同。

| 模式 | BOSS 处理顺序 | CLI / MCP 的 `boss_source` |
| --- | --- | --- |
| 仅搜索（默认） | 按词搜索 | `search` |
| 先推荐再搜索 | 先滚动推荐列表，有剩余额度再按词搜索 | `recommend_first` |
| 仅推荐 | 只看推荐列表，保留原有搜索词供切回后使用 | `recommend` |

推荐和搜索沿用相同的岗位名、薪资、经验、学历与排除规则。推荐列表和每个搜索词分别计算滚动轮数。两种来源共用 BOSS 去重记录、匹配上限、沟通上限和间隔。例如 BOSS 上限为 100 个，推荐已新沟通 30 个，搜索最多再沟通 70 个。鱼泡始终按词搜索，单独计数。

扩展和专用浏览器均核对推荐标签、城市和网页筛选参数。指定城市时，地区不符或无法确认地区的推荐岗位会跳过。岗位结果和沟通记录标注「BOSS 推荐」。用 `data summary` 的 `by_source` 查看 `boss_recommend`、`boss_search`、`yupao_search` 的匹配、跳过和新沟通数。重复岗位按首次遇到的来源计入。

### 连接日常使用的 Google Chrome

在 Chrome 中登录所选平台后，可以停留在首页、聊天页、职位详情页或其他页面。从桌面端启动后星使会打开独立任务页并显示首次搜索，之后在同一页逐屏下滑和换词。你可以切回原标签页，星使不会读取或修改原页面。

1. 打开星使右上角的 **常用浏览器**，点击 **安装扩展 → 打开扩展文件夹**。从 2.5.0 或更早版本升级时，如果之前选的是 ZIP 旁的旧扩展，请先移除旧扩展，再改用这里打开的新目录。移除扩展会重置扩展内的偏好。
2. 在 Chrome 116 或更高版本中打开 `chrome://extensions`，启用 **开发者模式**，点 **加载已解压的扩展程序**，选择整个 `StarEnvoy-Extension` 文件夹。以后升级时先打开新版星使，文件会在同一目录更新，在 Chrome 点 **重新加载**，按提示确认权限。弹窗顶部显示 Chrome 实际加载的版本，应与桌面端保持一致。
3. 在星使核对当前账号、城市、搜索词、筛选条件、间隔和上限。**匹配后自动沟通** 默认开启。在 **常用浏览器** 模式点击 **开始沟通** 即可启动。只想查看岗位时，关闭自动沟通并点 **开始采集**。
4. Chrome 打开时，扩展默认 **自动接手桌面任务**。要逐次确认，可在 Chrome 工具栏的星使扩展中关闭这个开关，设置保存在当前浏览器配置中，从下次任务起生效。关闭弹窗不影响运行。要结束当前任务，点击扩展里的 **停止本次任务** 或桌面端的 **停止任务**。

桌面端最多等待 3 分钟连接或确认。任务运行时可切换其他标签页，请保留新建的任务页，不要刷新它或修改搜索条件。在 BOSS 上，星使在发起沟通前会复核详情和按钮，遇到「继续沟通」会跳过，收到成功弹窗后点击「留在此页」再处理下一个岗位。你可以随时停止任务。任务结束后扩展回到待机状态，保留任务页供检查。

当 BOSS 提示今天已沟通的人数且仍有剩余机会时，星使会在该提示内点击「好」，确认弹窗关闭后继续处理。剩余次数为零时停止。若点击后提示仍未关闭或发送结果不明确，请在 BOSS 核对最后一次沟通，星使会保留待核实记录，避免重复发送。

若扩展提示找不到本机助手，请先在同版本的星使中打开 **常用浏览器** 并开始任务，再点扩展里的 **重新检查任务**。如果无法访问任务页，请在 Chrome 扩展详情中确认星使可访问所选网站 `https://www.zhipin.com/*` 或 `https://www.yupao.com/*`。遇到登录或安全验证，请在浏览器按网站提示处理，再重新开始。可查看 **采集日志** 中的搜索、列表和详情检查结果。

已读取列表后，若 Chrome 暂时无法提供完整的搜索页地址或仍在加载，星使会在选择岗位等操作前最多等待 3 秒。只有原任务页、搜索词和城市都能核对时才继续。发起沟通前无法确认页面时会立即停止。中途停止请查看 **采集日志** 最后一条提示，重新开始前核对 **沟通记录** 和本次上限。每次开始任务都会重新计数，已沟通或待核实的岗位会按链接去重。

**权限与数据**。扩展通过 `nativeMessaging` 连接本机助手，用 `storage` 记住自动接手设置，用 `alarms` 检查连接并在断线后恢复待机。网页操作使用 `scripting` 和这两个招聘网站的权限。常用浏览器模式下，星使在启动时和任务开始时注册本机助手，仅允许星使扩展调用。安装扩展或 Chrome 启动后，助手在本地等候桌面端发起任务。扩展不读取 Cookie。桌面端和本机助手通过临时本地连接通信，等待授权时的任务文件在授权、取消或超时后删除。关闭 **常用浏览器** 可回到专用浏览器。

### 使用星使专用浏览器

1. 安装 Chrome、Chromium 或 Microsoft Edge，打开星使。专用浏览器模式不需要安装扩展。
2. 点击 **登录平台**，在星使打开的专用浏览器里手动登录。登录与安全验证都在浏览器里完成。采集时请保留任务标签页，不要切换其中的筛选条件。
3. 有旧记录时，在 **沟通记录 → 导入旧记录** 选择旧版星使或 BossPilot 的 `data/contact_history.jsonl`。导入按记录时间、岗位和状态去重，保留源文件。
4. 选择城市、搜索词和岗位条件。要先核对匹配情况，可关闭自动沟通并点击 **开始采集**。在 **采集日志** 可以查看排除原因。
5. 确认要发起沟通时，打开 **匹配后自动沟通**，设置本次上限和间隔，再点击 **开始沟通** 确认。初始上限为 10 个岗位，间隔 8 秒。任务结束后保留当前模式，每次开始沟通仍需确认。

如果星使显示 **未登录**，请直接在已打开的浏览器中登录，回到星使点击 **重新采集**。登录页已关闭时，可以点右上角的 **登录平台** 重新打开。登录后不会自动恢复沟通。

如果搜索页反复跳转，打开 **采集日志** 查看页面状态。星使发现同一次搜索已进入安全检查页三次且岗位列表仍未出现，或持续停在首页时，会停止任务。下滑和换词情况可在 **采集日志** 查看，包括当前搜索词序号、下滑位置和每个词的匹配数。

如果 **岗位结果** 出现 **读取原标签页**，请保留星使打开的那个标签页，按网站提示完成验证，再选择提示中的城市和推荐标签或搜索词。岗位列表出现后，点击 **读取原标签页**。此操作只采集当前列表，不会自动沟通。该入口只在搜索受阻且本次尚未读到岗位时提供。关闭标签页或退出星使后需要重新开始采集。

请遵守平台服务条款、频率限制和隐私要求。遇到登录、安全验证或平台沟通上限会停止该平台的任务。点击停止后，已经发出的操作无法撤回，星使会继续等待该次操作的回执。

### 查找日志和岗位

Windows 默认目录为 `%APPDATA%\com.stardreamfly.starenvoy`，macOS 为 `~/Library/Application Support/com.stardreamfly.starenvoy/`。以底部「数据目录」或 `starenvoy data paths` 显示的本机绝对路径为准。自定义目录时请确保 CLI、MCP 与桌面指向同一目录。每次任务各有一个 `runs/<run_id>/` 文件夹，JSONL 文件每行一个 JSON 对象。

| 内容 | 文件 | CLI | MCP |
| --- | --- | --- | --- |
| 实际路径 | 数据目录 | `starenvoy data paths` | `starenvoy_paths` |
| 任务列表，最新在前 | `runs/` | `starenvoy data runs` | `starenvoy_runs` |
| 当时的条件、按搜索词统计、跳过原因、结束信息 | `runs/<run_id>/filters.json` 和同目录明细 | `starenvoy data summary` | `starenvoy_summary` |
| 采集日志、重试与异常 | `runs/<run_id>/logs.jsonl` | `starenvoy data logs` | `starenvoy_logs` |
| 匹配、跳过及原因 | `runs/<run_id>/jobs.jsonl` | `starenvoy data jobs` | `starenvoy_jobs` |
| 新旧版沟通和部分跳过记录 | `contact_history.jsonl` | `starenvoy data history` | `starenvoy_history` |

```sh
starenvoy data runs '{"limit":3}'
starenvoy data summary
starenvoy data jobs '{"query":"全栈","outcome":"skipped","limit":10}'
starenvoy data logs '{"query":"重试"}'
starenvoy data history '{"query":"Python","offset":0}'
```

- summary、logs、jobs 默认选最新任务。指定任务时传 `{"run_id":"从 runs 复制的编号"}`，连续分析时使用同一编号。列表默认 20 条，最多 100 条，把 next_offset 作为下一页的 offset。logs、jobs、history 支持 query 子串匹配。jobs 的 outcome 可选 matched 或 skipped。默认省略职位描述，传 `include_description: true` 可取已读取描述的前 2000 字。岗位结果页还可导出 CSV。
- 统计只计入本次任务内去重后已作出筛选决定的岗位，归入首次遇到它的搜索词。每条记录只列首个跳过原因。ended 为 false 表示还没看到结束记录，可能正在运行或意外中断。invalid 表示无法解析的行数。2.6 以前的窗口日志和未保存的岗位无法补回，旧版沟通记录不能用来计算总体匹配率。
- 窗口里的清空按钮只清除显示。归档保留在本机，任务结束后可在数据目录删除对应任务文件夹。请保留沟通记录供去重使用。

## 搜索与重试

每个词独立搜索。即使这一屏全被过滤或全是重复岗位，只要还在向下滚动，就会继续检查。星使每次下滑约八成屏幕，滚到底或无法继续下滑且无新增岗位时，最多重试三次，再切换下一个词。每词滚动轮数包含首次读取和后续复查。所有搜索词共用岗位去重记录。自动沟通时，首次出现空列表会复查两次。若一个岗位暂时无法定位，星使会重试两次，详情或按钮仍无法核对时会跳过该岗位。点击沟通后只等待回执，无法确认结果时记录为待核实并停止。

未达到沟通上限时，星使在首轮搜索结束后等待 10 秒再补搜。如果补搜有新岗位且仍未达到上限，等待 20 秒后再补搜一次。所有轮次共用每词滚动轮数、匹配上限和沟通上限。补搜整轮没有新岗位、滚动轮数用完或触发平台限制时结束。仅采集模式和读取原标签页不补搜。

沟通上限是本次任务在每个平台最多可以联系的岗位数。采集日志会列出实际的薪资、经验和学历条件，以及各岗位被跳过的原因。

## 筛选与记录

「采集与沟通」中的「排除少儿编程教学岗」默认开启，优先于 Python 技术栈匹配。星使先检查岗位名，读取详情后再核对教学职责与授课对象。少儿编程老师、Scratch 讲师等会被跳过并记录原因。仅在教育行业做软件开发或单纯提到 Python 不会触发这条规则。仅采集且关闭详情时只检查岗位名。

- 两种浏览器模式都先按顺序搜索「搜索词」里的各个词（中英文逗号分隔），默认再依次搜索岗位名称关键词，忽略大小写去重。取消「将岗位名关键词加入搜索」后，只搜索指定词，岗位名关键词仍用于筛选。岗位名关键词可用换行或逗号分隔，选择「任一」或「全部」。职位要求排除词每行一个，匹配描述、技能与福利。
- 在「岗位要求 → 按岗位名排除」可分别勾选硬件开发、AUTOSAR、售前和 Java 外包，默认均不勾选。只看岗位名称，优先于 Python 技术栈匹配，命中时跳过详情和沟通。Java 外包要求标题同时标明 Java 和外包，保留 JavaScript 和注明「非外包」的岗位。岗位说明中提到协助售前、对接硬件等不会触发这些选项。
- 默认开启「提到 Python 技术栈就匹配」。星使在岗位名称、列表标签、职位描述和技能中查找 Python、FastAPI（含 Fast API 和 Fast-API）、Django、Flask，不区分大小写。在「任一」模式下，命中其中一个即可通过岗位名筛选。仅采集且不读取详情时，只检查卡片可见信息。「全部」模式仍要求岗位名包含全部关键词。命中后忽略 Spring Boot 和 SpringBoot 排除词，即使要求双栈也可以沟通。其他排除词、薪资、经验等条件仍生效。关闭开关恢复严格匹配。
- 「排除销售岗」根据销售类岗位名称或明确的销售任务筛选，默认关闭。开启后，如果想保留销售系统开发岗，请从职位要求排除词中移除单独的「销售」，否则全文匹配仍会排除这些岗位。
- 「我的工作经验」和「我的最高学历」各选一个档位。选择本科可匹配本科及以下、学历不限的岗位，排除硕士和博士要求。旧版多选取最高的具体档位，单独的「不限」或空选项表示不限制。无法识别要求时，已设上限的对应条件会跳过该岗位。
- 月薪按 K 计算，支持千、万和整元区间。选「最高月薪 ≥」表示岗位报价能达到目标即可，不保证最终报价。旧版的两种月薪模式仍保留原有判断。开启「排除最高月薪 ≥」后，最高月薪等于或超过该值都会被排除。「不限月薪」关闭两项薪资限制。

| 目标 10K，排除最高月薪 ≥ 23K | 6–9K | 8–12K | 12–20K | 10–23K |
| --- | --- | --- | --- | --- |
| 最高月薪 ≥ | 跳过 | 通过 | 通过 | 跳过 |
| 起薪 ≥ | 跳过 | 跳过 | 通过 | 跳过 |
| 区间必须包含 | 跳过 | 通过 | 跳过 | 跳过 |

- 自动沟通或设置排除词时会读取岗位详情。无法核实描述时会跳过，发起沟通前还会核对岗位链接、招聘人及详情内容。已联系或结果待核实的岗位不会自动重发。去重范围是当前数据目录中的岗位链接，同一招聘人的不同岗位仍是独立岗位。
- 「新沟通」只统计本次收到成功回执的岗位。点击后未取得明确回执会停止任务，标记为「结果待核实」。意外退出时未完成的操作在下次运行时恢复为待核实，请在对应平台查看实际情况。
- 点击表格行可查看详情并打开岗位链接。CSV 导出包含本次全部匹配岗位和所有字段，包含界面隐藏列。历史记录可按岗位、公司、招聘人或状态筛选，每页 50 条。

## 本地数据

通过窗口底部的 **数据目录** 查看文件。打包的 macOS 应用默认使用 `~/Library/Application Support/com.stardreamfly.starenvoy/`。在仓库用 Cargo 直接运行时，默认使用项目下的 `data/`，以兼容原 Python 版。可用 `STARENVOY_DATA_DIR` 指定数据目录，或用 `STARENVOY_BROWSER` 指定浏览器可执行文件的完整路径。

设置保存在 `settings.json`。macOS 首次启动会尝试从旧版星使或 BossPilot 的 Qt 偏好设置读取筛选条件，旧设置缺少沟通模式时默认开启自动沟通。沟通记录追加到 `contact_history.jsonl`。请勿公开数据目录，也不要同时运行新旧版操作同一份数据。

## 开发与验证

安装 [Rustup](https://rustup.rs/) 和 [Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/)。仓库固定 Rust 1.90.0，界面使用随应用内嵌的 HTML、CSS 和 JavaScript，无需前端构建步骤。

```sh
cargo run --locked
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/extension.cjs
```

在 Apple Silicon Mac 上运行 `./scripts/package-macos.sh`，生成 `dist/StarEnvoy.app` 和 `dist/StarEnvoy-macOS-arm64.zip`。Windows 运行 [Windows installer](.github/workflows/windows.yml) 工作流，测试并试装 NSIS 安装包。扩展由 `src/extension.rs` 内置，启动时更新到应用本地数据目录的 `StarEnvoy-Extension`。开发时也可运行 `./scripts/package-extension.sh` 单独导出。

发布时同步 Cargo、扩展和桌面页脚版本。用同一提交的 macOS ZIP、Windows 安装包及校验文件创建 GitHub Release。两个附件始终使用 `StarEnvoy-macOS-arm64.zip` 和 `StarEnvoy-Windows-x64-setup.exe`，以便 `releases/latest/download` 链接随正式版切换。发布后在 [Homebrew Tap](https://github.com/StarDreamTech/homebrew-tap) 更新 `Casks/starenvoy.rb` 的版本和 ZIP 的 SHA-256，再验证安装。

浏览器交互测试使用模拟卡片和计数器。把 `tests/page.html`、`tests/yupao.html` 与 `src/page.js`、`src/yupao.js` 按相同相对路径放入独立的本地静态服务目录，分别打开两个 HTML 文件查看检查结果。该测试无需账号，不会发起真实沟通。BOSS 页面结构可能更新，相关选择器集中在 `src/page.js`。

旧版 Python 入口 `main.py` 和对应的 uv 文件保留供回退。

### 更新图标

窗口左上角直接使用 [SVG 母版](ui/brand.svg)。修改母版后，按 [图标生成脚本](scripts/render-icons.cjs) 开头的两条命令重新导出 `assets/app-icon.png` 和 `assets/logo.png`，再运行 `./scripts/package-macos.sh`。小图版本放大了四芒星，用于 16 和 32 像素的系统图标、浏览器扩展以及旧版窗口。重新导出 PNG 和运行扩展离线测试需要 Node.js。
