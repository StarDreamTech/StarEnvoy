# 星使 · 岗位筛选助手

Chrome 116 及以上版本的独立侧栏扩展。打开 BOSS 直聘的搜索或推荐列表，或鱼泡直聘的岗位搜索页，点击工具栏的星使图标，在侧栏输入关键词并点击「开始筛选」。包含词需要全部命中，任一排除词命中即隐藏。输入框支持空格、逗号、顿号分隔。

侧栏每两秒读取当前列表已加载的岗位，按详情链接去重，一次最多显示 500 条。不会替你滚动网页或访问未打开的列表。点击岗位下方的链接，到原站核实招聘方、沟通内容和平台规则后自行决定是否联系。切换页面、刷新或遇到登录验证后，请重新点击扩展图标并开始筛选。无需登录即可通过「体验示例岗位」试用。

本版本独立于[桌面端配套扩展](../../README.md)，不接手桌面任务。侧栏无需常驻网站权限，筛选词与列表只在内存中处理。[隐私说明](PRIVACY.md) · [反馈问题](https://github.com/StarDreamTech/StarEnvoy/issues)

## 开发

从仓库根目录运行以下命令。Node.js 24 或更新版本用于离线测试，打包还需要 zip 和 unzip。

```sh
npm install --prefix target/store-test --ignore-scripts --no-save jsdom@31.3.0
NODE_PATH=./target/store-test/node_modules node --test tests/chrome-store.cjs
./scripts/package-chrome.sh
```

在扩展管理页加载 `store/chrome/extension/`。商店只上传 `dist/chrome/StarEnvoy-Chrome-<版本>.zip`。版本由此目录内的 manifest.json 独立管理。每次更新先核对[商店资料](zh-CN.md)、离线样本、包内权限和实际网站的列表兼容性。
