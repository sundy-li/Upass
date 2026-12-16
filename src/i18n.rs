//! Only interface copy is translated. Never look up record values, names or tags.
use crate::preferences::english;
pub fn tr(s: &str) -> &str {
    if !english() {
        return match s {
            "Encrypted server sync" => "加密服务器同步",
            "Optional. Only encrypted vault snapshots leave this device. Use the URL and separate token from your server administrator." => {
                "可选功能。只有加密的保管库快照会离开设备。请使用管理员提供的网址和独立同步令牌。"
            }
            "Vault HTTPS URL" => "保管库 HTTPS 地址",
            "Sync token" => "同步令牌",
            "Vault-scoped token" => "此保管库专用令牌",
            "Both devices changed. Independent edits will be combined. Choose one complete entry for each conflict; values stay on this device." => {
                "两端均有修改。互不冲突的改动将合并；每处分歧请选择一份完整条目。明文只在本机处理。"
            }
            "Local" => "本机",
            "Server" => "服务器",
            "✓ Local" => "✓ 本机",
            "✓ Server" => "✓ 服务器",
            "Apply merge locally" => "在本机应用合并",
            "Cancel merge" => "取消合并",
            "Sync now" => "立即同步",
            "After a successful sync, this device remembers the URL and token for this vault." => {
                "同步成功后，本机会为这个库加密保存地址和令牌。"
            }
            "Saved on this device" => "本机已记住的同步地址",
            "Forget connection" => "忘记连接",
            "Connection forgotten on this device." => "已从本机移除同步地址和令牌。",
            "Could not remember this sync connection on this device." => {
                "未能在本机保存同步连接，下次需重新输入。"
            }
            "Could not read the saved sync connection. Enter the URL and token again." => {
                "无法读取已保存的连接，请重新输入同步链接。"
            }
            "Syncing…" => "正在同步…",
            "Restore server vault" => "恢复服务器上的保管库",
            "Encrypted snapshot uploaded." => "加密快照已上传。",
            "The server slot is empty." => "服务器槽位为空。",
            "Merge saved locally. Review your vault, then sync again to publish." => {
                "合并已保存到本机。请核对保管库，再次同步即可上传。"
            }
            "Choose a side for every conflict." => "请为每处分歧选择保留的版本。",
            "Merged vault exceeds its limits." => "合并后的保管库超过容量限制。",
            "Sync request failed. Check the HTTPS address, token and connection." => {
                "同步请求失败，请检查 HTTPS 地址、令牌和网络连接。"
            }
            "Server changed during sync. Sync again to review; your edits were kept." => {
                "同步期间服务器内容已变化。本机改动已保留，请再次同步核对。"
            }
            "Invalid or rolled-back sync history. No changes applied." => {
                "同步历史无效或已回退，未应用改动。"
            }
            "Different vault key. Use a new slot after changing the master password." => {
                "保管库密钥不同。更改主密码后请使用新槽位。"
            }
            "Vault is up to date." => "保管库已是最新版本。",
            "No common base. Restore the server copy into a new local vault, or use a new server slot." => {
                "没有共同版本。请将服务器副本恢复到新的本机库，或使用新的服务器槽位。"
            }
            "Downloaded and authenticated the new version. Previous copy backed up." => {
                "新版本已下载并验证。旧版本已备份。"
            }
            _ => s,
        };
    }
    match s {
        "SSH Agent 未启动，请检查本机 socket 目录或其他 Upass 实例。" => {
            "SSH Agent did not start. Check the local socket directory and other running instances of Upass."
        }
        "验证失败，未签名。" => "Authentication failed. Nothing was signed.",
        "请先解锁真实库。" => "Unlock a real vault first.",
        "此库已保存相同的密钥，请复用已有条目。" => {
            "This key is already stored in the vault. Use the existing item."
        }
        "条目不可用或已有密钥。" => "The item is unavailable or already has a key.",
        "请选择 OpenSSH 格式的 Ed25519 私钥文件，而不是 .pub、公钥证书或其他算法。" => {
            "Choose an OpenSSH Ed25519 private key, not a .pub file, certificate or other key type."
        }
        "该私钥已加密。请先输入私钥文件口令，再选择文件。" => {
            "Enter the private key passphrase before selecting the encrypted file."
        }
        "此私钥的加密参数不受支持。" => {
            "Unsupported private key encryption parameters."
        }
        "私钥口令错误或加密格式不受支持。" => {
            "Incorrect key passphrase or unsupported encryption format."
        }
        "自动锁库" => "Auto-lock",
        "当前：直到退出都不自动锁库" => "Current: stay unlocked until quit",
        "直到退出都不锁库" => "Stay unlocked until quit",
        "时限（分钟）" => "Timeout (minutes)",
        "锁库分钟数" => "Auto-lock minutes",
        "应用时限" => "Apply timeout",
        "请输入大于零的整数分钟。" => "Enter a positive whole number of minutes.",
        "不自动锁库时，即使休眠、锁屏或切入后台，保管库也会保持解锁。仍可手动锁定；退出后须重新验证。" => {
            "Until quit keeps the vault unlocked even on sleep, screen lock or backgrounding. You can still lock it manually. Reopening requires authentication."
        }
        "定时模式按在 Upass 内的闲置时间锁库；休眠或锁屏也会锁库。锁定会丢弃未保存的草稿。" => {
            "Timed mode locks after inactivity in Upass, on sleep or on screen lock. Locking discards unsaved drafts."
        }
        "定时模式按解锁后的时长锁库；切入后台也会锁库。" => {
            "Timed mode locks after the specified session duration or when the app enters the background."
        }
        "锁库会停止 SSH 签名。受信任连接的规则在下次解锁后恢复。" => {
            "Locking stops SSH signing. Trusted connections resume when you next unlock."
        }
        "始终信任此连接（所有本机应用）" => {
            "Always trust this connection (all local apps)"
        }
        "解锁期间，所有本机应用均可使用这把密钥登录上述账号和主机。规则下次解锁仍有效。" => {
            "While unlocked, any local app can use this key for this account and host. Trust persists across unlocks."
        }
        "撤销本库所有受信任的 SSH 连接" => {
            "Revoke all trusted SSH connections for this vault"
        }
        "本库 SSH 信任规则已撤销。" => "Trusted SSH connections revoked for this vault.",
        "无法读取 SSH 信任规则，请清除后重试。" => {
            "Cannot read trusted SSH connections. Clear them and try again."
        }
        "SSH 信任规则已满。" => "The SSH trust list is full.",
        "关闭 SSH Agent 并撤销授权" => "Disable SSH Agent and revoke permissions",
        "启用 SSH Agent" => "Enable SSH Agent",
        "复制 IdentityAgent 配置行" => "Copy IdentityAgent configuration line",
        "请在已解锁的真实库中管理密钥。" => "Unlock a real vault to manage keys.",
        "复制 Agent 登录公钥" => "Copy agent public key",
        "公钥已保存。" => "Public key saved.",
        "未保存，请选择新的文件名。" => "Not saved. Choose a new filename.",
        "生成 Agent 登录密钥（Ed25519）" => "Generate agent login key (Ed25519)",
        "密钥已保存。" => "Key saved.",
        "私钥已加密保存。原文件未删除。" => {
            "Private key stored encrypted. The original file was not removed."
        }
        "读取密钥失败。" => "Could not read the key.",
        "Upass 主密码" => "Upass master password",
        "允许 SSH 使用这把密钥签名？" => "Allow SSH to sign with this key?",
        "保管库已解锁。本次验证仅授权 SSH 签名。请核对来源、账号和主机指纹，输入主密码；已启用 Touch ID 时可留空验证。" => {
            "Your vault is unlocked. This approval is for SSH signing only. Check the source, account and host fingerprint. Enter the master password, or leave it blank to use Touch ID if enabled."
        }
        "技术详情" => "Technical details",
        "服务器主机指纹" => "Server host fingerprint",
        "☑ Touch ID 验证成功后直接签名" => "☑ Sign directly with Touch ID",
        "☐ Touch ID 验证成功后直接签名" => "☐ Sign directly with Touch ID",
        "仅适用于已启用 Touch ID 的库。关闭后，先点允许再验证。" => {
            "Applies to vaults with Touch ID enabled. Turn off to click Allow before verifying."
        }
        "核对来源与主机指纹。触碰 Touch ID 即按所选时限授权签名，也可输入主密码后按回车。" => {
            "Check the source and host fingerprint. Touch ID approves signing for the selected duration, or enter your master password and press Return."
        }
        "记住到锁库" => "Until vault locks",
        "仅一次" => "Just once",
        "自定义小时" => "Custom duration",
        "小时（1–168）" => "Hours (1–168)",
        "小时" => "Hours",
        "SSH 签名授权主密码" => "Master password for SSH signing",
        "拒绝签名" => "Deny signing",
        "允许签名" => "Allow signing",
        "请输入 1–168 之间的整数小时。" => {
            "Enter a whole number of hours from 1 to 168."
        }
        "验证码" => "One-time code",
        "从同步服务器恢复…" => "Restore from sync server…",
        "连接信息" => "Connection details",
        "SSH 密钥" => "SSH Key",
        "公钥导出邮箱（本机所有保管库）" => {
            "Public key email (all vaults on this device)"
        }
        "保存公钥邮箱" => "Save public key email",
        "复制或另存公钥时作为行末备注；留空则不添加。" => {
            "Append as a comment when copying or saving public keys. Leave blank for no comment."
        }
        "公钥邮箱设置已保存。" => "Public key email setting saved.",
        "请输入单个有效邮箱，或留空。" => {
            "Enter one valid email address or leave it blank."
        }
        "导出加密私钥" => "Export encrypted private key",
        "导出的副本可脱离 Upass 使用，锁库不会撤销它。请妥善保管文件和口令。" => {
            "This copy works outside Upass. Locking the vault will not revoke it. Protect both the file and its passphrase."
        }
        "新文件口令" => "New file passphrase",
        "确认文件口令" => "Confirm file passphrase",
        "再次输入文件口令" => "Re-enter the file passphrase",
        "验证并选择保存位置" => "Verify and choose destination",
        "加密私钥已导出。" => "Encrypted private key exported.",
        "文件口令至少需要 12 个字符，且不能包含换行。" => {
            "Use at least 12 characters without line breaks for the file passphrase."
        }
        "两次输入的文件口令不一致。" => "File passphrases do not match.",
        "无法生成加密私钥文件。" => "Could not create the encrypted private key.",
        "导入 OpenSSH Ed25519 私钥" => "Import OpenSSH Ed25519 private key",
        "私钥文件口令（未加密则留空）" => {
            "Key passphrase (leave blank for unencrypted files)"
        }
        "文件口令" => "Key passphrase",
        "另存公钥（.pub）" => "Save public key (.pub)",
        "输入主密码，解锁这台设备上的私人保管库。" => {
            "Enter your master password to unlock the vault on this device."
        }
        "将手指放在触控 ID 上解锁，也可以输入主密码。" => {
            "Rest your finger on Touch ID to unlock, or enter your master password."
        }
        "始终优先使用生物验证" => "Always try biometrics first",
        "下次解锁时自动验证；取消后可输入主密码。" => {
            "Try automatically on the next unlock. Cancel to enter your master password."
        }
        "使用生物验证解锁" => "Unlock with biometrics",
        "触控 ID 暂不可用，请稍后重试或输入主密码。" => {
            "Touch ID is temporarily unavailable. Try again or enter your master password."
        }
        "请将 Upass 解锁窗口切到前台，再试一次。" => {
            "Bring the Upass unlock window to the foreground and try again."
        }
        "启用本库生物验证" => "Enable biometrics for this vault",
        "停用生物验证" => "Disable biometrics",
        "设备未配置可用的生物验证。" => "Biometrics are not available on this device.",
        "生物验证未完成或已失效，请使用主密码。" => {
            "Biometric unlock did not complete. Use your master password."
        }
        "切入后台或解锁满 5 分钟时自动锁定。" => {
            "Locks in the background or after five minutes unlocked."
        }
        "此平台暂未启用安全剪贴板。" => {
            "Secure clipboard is not yet available on this platform."
        }
        "Chrome 扩展" => "Chrome extension",
        "仅本次解锁有效。只把配对码粘贴到 Upass 扩展，不要粘贴到网页。" => {
            "For this unlocked session only. Paste the pairing code into the Upass extension, never into a website."
        }
        "复制配对码" => "Copy pairing code",
        "断开扩展" => "Disconnect extension",
        "信任此浏览器…" => "Trust this browser…",
        "撤销浏览器信任" => "Revoke browser trust",
        "信任浏览器在每次解锁此库后访问已授权站点？" => {
            "Trust this browser for authorized sites whenever you unlock this vault?"
        }
        "临时配对在锁库时结束。信任浏览器仅对本机此库有效，解锁后自动重连；只把配对码粘贴到扩展。" => {
            "Session pairing ends on lock. A trusted browser reconnects after you unlock this local vault. Paste pairing codes only in the extension."
        }
        "启用本次配对" => "Enable session pairing",
        "无法启动本机连接，请检查端口 47631 是否被占用。" => {
            "Could not start local pairing. Check whether port 47631 is in use."
        }
        "快速取用（快捷键不可用）" => "Quick Access (shortcut unavailable)",
        "SSH 登录" => "SSH login",
        "复制 SSH 命令" => "Copy SSH command",
        "复制 SSH 公钥" => "Copy SSH public key",
        "导入 Ed25519 公钥" => "Import Ed25519 public key",
        "请填写有效的 SSH 主机地址（主机名、IP 或 主机:端口）和用户名。" => {
            "Enter a valid SSH hostname, IP address or host:port, and an optional username."
        }
        "在终端执行命令，核对主机指纹后再粘贴密码。Upass 不会自动发送凭据。" => {
            "Run the command in your terminal. Verify the host fingerprint before pasting a password. Upass never sends credentials automatically."
        }
        "仅支持单行 OpenSSH Ed25519 公钥，不接受私钥、证书或 authorized_keys 选项。" => {
            "Select one plain OpenSSH Ed25519 public key, not a private key, certificate, or authorized_keys options."
        }
        "此公钥已存在。" => "This public key is already present.",
        "已有同名附件，请先重命名文件。" => {
            "An attachment has this name. Rename the file first."
        }
        "SSH 公钥已保存。" => "SSH public key saved.",
        "快速取用" => "Quick Access",
        "关闭快捷键" => "Disable shortcut",
        "空格" => "Space",
        "快速取用快捷键" => "Quick Access shortcut",
        "当前设置" => "Current setting",
        "录制时按住至少两个修饰键，再按字母、数字或空格。Esc 取消。" => {
            "Hold at least two modifiers, then press a letter, digit, or Space. Esc cancels."
        }
        "录制快捷键" => "Record shortcut",
        "取消录制" => "Cancel recording",
        "组合无效，请重新按键。" => "Invalid combination. Try again.",
        "请按下新的组合键…" => "Press your new shortcut…",
        "快速搜索条目" => "Quick search items",
        "搜索条目操作" => "Filter actions",
        "没有匹配的操作" => "No matching actions",
        "条目操作" => "Actions",
        "条目详情" => "Inspector",
        "保管库视图" => "Library views",
        "上一条" => "Previous item",
        "下一条" => "Next item",
        "↑ ↓ 选择　↵ 执行操作" => "↑ ↓ Select   ↵ Run action",
        "↑ ↓ 选择　↵ 查看操作" => "↑ ↓ Select   ↵ Show actions",
        "Esc 返回搜索" => "Esc Back to results",
        "无法注册此快捷键，可能已被占用。请更换组合。" => {
            "Shortcut unavailable; it may already be in use. Choose another combination."
        }
        "此条目没有该字段。" => "No such field on this item.",
        "↵ 密码" => "↵ Password",
        "⌘U 账号" => "⌘U Username",
        "⌘T 验证码" => "⌘T Code",
        "从 1Password 迁移" => "Import from 1Password",
        "选择 .1pux 并对账" => "Choose .1pux and review",
        "1PUX 是明文。一次选择一个源库；不会覆盖已有条目。请核对差异并单独检查 Passkey。" => {
            "1PUX is unencrypted. Choose one source vault at a time. Existing items are kept. Review differences and check passkeys separately."
        }
        "将所选源库导入当前库" => "Import source into this vault",
        "导入完成，可在设置中回退。" => "Imported. You can roll back in Settings.",
        "上一页" => "Previous",
        "下一页" => "Next",
        "自动轮换备份" => "Rotating backups",
        "保留最近七个有变更的 UTC 日期。默认在本机；防止设备丢失请另选独立磁盘。" => {
            "Keeps the last seven changed UTC dates. Choose a separate disk for protection against device loss."
        }
        "最近备份" => "Last backup",
        "选择备份目录" => "Choose backup folder",
        "立即备份" => "Back up now",
        "自动备份失败；请检查备份位置或重新选择目录。" => {
            "Backup failed. Check the destination or select another folder."
        }
        "可移植导出" => "Portable export",
        "导出明文 JSON" => "Export unencrypted JSON",
        "JSON 可由其他工具读取，不受主密码保护。不是加密备份。" => {
            "Readable by other tools, without the master password. Not an encrypted backup."
        }
        "导出整个库的明文 JSON？包含密码、验证码种子、附件和历史记录。" => {
            "Export the entire vault unencrypted, including passwords, OTP seeds, attachments and history?"
        }
        "明文文件已写入，请妥善处置。" => {
            "Unencrypted file saved. Handle it with care."
        }
        "可迁入" => "Ready",
        "已存在，跳过" => "Already present; skipped",
        "有差异" => "Partial",
        "无法迁入" => "Blocked",
        "未映射类别 → 安全笔记" => "Unmapped category → secure note",
        "Passkey 不可迁移" => "Passkey not transferable",
        "验证码仅保留原值" => "OTP retained as text only",
        "其他密码 → 保密字段" => "Additional password → protected field",
        "附加网址 → 保密字段" => "Additional URL → protected field",
        "缺少来源标识" => "Missing source ID",
        "未知条目状态" => "Unknown item state",
        "不支持的条目结构" => "Unsupported item structure",
        "旧密码仅保留最近 5 次" => "Only the last five passwords are kept",
        "无法读取此 1PUX 文件（需要未加密的 v3 ZIP）。" => {
            "Cannot read this 1PUX file (expected an unencrypted v3 ZIP)."
        }
        "1PUX 超出安全读取上限，请按库分批迁移。" => {
            "1PUX exceeds the import limit. Use a smaller export."
        }
        "界面设置" => "Appearance",
        "外观模式" => "Appearance mode",
        "浅色主题" => "Light theme",
        "深色主题" => "Dark theme",
        "软件语言" => "Language",
        "跟随系统" => "System",
        "浅色" => "Light",
        "深色" => "Dark",
        "这些设置应用于这台 Mac 上的所有保管库。" => {
            "These preferences apply to every vault on this Mac."
        }
        "无法保存本机偏好设置。" => "Could not save preferences on this Mac.",
        "全部条目" => "All items",
        "收藏夹" => "Favorites",
        "登录项目" => "Logins",
        "银行卡" => "Cards",
        "安全笔记" => "Notes",
        "密码检查" => "Password check",
        "回收站" => "Trash",
        "标签" => "Tags",
        "新建标签" => "New tag",
        "暂无标签" => "No tags yet",
        "保管库设置" => "Settings",
        "立即锁定" => "Lock vault",
        "退出演示" => "Exit demo",
        "新建条目" => "New item",
        "编辑条目" => "Edit item",
        "放弃修改" => "Discard",
        "保存条目" => "Save item",
        "文件" => "File",
        "视图" => "View",
        "工具" => "Tools",
        "升级保管库加密" => "Upgrade Vault Encryption",
        "保管库安全" => "Vault security",
        "每次保存使用独立数据密钥" => "A fresh data key is generated for every save.",
        "旧格式：保存不会自动升级至 v3" => {
            "Legacy format: saving will not automatically upgrade to v3."
        }
        "同步策略（非连接实测）" => "Sync policy (not negotiated status)",
        "升级前请备份，并确认所有设备都能打开 v3。" => {
            "Back up and verify v3 support on every device before upgrading."
        }
        "请先同步所有设备并另存备份。旧版客户端不能打开 v3。" => {
            "Sync all devices and save a separate backup first. Older clients cannot open v3."
        }
        "推荐创建副本：只复制本机已保存内容，原库及旧同步连接不变。" => {
            "Recommended: copy saved local data. The original and its sync connection stay intact."
        }
        "新库沿用主密码。请重新启用生物验证、配对浏览器，并使用全新的同步槽位。" => {
            "Same master password. Re-enroll biometrics, pair browsers again and use a new sync slot."
        }
        "创建 v3 副本并锁定" => "Create v3 Copy and Lock",
        "新库名称" => "New vault name",
        "v3 副本已创建，请解锁并核对内容。" => {
            "Created a v3 copy. Unlock and check its contents."
        }
        "请使用全新的保管库名称。" => "Choose a new, unused vault name.",
        "仅限独立本地库。旧版应用无法打开 v3，主密码不变。" => {
            "Standalone vaults only. Older apps cannot open v3. Your password stays the same."
        }
        "原库将在同目录保留为 before-v3.upass。升级后将锁定。" => {
            "The original stays alongside the vault as before-v3.upass. Upgrading locks the vault."
        }
        "确认升级至 v3 并锁定" => "Upgrade to v3 and Lock",
        "仅支持独立本地库。检测到生物验证或同步配置，未升级。" => {
            "Upgrade stopped: biometric or sync settings detected. Only standalone vaults are supported."
        }
        "无法创建 before-v3.upass，请检查已有备份与磁盘空间。" => {
            "Cannot create before-v3.upass. Check for an existing backup and available space."
        }
        "保管库已是 v3。" => "This vault is already v3.",
        "备份与恢复" => "Backup and recovery",
        "保管库同步" => "Vault sync",
        "扩展配对" => "Extension pairing",
        "启用自动同步（浏览时每分钟）" => {
            "Enable automatic sync (every minute while browsing)"
        }
        "此令牌无发布权限；本机更改已保留。" => {
            "This token cannot publish changes. Local edits were kept."
        }
        "关闭自动同步" => "Disable automatic sync",
        "正在同步，请稍后重试。" => "Sync in progress. Try again shortly.",
        "同步有分歧，自动同步已关闭。请在保管库同步中核对。" => {
            "Vaults diverged. Automatic sync is off. Open Vault sync to review."
        }
        "撤销本机 API 代理授权" => "Revoke Local API Proxy Grant",
        "最近使用" => "Recent",
        "最近使用只保留本次解锁期间的 20 条记录，锁库即清空。" => {
            "Recent keeps up to 20 items in memory until the vault locks."
        }
        "清空最近使用" => "Clear recent",
        "关闭最近使用" => "Disable recent",
        "启用最近使用" => "Enable recent",
        "上次同步成功" => "Last sync succeeded",
        "同步失败 · 请重试" => "Sync failed · Retry",
        "同步冲突 · 请核对" => "Sync conflict · Review",
        "检查更新" => "Check for Updates",
        "打开发布页" => "Open Releases",
        "自动化密钥" => "Automation keys",
        "自动化访问权限" => "Automation access",
        "仅个人" => "Private",
        "本机 CLI" => "Local CLI",
        "可授权给 CI" => "Local + CI",
        "仅代理" => "Proxy only",
        "默认仅个人。CI 允许本机 CLI 和新签发的服务授权；仅代理不允许直接读取。" => {
            "Private by default. CI allows local CLI use and new grants. Proxy only blocks direct reads."
        }
        "修改权限不会撤回已签发的快照，请在服务端单独撤销。" => {
            "Policy changes do not recall issued snapshots. Revoke them on the server."
        }
        "此类别不支持自动化，或需先保存类别更改。" => {
            "Unsupported category or unsaved category change."
        }
        "新增或改名的自定义字段请先保存，再重新编辑并授权。" => {
            "Save new or renamed custom fields before granting access. Names must be unique."
        }
        "同步链接" => "Sync link",
        "复制一次性配对链接" => "Copy one-time pairing link",
        "粘贴完整同步链接，成功后将在本机加密保存。" => {
            "Paste the full sync link. It is saved encrypted on this device after sync."
        }
        "请粘贴完整同步链接，包括 # 后的连接信息。" => {
            "Paste the full sync link, including the part after #."
        }
        "连接与管理设备" => "Pair and Manage Devices",
        "扫码配对或从同步服务器恢复…" => "Scan to pair or restore from sync…",
        "连接已有保管库" => "Connect an existing vault",
        "扫描配对二维码" => "Scan pairing QR code",
        "配对邀请（可粘贴二维码内容）" => "Pairing invitation (paste QR contents)",
        "生成只读二维码" => "Create read-only QR code",
        "生成读写二维码" => "Create read-write QR code",
        "新设备显示的六位码" => "Six digits shown on the new device",
        "确认服务器并申请配对" => "Confirm server and request pairing",
        "批准配对" => "Approve pairing",
        "取消邀请" => "Cancel invitation",
        "查看已配对设备" => "Show paired devices",
        "撤销设备" => "Revoke device",
        "授权命令行请求…" => "Authorize CLI Request…",
        "导入…" => "Import…",
        "导出…" => "Export…",
        "窗口" => "Window",
        "菜单" => "Menu",
        "导入 / 导出" => "Import / Export",
        "选择导入来源" => "Choose an import source",
        "导入" => "Import",
        "导出" => "Export",
        "系统选完文件后，如已锁定请重新解锁，再点预览或保存。" => {
            "After choosing a file, unlock again if prompted, then select Preview or Save."
        }
        "恢复时需要备份创建时的主密码。" => {
            "Restore with the master password used when the backup was created."
        }
        "无法写入所选文件。" => "Could not write the selected file.",
        "无法读取所选文件。" => "Could not read the selected file.",
        "搜索当前列表" => "Search this list",
        "清除搜索" => "Clear search",
        "暂无条目" => "No items yet",
        "切换分类或添加条目。" => "Choose another category or add an item.",
        "返回条目" => "Back to items",
        "返回" => "Back",
        "收藏" => "Favorite",
        "取消收藏" => "Unfavorite",
        "编辑" => "Edit",
        "复制" => "Copy",
        "显示" => "Show",
        "隐藏" => "Hide",
        "打开网站" => "Open site",
        "条目名称" => "Item name",
        "条目类型" => "Item type",
        "用户名" => "Username",
        "密码" => "Password",
        "网站" => "Website",
        "持卡人" => "Cardholder",
        "卡号" => "Card number",
        "有效期" => "Expiry",
        "账号或姓名" => "Account or name",
        "保密字段" => "Secret value",
        "网址或有效期" => "Website or expiry",
        "密码生成器" => "Password generator",
        "符号：开" => "Symbols: on",
        "符号：关" => "Symbols: off",
        "生成并填入" => "Generate and fill",
        "生成后替换当前草稿中的密码。" => "Replaces the password in this draft.",
        "动态验证码（选填，Base32 或 otpauth 链接）" => {
            "One-time code (optional Base32 secret or otpauth URL)"
        }
        "TOTP 密钥" => "TOTP secret",
        "动态验证码" => "One-time code",
        "复制验证码" => "Copy code",
        "自定义保密字段" => "Custom secret fields",
        "添加字段" => "Add field",
        "移除字段" => "Remove field",
        "字段内容" => "Field value",
        "字段名称" => "Field name",
        "复制字段" => "Copy field",
        "查看字段" => "Show field",
        "收起字段" => "Hide field",
        "备注" => "Notes",
        "查看备注" => "Show notes",
        "收起备注" => "Hide notes",
        "写下需要保管的内容" => "Write a private note",
        "例如：工作, 个人" => "e.g. Work, Personal",
        "搜索名称、账号、标签" => "Search names, accounts, tags",
        "输入标签名称" => "Enter a tag name",
        "标签名称" => "Tag name",
        "创建标签" => "Create tag",
        "取消" => "Cancel",
        "移入回收站" => "Move to trash",
        "恢复条目" => "Restore item",
        "永久删除" => "Delete permanently",
        "确认永久删除" => "Confirm deletion",
        "永久删除后无法从此库恢复。" => {
            "This item cannot be recovered after deletion."
        }
        "放弃当前草稿？" => "Discard the current draft?",
        "继续编辑" => "Keep editing",
        "放弃并切换" => "Discard and continue",
        "没有匹配的条目" => "No matching items",
        "试试名称、标签或用户名中的其他关键词。" => {
            "Try another name, tag or username."
        }
        "从第一个条目开始" => "Add your first item",
        "添加登录信息、银行卡或一篇安全笔记。" => {
            "Save a login, card or secure note."
        }
        "没有发现密码提醒" => "No password warnings",
        "这里会列出缺失、少于 12 位或重复使用的登录密码。" => {
            "Missing, short and reused login passwords appear here."
        }
        "回收站为空" => "Trash is empty",
        "移入回收站的条目可以在这里恢复。" => "Restore deleted items here.",
        "此标签还没有条目" => "No items with this tag",
        "点「新建条目」，当前标签会自动填入。" => {
            "Choose New item to create one with this tag."
        }
        "收藏夹为空" => "No favorites yet",
        "在条目详情中点「收藏」，就能从这里快速找到。" => {
            "Mark an item as a favorite to see it here."
        }
        "这个分类还没有条目" => "No items in this category",
        "新建条目时可以选择相应的类别。" => "Create an item with the matching type.",
        "WORKSPACE   /   编辑台" => "WORKSPACE",
        "INDEX   /   索引" => "INDEX",
        "RECORD   /   条目详情" => "RECORD   /   DETAIL",
        "TAGS   /   标签" => "TAGS",
        "PREFERENCES   /   本机" => "SETTINGS   /   LOCAL MAC",
        "SECURITY   /   主密码" => "SECURITY   /   MASTER PASSWORD",
        "LIBRARY   /   本机目录" => "LIBRARY   /   LOCAL MAC",
        "演示库" => "Demo vault",
        "分类" => "Categories",
        "条目" => "Items",
        "详情" => "Details",
        "这些设置应用于这台设备上的所有保管库。" => {
            "These settings apply to all vaults on this device."
        }
        "创建副本" => "Duplicate",
        "副本" => "Copy",
        "全部" => "All",
        "重复" => "Reused",
        "缺失" => "Missing",
        "弱密码" => "Weak",
        "已归档 · 请先恢复再使用" => "Archived · restore to use",
        "回收站 · 请先恢复再使用" => "In trash · restore to use",
        "查找已有标签" => "Find existing tags",
        "合并标签" => "Merge tag",
        "重命名标签" => "Rename tag",
        "删除标签" => "Delete tag",
        "目标标签名称" => "Destination tag",
        "仅移除标签，不删除条目。" => "Only the tag is removed. Items are kept.",
        "请选择已有的其他标签。" => "Select another existing tag.",
        "确认" => "Confirm",
        "密码历史" => "Password history",
        "复制旧密码" => "Copy previous password",
        "添加附件" => "Add attachment",
        "移除附件" => "Remove attachment",
        "从保管库移除此附件？" => "Remove this attachment from the vault?",
        "另存明文附件" => "Export unencrypted file",
        "明文附件已保存。" => "Unencrypted attachment saved.",
        "加密分享" => "Encrypted share",
        "分享口令（至少 12 字符）" => "Sharing passphrase (12+ characters)",
        "重复分享口令" => "Confirm sharing passphrase",
        "保存分享文件" => "Save encrypted share",
        "加密分享已保存。" => "Encrypted share saved.",
        "包含当前字段、验证码种子和附件，不含历史密码。请通过另一渠道告知口令；发出后无法撤回。" => {
            "Includes current fields, OTP seed and attachments, not password history. Send the passphrase separately. Shares cannot be revoked."
        }
        "导入回退" => "Import recovery",
        "暂无导入前快照。" => "No pre-import snapshot yet.",
        "恢复到上次导入前" => "Restore pre-import snapshot",
        "回退整个保管库？当前状态将另存加密备份。" => {
            "Roll back the entire vault? The current version will be backed up first."
        }
        "已恢复导入前状态。" => "Pre-import snapshot restored.",
        "同步文件夹" => "Folder sync",
        "选择专用云盘文件夹交换加密快照。两端同时修改时停止，不覆盖。" => {
            "Choose a dedicated cloud folder for encrypted snapshots. Divergent changes stop sync without overwriting either version."
        }
        "选择文件夹并同步" => "Choose folder and sync",
        "接收加密分享" => "Receive encrypted share",
        "解密后另存为新条目，不覆盖同名条目。" => {
            "Decrypt into a new item. Existing items are not overwritten."
        }
        "分享口令" => "Sharing passphrase",
        "选择分享文件" => "Choose shared file",
        "分享条目已导入。" => "Shared item imported.",
        "同步版本有冲突或不完整。双方文件均已保留，请在独立库中恢复核对。" => {
            "Conflicting or incomplete sync history. Both versions are preserved. Restore to separate vaults to compare."
        }
        "两端版本一致。" => "Vault is up to date.",
        "已发布初始加密快照。" => "Published initial encrypted snapshot.",
        "已发布新加密快照。" => "Published encrypted snapshot.",
        "已接收新快照，原版本已备份。" => {
            "Received new snapshot. The previous version was backed up."
        }
        "请使用不同于主密码的分享口令。" => {
            "Choose a sharing passphrase different from the master password."
        }
        "请先恢复条目。" => "Restore this item first.",
        "不是 Upass 加密分享文件。" => "Not an encrypted Upass share.",
        "分享文件必须只有一个条目。" => "A share must contain one item.",
        "快照与当前密钥不符。请使用原主密码恢复到独立库。" => {
            "This snapshot uses another key. Restore it to a separate vault with its original master password."
        }
        "附件名称无效。" => "Invalid attachment name.",
        "无法读取附件。" => "Could not read attachment.",
        "请选择不超过 1 MiB 的普通文件。" => {
            "Choose a regular file no larger than 1 MiB."
        }
        "每个条目最多 4 个附件。" => "At most four attachments per item.",
        "附件无效。" => "Invalid attachment.",
        "附件无效（每项最多 4 个，每个 1 MiB）。" => {
            "Invalid attachment (up to four files of 1 MiB per item)."
        }
        "密码历史无效。" => "Invalid password history.",
        "归档" => "Archive",
        "已归档" => "Archived",
        "取消归档" => "Unarchive",
        "没有归档的条目" => "No archived items",
        "右键条目并选择「归档」。" => "Right-click an item and choose Archive.",
        "添加标签" => "Add tags",
        "更改分类" => "Change category",
        "审计" => "Audit",
        "其他" => "Others",
        "  ·  已收藏" => "  ·  Favorite",
        "演示模式 · 不写入磁盘" => "Demo vault · In memory only",
        "本机保管库 · 加密存储" => "Local vault · Encrypted",
        "⌘F 搜索     ⌘N 新建     ⌘, 设置" => "⌘F Search     ⌘N New     ⌘, Settings",
        "私人保管库" => "Private vault",
        "你的密码，只留在你的设备上。" => "Your passwords stay on your device.",
        "创建你的保管库" => "Create your vault",
        "恢复加密备份" => "Restore a backup",
        "欢迎回来" => "Welcome back",
        "设置一个只有你知道的主密码。无需注册，也没有找回密码的后门。" => {
            "Choose a master password only you know. No account or password recovery service."
        }
        "输入创建备份时的主密码。验证成功后才会写入本机。" => {
            "Enter the original master password to verify and restore the backup."
        }
        "输入主密码，解锁这台 Mac 上的私人保管库。" => {
            "Enter your master password to unlock the vault on this Mac."
        }
        "主密码" => "Master password",
        "至少 12 个字符" => "At least 12 characters",
        "输入主密码" => "Enter master password",
        "确认主密码" => "Confirm master password",
        "再次输入主密码" => "Repeat master password",
        "创建保管库" => "Create vault",
        "验证并恢复" => "Verify and restore",
        "解锁保管库" => "Unlock vault",
        "体验演示库" => "Try demo vault",
        "返回创建" => "Back to setup",
        "从备份恢复" => "Restore from backup",
        "切换或新建库" => "Switch or create vault",
        "选择保管库" => "Choose vault",
        "每个库使用独立的主密码。库名用于查找，不会加密。" => {
            "Each vault uses its own master password. Vault names are not encrypted."
        }
        "新保管库名称" => "New vault name",
        "例如：工作资料" => "e.g. Work",
        "新建独立库" => "Create separate vault",
        "隔离测试目录" => "Isolated test directory",
        "临时演示库" => "Demo vault",
        "演示数据只在内存中，退出后修改即丢弃。" => {
            "Demo records live in memory. Changes are discarded on exit."
        }
        "隐私与锁定" => "Privacy and locking",
        "5 分钟未在 Upass 操作后自动锁定。休眠或锁屏也会触发锁定。锁定会丢弃未保存的草稿。" => {
            "Locks after 5 minutes of inactivity, on sleep or on screen lock. Unsaved drafts are discarded."
        }
        "使用复制按钮时，内容 30 秒后清除，不会清除随后复制的其他内容。" => {
            "Copied secrets expire after 30 seconds. New clipboard content is left alone."
        }
        "在访达中显示文件" => "Show in Finder",
        "更改主密码" => "Change master password",
        "管理本机保管库…" => "Manage local vaults…",
        "删除…" => "Delete…",
        "删除本机保管库" => "Delete local vault",
        "删除本机保管库…" => "Delete local vault…",
        "确认永久删除本机库？" => "Permanently delete this local vault?",
        "永久删除此设备上的库文件、库目录内的自动备份、同步配对和信任记录。不会删除服务器、其他设备或外部备份。此操作不可撤销。" => {
            "Permanently remove the vault file, automatic backups in its local directory, sync pairing and trust records. Server copies, other devices and external backups are not affected. This cannot be undone."
        }
        "文件类型或路径异常，已停止删除。" => {
            "Deletion stopped: unexpected file type or path."
        }
        "已删除本机保管库文件。服务器和其他设备未更改。" => {
            "Local vault files deleted. The server and other devices were not changed."
        }
        "加密备份" => "Encrypted backup",
        "保存加密备份" => "Save encrypted backup",
        "保存独立的加密快照。请使用新文件名，恢复时需要备份创建时的主密码。要并排验证备份，可在锁定页新建独立库，然后选「从备份恢复」。" => {
            "Save an encrypted snapshot under a new name. Restore it with its original master password in a separate vault."
        }
        "从 Enpass 迁移" => "Import from Enpass",
        "支持 Enpass 6 明文 JSON。请在可信的本机目录中导出，导入后自行处理明文文件。Upass 不会更改原文件。" => {
            "Export plain JSON from Enpass 6 to a trusted local folder. Upass leaves the original file unchanged; dispose of it securely after import."
        }
        "选择 JSON 并预览" => "Choose JSON and preview",
        "取消导入" => "Cancel import",
        "确认导入" => "Confirm import",
        "标签随条目导入，嵌套文件夹转为路径标签。附件和历史记录不导入。" => {
            "Tags stay with their items; nested folders become path tags. Attachments and history are not imported."
        }
        "更改并锁定" => "Change and lock",
        "只更新本机保管库，不会更新此前的加密备份。完成后请使用新主密码重新解锁。" => {
            "Only this vault will change. Existing backups keep their original password. Unlock again with your new password."
        }
        "当前主密码" => "Current master password",
        "新主密码" => "New master password",
        "确认新密码" => "Confirm new password",
        "再次输入新密码" => "Repeat new password",
        "条目已保存。" => "Item saved.",
        "标签已创建。" => "Tag created.",
        "条目已恢复。" => "Item restored.",
        "已生成密码，保存后生效。" => "Password generated. Save the item to keep it.",
        "条目已永久删除。" => "Item permanently deleted.",
        "已移入回收站，可随时恢复。" => "Moved to trash. You can restore it later.",
        "加密备份已保存。" => "Encrypted backup saved.",
        "无法打开文件选择器。" => "Could not open the file picker.",
        "无法打开保存面板。" => "Could not open the save dialog.",
        "访达未能打开保管库目录。" => "Finder could not open the vault folder.",
        "系统未能打开此网站。" => "Could not open the website.",
        "已复制 · 剪贴板将在 30 秒后清除" => "Copied · Clipboard clears in 30 seconds",
        "未能写入剪贴板。" => "Could not write to clipboard.",
        "最多 64 个自定义字段。" => "Up to 64 custom fields are supported.",
        "找不到条目。" => "Item not found.",
        "这个标签已经存在。" => "This tag already exists.",
        "请为条目填写名称。" => "Enter an item name.",
        "请输入主密码。" => "Enter your master password.",
        "请输入原保管库的主密码。" => "Enter the original vault's master password.",
        "正在解锁…" => "Unlocking…",
        "下载失败" => "Download failed",
        "快照超过 16 MiB 下载上限。" => "The snapshot exceeds the 16 MiB download limit.",
        "快照未完整接收，请检查网络后重试。" => {
            "The snapshot download was interrupted. Check your network and retry."
        }
        "服务器没有返回有效的快照版本，请检查是否使用了同步服务的完整地址。" => {
            "No valid snapshot revision was returned. Check the full sync URL."
        }
        "服务器拒绝访问，请检查同步令牌和访问权限。" => {
            "Access denied. Check the sync token and permissions."
        }
        "请求过于频繁，请稍后重试。" => "Too many requests. Try again later.",
        "同步服务暂不可用，请稍后重试或检查服务器。" => {
            "Sync service unavailable. Try again later or check the server."
        }
        "服务器要求重定向。为保护令牌，请直接填写最终的 HTTPS 同步地址。" => {
            "The server requested a redirect. Enter the final HTTPS sync URL to protect your token."
        }
        "无法解析服务器域名，请检查网址和设备的 DNS 或私网连接。" => {
            "Cannot resolve the server name. Check the URL, DNS and private network connection."
        }
        "重试下载" => "Retry download",
        "快照下载成功" => "Snapshot downloaded",
        "请输入完整的 HTTPS 保管库地址，包含 /v1/vaults/ 和 32 位库 ID。" => {
            "Enter the full vault HTTPS URL, including /v1/vaults/ and its 32-character ID."
        }
        "令牌格式不正确，请从配对信息复制完整的 64 位小写十六进制令牌。" => {
            "Copy the full 64-character lowercase hexadecimal token from your pairing details."
        }
        "无法建立安全连接。请检查服务器证书和设备时间。" => {
            "Secure connection failed. Check the server certificate and device clock."
        }
        "服务器响应超时，请检查网络后重试。" => {
            "The server timed out. Check the network and retry."
        }
        "无法连接同步服务器。请检查地址、网络和私网连接。" => {
            "Could not reach the sync server. Check the address, network and private network connection."
        }
        "服务器未找到此保管库或令牌不匹配，请核对两者是否来自同一组配对信息。" => {
            "Vault not found or token rejected. Check that both come from the same pairing details."
        }
        "离开应用或锁定后，本次操作已中断。请重试。" => {
            "Interrupted after leaving or locking the app. Please retry."
        }
        "正在连接服务器…" => "Connecting to server…",
        "已下载" => "Downloaded",
        "正在下载…" => "Downloading…",
        "下载加密快照" => "Download encrypted snapshot",
        "原库主密码" => "Original vault master password",
        "隐藏主密码" => "Hide master password",
        "显示主密码" => "Show master password",
        "此名称已有保管库，请换一个本地名称。" => {
            "A local vault already has this name. Choose another name."
        }
        "1 / 2  连接服务器并下载加密快照。此步骤不会打开保管库。" => {
            "1 / 2  Connect and download the encrypted snapshot. This does not unlock it."
        }
        "2 / 2  快照已下载。使用原库主密码在本机解密，不会覆盖已有库。" => {
            "2 / 2  Snapshot downloaded. Unlock locally with the original password. Existing vaults will not be overwritten."
        }
        "已解密，但保管库内容格式不受支持或不完整。" => {
            "Decrypted, but the vault contents are incomplete or unsupported."
        }
        "无法解锁：主密码不正确，或文件已损坏。" => {
            "Could not unlock: incorrect master password or damaged file."
        }
        "请输入一个 1–64 字符、不含逗号的标签名。" => {
            "Enter a tag of 1–64 characters without commas."
        }
        "主密码至少需要 12 个字符。推荐使用一组较长的随机词语。" => {
            "Use at least 12 characters for the master password. A long random passphrase is recommended."
        }
        "两次输入的主密码不一致。" => "The master passwords do not match.",
        "未设置密码" => "Missing password",
        "密码重复使用" => "Reused password",
        "密码少于 12 位" => "Shorter than 12 characters",
        "名称已存在，请选择已有保管库。" => "This vault name already exists.",
        "无法读写保管库。请检查文件权限和剩余磁盘空间。" => {
            "Cannot read or write the vault. Check file permissions and free disk space."
        }
        "密钥生成失败。" => "Key derivation failed.",
        "保管库超过 16 MiB 上限。" => "Vault exceeds the 16 MiB limit.",
        "无法识别保管库格式，文件未被更改。" => {
            "Unknown vault format. The file has not been changed."
        }
        "保管库内容不完整。" => "Vault data is incomplete.",
        "文件超过 16 MiB 上限。" => "File exceeds the 16 MiB limit.",
        "无法创建文件，目标可能已存在。" => {
            "Could not create the file. The destination may already exist."
        }
        "保管库已在另一个 Upass 窗口中打开。请先锁定或退出该窗口。" => {
            "Vault is open in another Upass window. Lock or close that window first."
        }
        "演示库没有主密码。" => "The demo vault has no master password.",
        "演示库不写入磁盘。" => "The demo vault is not saved to disk.",
        "磁盘上的保管库已变化。为避免覆盖，请锁定后重新打开。" => {
            "Vault changed on disk. Lock and reopen it to avoid overwriting changes."
        }
        "保管库已锁定。" => "Vault locked.",
        "字段过长，请缩短后保存。" => "A field is too long. Shorten it before saving.",
        "自定义字段最多 64 项，每项需有名称且值不得超过 8 KiB。" => {
            "Use up to 64 named custom fields with values no larger than 8 KiB."
        }
        "已达到 1024 个独立标签的上限。" => "Limit of 1,024 separate tags reached.",
        "保管库已达到 10,000 个条目上限。" => {
            "Vault has reached the limit of 10,000 items."
        }
        "验证码密钥过长。" => "One-time code secret is too long.",
        "验证码 URI 无效。" => "Invalid one-time code URI.",
        "仅支持基于时间的 otpauth://totp 验证码。" => {
            "Only time-based otpauth://totp codes are supported."
        }
        "验证码 URI 包含重复密钥。" => "Duplicate secret in one-time code URI.",
        "不支持此验证码算法。" => "Unsupported one-time code algorithm.",
        "仅支持 6 位或 8 位验证码。" => "Only 6- or 8-digit codes are supported.",
        "验证码周期无效。" => "Invalid one-time code period.",
        "验证码周期需在 1–300 秒之间。" => "Code period must be 1–300 seconds.",
        "请输入 Base32 密钥或 otpauth://totp 链接。" => {
            "Enter a Base32 secret or otpauth://totp URL."
        }
        "验证码密钥至少需要 80 位。" => "One-time code secret must be at least 80 bits.",
        "名称限 1–32 个字，可使用文字、数字、空格、短横线和下划线。" => {
            "Use 1–32 letters, numbers, spaces, hyphens or underscores."
        }
        "不支持符号链接保管库目录。" => "Symlinked vault folders are not supported.",
        "导出文件中包含无法读取的条目，尚未导入。" => {
            "Unreadable items in export. Nothing was imported."
        }
        "有条目缺少名称，尚未导入。请检查导出文件。" => {
            "An item has no name. Check the export. Nothing was imported."
        }
        "存在非文本字段值；为避免数据丢失，尚未导入。" => {
            "Non-text field values found. Nothing was imported to prevent data loss."
        }
        "无法读取 JSON。请选择 Enpass 导出的明文 JSON，而不是加密数据库。" => {
            "Cannot read JSON. Choose a plain JSON export from Enpass, not its encrypted database."
        }
        "缺少 items 数组，这不是支持的 Enpass JSON 导出格式。" => {
            "Missing items array. Unsupported Enpass export format."
        }
        "一次最多导入 10,000 个条目。" => "Import up to 10,000 items at a time.",
        "无法打开导出文件。" => "Could not open export file.",
        "请选择普通 JSON 文件。" => "Choose a regular JSON file.",
        "读取失败，尚未导入。" => "Read failed. Nothing was imported.",
        "导入文件超过 16 MiB 上限。" => "Import file exceeds the 16 MiB limit.",
        "电子邮箱" => "Email",
        "银行账户" => "Bank accounts",
        "身份证件" => "Identity documents",
        "软件许可" => "Software licenses",
        "无线网络" => "Wi-Fi",
        "服务器" => "Servers",
        "账户名" => "Account name",
        "持有人" => "Holder",
        "注册人" => "Registered to",
        "网络名称" => "Network name",
        "邮件地址" => "Email address",
        "账户号码" => "Account number",
        "证件号码" => "Document number",
        "许可密钥" => "License key",
        "开户银行" => "Bank",
        "发行商" => "Publisher",
        "安全类型" => "Security type",
        "主机地址" => "Host address",
        "合并" => "Merge",
        "覆盖" => "Replace",
        "另存" => "Keep both",
        "确认覆盖并导入" => "Replace and import",
        "补全空字段，合并标签与备注。冲突值存为保密字段；不同类型另存。" => {
            "Fill empty fields and combine tags and notes. Conflicting values are kept as secret fields; different types stay separate."
        }
        "用导入条目替换同名条目的全部字段和标签。建议先备份。" => {
            "Replace all fields and tags of matching items with the imported data. Back up first."
        }
        "保留原条目，导入为独立条目。" => {
            "Keep the original and add a separate item."
        }
        "无法解析标签引用，尚未导入。" => {
            "Unsupported tag or folder reference. Nothing was imported."
        }
        "保管库已变化，请重新预览导入。" => {
            "Vault changed. Preview the import again."
        }
        "AI 一键录入" => "Local AI entry",
        "粘贴登录记录" => "Paste one login record",
        "识别并填入草稿" => "Fill draft",
        "移除模型" => "Remove model",
        "获取模型并启用" => "Get model and enable",
        "选择本地模型包" => "Choose model file",
        "模型包 HTTPS 地址（留空使用默认来源）" => {
            "Model HTTPS URL (blank for default source)"
        }
        "可选：Upass 中英文字段模型 v1（38 KiB）。仅获取模型时需要来源，识别完全离线。" => {
            "Optional: Upass English/Chinese field model v1 (38 KiB). Recognition runs entirely offline."
        }
        "粘贴一条记录，使用「字段名：值」。密码原样填入，核对后再保存。" => {
            "Paste one record using label: value. Check the extracted fields before saving."
        }
        "无法启动本地工作线程。" => "Could not start the local worker.",
        "无法安装字段模型。" => "Could not install the field model.",
        "模型校验失败，请重新安装。" => {
            "Model verification failed. Please reinstall it."
        }
        "请输入模型文件的 HTTPS 地址。" => "Enter an HTTPS URL for the model file.",
        "模型下载失败；可重试或选择本地模型包。" => {
            "Download failed. Retry or choose a local model file."
        }
        "无法移除模型。" => "Could not remove the model.",
        "请先粘贴一条记录。" => "Paste one record first.",
        "正在本机识别…" => "Recognizing locally…",
        "正在获取并校验模型…" => "Getting and verifying model…",
        "未找到配套模型。请填写下载地址或选择模型包。" => {
            "Companion model not found. Enter its download URL or select the model file."
        }
        "请在空白的新条目中使用 AI 录入。" => {
            "Use local AI entry in a blank new item."
        }
        "未识别到字段。请使用「字段名：值」格式。" => {
            "No fields found. Use label: value."
        }
        "输入过长或字段过多，请分条粘贴。" => {
            "Input too long or too many fields. Paste one item at a time."
        }
        "MLX 无法运行，请检查应用安装。" => {
            "MLX could not run. Check the app installation."
        }
        "已填入草稿，请核对后保存。" => "Draft filled. Review it before saving.",
        _ => s,
    }
}
