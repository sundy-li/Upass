# 构建、测试与打包

[首页](../../README.zh-CN.md) · [English](../en/build.md)

## 平台要求

macOS、Windows、Android 和 iOS 的构建命令、SDK 和签名要求见[多端交付说明](../PLATFORMS.md)。

需要 macOS、Xcode（Apple Silicon 构建需可用的 Metal 工具链和 CMake）、Rust（版本见 `rust-toolchain.toml`）；使用打包和原生 UI 测试时另需 `nsh 0.5.1`。首次构建需要获取依赖，日常使用不需要网络。

```sh
cargo fmt --all -- --check
cargo run --locked --release
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
qa/run-macos.sh                  # 临时测试目录：持久化、AppKit 界面与偏好设置
scripts/package-macos.sh         # .app + zip + SHA-256
```

## GitHub Actions：测试与预览包

[工作流](../../.github/workflows/ci.yml) 在 push、pull request 和手动触发时运行，不需要发行证书、签名密码或仓库写权限。

| 任务 | 自动检查 | 下载产物 |
|---|---|---|
| macOS | Rust 格式、Clippy、单元测试；独立剪贴板和快捷键测试；AppKit 界面、持久化及偏好设置回归；扩展随包文件一致性 | ad-hoc 签名的 ZIP 和 SHA-256 |
| Windows x64 | Rust 格式、Clippy、单元测试；原生 MSVC 构建及 ZIP 内容检查 | 便携 ZIP |
| Android arm64 | 构建并检查 APK 签名、生物验证权限、Java 宿主和原生库 | 调试签名 APK |
| iOS arm64 | 构建设备应用，检查应用标识、版本和 Face ID 用途说明 | 未签名 `.app` 的 ZIP |

进入 **Actions → Test and package Upass → 对应运行 → Artifacts** 下载 `upass-<平台>-preview`，保留 14 天。运行 `just` 查看本地任务。普通 CI 不发布；维护者更新 main 的版本后运行 `just release 0.4.1`（换成新版本号），四个平台全部验证通过后才会创建 GitHub 预发行版，不上架商店。测试使用临时库；它能验证取消/错误密钥不会解锁、改密令旧密钥失效、两库不可混用，但不能代替真机指纹或 Face ID 验收。

在本地复查已有包：`python3 qa/check-package.py macos`（也可用 `windows`、`android` 或 `ios`，第二个参数可指定 ZIP/APK 路径；Android 需设置 `ANDROID_HOME`）。iOS 检查的是保留 `Upass.app/` 顶层目录的 ZIP，不是签名 IPA。

[验证记录](../VERIFICATION.md) · [网站发布手册](../PAGES.md)
