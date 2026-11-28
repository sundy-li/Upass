# macOS 验证记录 · 0.1.9

### 0.1.9 桌面端 + Chrome 完整包

- Apple Silicon、macOS 26.6。`cargo test --locked --release`：23 项通过；另有 1 项专为 Chromium 联调启动的 fixture，不在单元测试中运行。`cargo fmt --all -- --check` 和 `cargo clippy --locked --all-targets -- -D warnings` 通过。
- `qa/run-macos.sh`：7 项 AppKit 流程通过。在独立测试库启用配对、断开、重新启用、锁定，并在另一宿主解锁后重新取得监听端口。未读取系统剪贴板或用户真实库。
- `qa/chrome-extension.py`：Chrome for Testing 的临时配置 + 本机 Rust bridge。仅预授予了合成 HTTPS 测试主机权限，不自动操作真实 Chrome 的安装或授权弹窗。测试了即时保存、一次性授权与取消、提交导航后保存并记住来源、动态表单自动填充、网页清空输入后的校验失败提示、拒绝跨源和 GET 表单、密码显隐、错误配对码，以及轮换密钥后旧弹窗拒绝访问并可重新配对。
- 从 `dist/Upass-0.1.9-macOS-arm64.zip` 实际解压，核对扩展目录与源码一致，并使用解压出的扩展重复上述联调。ZIP 完整性、SHA-256、解压后的 `Upass.app` 严格签名校验通过。包内含无需编译的应用、扩展和中文快速开始说明。仅 ad-hoc 签名，未做公证或独立安全审计。

### 既往版本记录

0.1.8 原生流程覆盖右键非当前条目、编辑、创建副本、收藏、加标签、改分类、归档、取消归档和回收站恢复。

0.1.7 窄窗流程检查侧栏和新建面板均不提供无线网络、软件许可和银行账户，银行卡仍可新建和筛选。

0.1.6 将侧栏整理为快捷入口、分类、标签、审计、其他。窄窗测试检查分组顺序并通过新侧栏新建、筛选条目；亮暗截图见本目录。

0.1.5 增加导入样本测试：标签引用、嵌套路径、空标签、重名合并 / 覆盖 / 另存、二次合并、歧义匹配和无效引用。界面测试检查切换外观后只显示一组主题，并保留另一种模式此前的选择。

0.1.4 将详情字段改为同一组横向对齐的行。原生测试按字段名定位复制按钮，并验证自定义字段默认隐藏时仍有独立的复制入口。见[浅色详情](light-vault.png)和[深色详情](dark-vault.png)。

0.1.3 的原生界面回归增加了铅笔按钮状态检查：在详情页可编辑，搜索无匹配、回收站、正在编辑时不可用。新建条目与新建标签分别通过可访问名称定位各自的「＋」。[浅色工具栏](light-vault.png) · [深色工具栏](dark-vault.png)。

0.1.2 新增本机偏好持久化测试及第 5 条 GUI 流程：在 890 × 570 窗口从锁定页和聚焦的搜索框按 `⌘,`，分别选择浅色 / 深色配色，切换到英文后验证浏览、编辑、返回和重启保留选择。[Nord 英文设置页](settings-nord.png)。

0.1.1 在同一台 Mac 跑通 14 项 Rust 测试、4 条原生 GUI 流程及亮暗两组截图。新增回归覆盖：保持前两栏、取消后保留搜索、输入框聚焦时按 Esc 放弃草稿、设置页 Esc 返回、按标签筛选、创建空标签和新条目继承标签。[三栏新建界面](light-new-entry.png)。

环境：Apple Silicon（arm64）、macOS 26.6、Xcode、Rust 1.100.0、NSH 0.5.1（上游 `224d9a7`）。产物目标是 macOS 14+；没有把未测过的 Intel、旧系统或其他平台列为已验证。

| 检查 | 结果与范围 |
|---|---|
| Rust 测试 | `cargo test --locked --release`，17 项通过。覆盖加密往返、文件权限、错误密码、篡改/截断、并发打开、外部修改冲突、备份/恢复/轮换密钥、独立库、路径校验、Enpass 样本迁移和去重、生成器、搜索与风险检查、RFC 6238 测试向量及网址协议白名单。 |
| macOS 原生界面 | `qa/run-macos.sh`，在 NSH 的 AppKit 测试宿主中使用后台测试窗口。真实临时库：创建 → 保存密码和自定义字段 → 锁定 → 新宿主拒绝错误密码 → 再次解锁、读回字段 → 创建独立库验证隔离。内存演示：搜索空结果 → 生成密码 → 保存/收藏 → 回收站/恢复 → 退出。没有使用用户的真实账号、密码或剪贴板。 |
| 剪贴板与锁定策略 | `qa/privacy-test.m` 与发行版共享原生实现，用独立的临时 pasteboard 实测受控复制、保密类型、其他内容不误清、锁定时清除和真实 30 秒到期。闲置阈值和锁定标志测试通过。没有主动锁定整台 Mac、强制系统睡眠或更改系统安全设置来做测试。 |
| 样式 | 使用同一 AppKit 测试宿主生成并查看欢迎页和三栏保管库的亮/暗截图，见本目录。检查了选中态、暗色图标对比度、字段掩码、布局和焦点样式。截图只含虚构演示数据。没有做完整 VoiceOver 审查。 |
| 构建与发行包 | `cargo clippy --locked --release --all-targets -- -D warnings`；生成 `dist/Upass.app` 和 ZIP，核对签名及校验和。最终阶段 Mac 已锁屏，未解锁系统代为双击 `.app`；不要把测试宿主通过等同于已验证 Finder 首次启动或 Gatekeeper 公证。 |
| 依赖 | 使用 `cargo-audit 0.23.0` 对 `Cargo.lock` 扫描，RustSec 数据库 `c5279d0b0`。发现并将 `url` 升至 2.5.9，复扫未报告已知漏洞。仍有 4 项上游不再维护的警告（bincode、chrono、rustybuzz、ttf-parser）。这不是独立安全审计。 |

## 复现

```sh
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
qa/run-macos.sh
clang -fobjc-arc -fblocks -framework AppKit qa/privacy-test.m -o /tmp/upass-privacy-test
/tmp/upass-privacy-test
scripts/package-macos.sh
codesign --verify --strict --verbose=2 dist/Upass.app
(cd dist && shasum -a 256 -c Upass-0.1.9-macOS-arm64.zip.sha256)
uv run --with playwright python qa/chrome-extension.py
```

`qa/run-macos.sh` 使用 `mktemp` 建立测试库。GUI 写盘前会等待界面确认「隔离测试目录」。临时根目录选项仅在调试构建编译，发行二进制忽略它。

## 人工验收建议

先用「体验演示库」。准备迁移前，在一个新命名库里试导入少量真实 Enpass 导出，核对字段和 TOTP；然后导出加密备份，再恢复为另一个命名库。自动化只覆盖合成的 Enpass 样本和备份核心逻辑，未覆盖所有 Enpass 版本、真实文件选择器操作、磁盘断电或第三方剪贴板工具。
