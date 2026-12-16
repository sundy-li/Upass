# Upass · 私人保管库

**免费密码管理，本地加密存储。** 无需注册，离线可用，支持 macOS、Windows、Android 和 iOS。

**简体中文** · [English](README.md) · [产品官网](https://upass-vault.pages.dev/zh) · [下载](https://github.com/sundy-li/Upass/releases)

| 浏览条目，查看登录详情 | 在深色模式下新建条目 |
| --- | --- |
| ![保管库列表与选中条目的详情并排显示](docs/zh-CN-light-vault.png) | ![新建条目时仍可看到原来的列表](docs/zh-CN-dark-new-entry.png) |

## 设计理念

**安全第一。** 我们希望你能用 Upass 替代 1Password，而不必把保管库交给云服务。这是我们努力的方向，不代表现在已支持所有功能。例如，Upass 目前还不支持通行密钥（passkey）；迁移前请先核对[导入范围](docs/zh/data.md)。

**默认零字节网络传输。** 加密保管库保存在你的设备上。解锁、查找账号、保存密码，这些日常操作都不会产生网络流量。跨设备同步默认为手动，也可在每台设备上单独启用前台自动同步：设备先加密快照，再上传；主密码始终留在本机。

## 安装与试用

[0.5.0 Preview 2（构建号 36）升级说明](docs/releases/0.5.0-preview.2.md) · [自托管与 CLI](docs/CLI.md)。升级前请备份。旧字段默认仅个人使用，已签发的服务授权不会自动撤销。

1. **Apple Silicon Mac，macOS 14 或更新版本**：从[发行页](https://github.com/sundy-li/Upass/releases)下载 macOS ZIP，解压后打开 `Upass.app`。预览包使用 ad-hoc 签名，未公证。其他平台见[多端构建指南](docs/zh/build.md)。
2. 首次打开可选「体验演示库」，不用输入真实密码。试试搜索、查看或新建条目；演示库的修改不会保存。
3. 使用自己的库时，设置至少 12 个字符的主密码，新增并保存一条测试记录。在 Mac 上按 `⌘L` 锁库，再用主密码打开核对。没有主密码重置服务，请另存一份加密备份。

## 使用指南

- [Upass 命令行](docs/CLI.md)：桌面授权、独立解锁、CI 字段授权与离线泄露密码检查

- [保管库使用](docs/zh/vault.md)：条目、快速取用、快捷键和 Chrome 扩展
- [锁库与安全](docs/zh/security.md)：自动锁库、生物验证和 SSH 密钥
- [迁移与备份](docs/zh/data.md)：导入、导出、恢复和可选同步
- [构建与测试](docs/zh/build.md)：平台要求、构建命令和预览包
