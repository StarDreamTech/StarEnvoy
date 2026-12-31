# 星使 · 岗位筛选助手

Chrome 应用商店独立侧栏版，简体中文，免费公开。分类为「工作流程与规划」。

Chrome 商品 ID 为 `aoaobpajkblgoinchkbeiodgcjmjdjkm`。更新请在同一条目上传新版本。此 ID 仅对应独立侧栏版，请勿替换桌面配套扩展的 ID。

## 详情

在 BOSS 直聘和鱼泡直聘浏览职位时，让星使在浏览器侧栏自动筛选岗位。无需安装桌面软件，也无需注册星使账号。

打开职位列表，在工具栏点击星使，输入希望看到的词和需要排除的词。比如在「包含」填「前端 上海」，在「排除」填「外包 实习」。点击「开始筛选」，就能查看同时包含前端和上海、又没有外包和实习字样的岗位。

继续向下浏览时，侧栏会按当前条件更新匹配结果。可以对照岗位名称、公司、地点、薪资和任职要求，再打开感兴趣的原站详情。由你核实招聘方、消息内容并决定是否沟通。星使不会自动发送消息或投递简历。

筛选只在本机运行，仅处理已加载的职位卡片。切换页面后需要重新开始。部分岗位需登录招聘网站后查看。也可以直接在侧栏点「体验示例岗位」，无需登录即可试用筛选功能。

本扩展由星梦科技独立开发，与上述招聘平台无隶属关系。

## 权限与用途

单一用途是在用户授权的招聘列表页筛选已加载的岗位，并在侧栏展示匹配的原站职位链接。

- activeTab 在用户点击星使图标后临时访问当前标签页，确认是支持的职位列表页。
- scripting 在用户开始筛选后运行包内只读函数，提取已加载的岗位卡片，在用户浏览时自动刷新。
- sidePanel 用于在列表旁展示输入条件、匹配结果和详情链接，无需离开招聘页面。
- 不使用远程代码。岗位与条件仅在本机内存中处理。

[产品主页](https://github.com/StarDreamTech/StarEnvoy/tree/main/store/chrome) · [支持](https://github.com/StarDreamTech/StarEnvoy/issues) · [隐私说明](https://github.com/StarDreamTech/StarEnvoy/blob/main/store/chrome/PRIVACY.md)

## 审核步骤

Click the toolbar icon and select 体验示例岗位 in the side panel. No account is needed for the built-in demo. Enter 前端 in 包含 and 实习 in 排除. Three of six sample jobs match. Select 清空条件 to see all six. For live use, open a job list on www.zhipin.com/web/geek/jobs/ or www.yupao.com/topic/, click the extension icon on that tab, then click 开始筛选. Scroll the page to load more jobs. Select 停止筛选 to stop. Live lists may require a site login. Only users can open a job and initiate contact on the original site.
