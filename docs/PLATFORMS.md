# Upass 0.4.0 多端构建

在项目根目录使用 NSH **0.5.1** 和 `rust-toolchain.toml` 指定的 Rust。仓库是 Rust root 应用；不要用通用 JS runner 替换生成的可执行文件。以下命令只生成本地交付物，不上传商店。

| 目标 | 构建命令 | 交付 / 解锁方式 |
| --- | --- | --- |
| macOS 14+ | `scripts/package-macos.sh`（Xcode） | `dist/Upass-0.1.9/Upass.app`、版本 ZIP 和 SHA-256；主密码，可选 Touch ID。默认 ad-hoc 签名，未公证。 |
| Windows x64 | 在有 MSVC Build Tools、Windows SDK 的 Windows 上执行 `nsh package --target windows --out dist/windows` | `Upass.exe` 所在目录及 ZIP；主密码，不提供 Windows Hello。 |
| iOS 16+ | `rustup target add aarch64-apple-ios`，然后 `nsh package --target ios --out dist/ios` | 未签名设备 `.app`；安装到真机需要签名。支持 Touch ID 或 Face ID。 |
| iOS 模拟器 | Apple Silicon 上 `rustup target add aarch64-apple-ios-sim`，然后 `nsh package --target ios-simulator --out dist/ios-simulator` | 模拟器 `.app`，不用于验证 Secure Enclave 真机行为。 |
| Android 11+ (API 30) | `rustup target add aarch64-linux-android`，然后 `python3 scripts/package-android.py --debug` | `dist/android/*-arm64-v8a-debug.apk`；主密码，可选指纹等系统认定的强生物验证。 |

**Windows 交叉编译**：本机没有 MSVC 时，安装 MinGW-w64 和 `rustup target add x86_64-pc-windows-gnu`，执行 `scripts/package-windows-gnu.sh` 可打包同一个 NSH Win32 runner。该 ZIP 是未签名的便携预览包，不是 MSI 或商店安装包。

**iOS 签名**：在配置好开发者身份的 Mac 上，向设备打包命令追加 `--sign "$IOS_SIGN_IDENTITY" --profile "$IOS_PROFILE"`，生成签名 IPA。profile 必须覆盖 `app.upass.desktop`；不使用其他应用的签名资料。

**Android**：需要 JDK、Android SDK Platform 35、build-tools 35.0.0、NDK（本地使用 r27），设置 `ANDROID_HOME` 和 `ANDROID_NDK_HOME`。脚本先让 NSH 构建应用自己的 Rust `libnsh.so`，再加入生物验证权限、应用类和第二份 dex，最后对齐和签名。**不要分发中间的 NSH APK**，它不包含生物验证宿主。发行 APK 将 `--debug` 换为 `--keystore /path/to/release.keystore --key-alias YOUR_ALIAS`，通过环境变量 `NSH_KEYSTORE_PASSWORD` 提供密码（不要提交到仓库）。调试签名不是发行签名；此脚本不生成 Play Store AAB。

**数据与差异**：macOS 保持已有库目录并保留 AppKit 隐私/快捷键功能。Windows 使用 `%LOCALAPPDATA%\Upass`；手机使用 NSH 提供的应用私有目录。无需转换 `.upass` 文件；迁移请使用加密备份和主密码，换设备后单独启用生物验证。非 macOS 端默认在后台事件或会话满 5 分钟时锁定；可在解锁后的设置中自定分钟数或选择直到退出不自动锁库，未启用 macOS 专有的全局快速取用、快捷键录制和限时剪贴板。手机以「分类 / 条目 / 详情」切换视图，不提供 Chrome 扩展配对。

## 真机验收（使用临时测试库）

1. 保留一份独立加密备份。新建库并添加一条可核对的记录；没有启用生物验证时只能用主密码进入该库。
2. 在已解锁库的设置中重新输入主密码并启用。锁定后依次验证：取消不进入、验证成功能看到刚才的记录、主密码仍能进入。
3. 测试另一个库、切到后台、停用、改主密码、系统增删指纹/人脸、还原备份到另一台设备。失效后使用主密码，必要时先停用再启用。不要为了测试而改动真实用户的生物识别设置。
4. 无可用传感器或未录入生物识别的设备应显示不可用，不能退化成无保护的自动解锁。Windows 不应显示生物验证入口。
