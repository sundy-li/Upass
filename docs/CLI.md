# Upass CLI（预览）

Mac 交付目录中的 `upass` 和 `Upass.app` 必须保持在同一目录，放在只有自己能写入的位置。`./upass --help` 不访问库。`run` 只将指定字段传入一个可信程序的环境，不写 `.env`、不经 shell 拼命令、不向控制台输出值。子程序和它启动的进程能读取、打印或转发这些值；**不是日志脱敏器**。不要用 `env`、`printenv`、shell 跟踪或不可信脚本试真实凭据。

## 自动化访问权限（升级必读）

在条目编辑页展开「自动化访问权限」，对每个字段分别选择并保存。旧条目、普通新条目默认「仅个人」；原先可执行的 CLI 引用需要重新审查。新建或重命名的自定义字段需先保存，再编辑授权。桌面侧栏「自动化密钥」用于查看已配置字段的有效条目，标签不能授予权限。

| 字段策略 | 桌面批准 / 本机终端运行 | 新签发 CI 快照 | 本机受限代理 |
|---|---|---|---|
| 仅个人 | 否 | 否 | 否 |
| 本机 CLI | 是 | 否 | 否 |
| 可授权给 CI | 是 | 是 | 否 |
| 仅代理 | 否 | 否 | 是 |

`migrate --apply` 新建的项目字段是例外，初始设为本机 CLI，不允许 CI。仅登录、邮箱、服务器的账号及密码，以及这些类型和安全笔记的唯一命名自定义字段可配置。不要把恢复码等敏感信息放入允许自动化的自定义字段。内置 OTP、备注、附件、历史密码和 SSH 密钥不能授权。更改分类会清除策略。

这是新版客户端对自动化入口的限制，不是对已解锁保管库用户、旧客户端、浏览器填充或原始数据导出的隔离。策略随加密库同步，所有能编辑库的人均可更改；不要和不可信成员共享库。先更新所有客户端并完成同步。已签发的独立快照不受追溯影响，请在服务端另行撤销；已下载内容不能收回。

## 服务账户（本机服务器管理）

先更新并重启服务进程，再在同一数据库上执行：

```sh
upass server account create github-release
upass server --service-grant grant.json --account github-release --task release
upass server account list
upass server --service-list
upass server account audit github-release
```

账户用于分组管理，不发放全账户通用凭证。每份快照仍使用独立授权。旧授权及未指定 `--account` 的授权不归任何账户管理。`upass server account disable github-release --confirm` 永久停用该名称并撤销所有关联授权，不能收回已下载的副本。轮换单份授权时，先登记新授权，切换并验证后再撤销旧授权。

`account list` 显示有效授权数和最近到期时间（Unix 秒）。`account audit` 可省略名称查看全部，返回最近 100 条，数据库全局保留最近 10000 条。记录创建、登记、准许下载、撤销和停用；不记录拒绝请求，准许下载不代表客户端已收到或使用。名称与授权 ID 是本地明文元数据，不要在名称中写入秘密。

### 授权提醒与轮换交接

Web 概览在打开或刷新时显示提醒，不发送后台通知。`upass server --service-list` 中，`expiring` 表示有效期剩余不超过 72 小时；`idle_review` 表示仍有效且距最近批准下载（无记录时从登记算起）至少 7 天。审计保留有限，不能据此断定未使用。

登记新快照时，可在 `--service-grant` 和 `--account` 后附加 `--replaces OLD_GRANT_ID`。仅接受同一账户下未撤销的旧授权；服务器不比较加密内容。两份都有效时，Web 将两份均列入「轮换交接中」。请核对新授权范围，确认任务切换成功后单独撤销旧授权。此操作不会自动更新第三方密钥或 CI 配置。

### GitHub Actions OIDC（可选的附加校验）

仅适用于新登记的账户授权。`--github-repository-id`（数字 ID）和 `--github-workflow-ref`（完整 `owner/repo/.github/workflows/build.yml@refs/heads/main`）必须同时设置，并提供 `--account`。这两项留空仍是原来的独立授权模式。`--service-list` 和 Web 清单显示绑定信息。替换受保护授权时必须保持相同身份策略。

只接受 GitHub.com 的 push、精确工作流和分支、默认分支格式的 subject（`repo:owner/repo:ref:refs/heads/main`），不接受 PR、environment、自定义 subject 或通配符。请保护目标分支和工作流文件。GitHub 签发的 OIDC 断言须使用 `upass:<完整授权 ID>` 作为 audience。CLI 从 `UPASS_GITHUB_OIDC` 接受已提供的短期断言，不自动向 GitHub 申请；每次请求使用独立断言。服务端需要正确的系统时间以及到 GitHub Actions 公钥端点的 HTTPS 出站访问，公钥缓存最多 5 分钟。缺失或无效时拒绝受保护授权。不要记录请求头、断言或解密材料。

这是附加身份检查，不替代客户端解密材料，也不会自动为 GitHub runner 建立到私网服务器的连接。未在真实仓库验证前请先使用隔离的测试授权。不要用旧版本服务管理或登记受保护授权。

## 同一可执行文件启动服务

`upass server` 默认监听 `127.0.0.1:18765`，使用 `UPASS_DB` 指定的 SQLite 库，未设置时优先使用 `~/.config/upass/server.json` 中的 `database`，没有配置时使用当前目录的 `sync.db`。已有部署须指定原数据库，不能同时运行两个服务。`upass server --help` 查看管理选项。启动本身不会创建保管库槽位。外部访问需受信任的 HTTPS 反向代理。

在服务所在机器创建 `~/.config/upass/server.json`，内容示例：`{"database":"/srv/upass/data/sync.db","base_url":"https://sync.example.org"}`。只填写本机库的绝对路径和受信任的 HTTPS 源地址，不要填写令牌。也可以同时设置 `UPASS_DB` 和 `UPASS_BASE_URL`。

- `upass server pair`：选择已有快照的库与权限，扫码后输入六位码。仅一个库时自动选中。回车取消确认。生成新邀请会替换同库旧邀请。
- `upass server status`：检查默认本机端口、数据库和配置的地址，不代表外网可用。
- `upass server vaults`：列出本机名称、库 ID、版本、记录数和服务器最近收到该版本的时间。客户端仅上报非回收站记录总数（含归档），不上传条目级差异。旧版快照可在新版读写客户端手动同步后补报总数，缺失的历史时间不推测。客户端「设置 → 本机显示名」只修改该设备的显示，不改变文件路径、CLI `--vault` 使用的原名或服务器别名。
- 本机服务器名称映射：更新 Mac 应用后分别解锁已保存同步连接的库，或完成一次同步。与 `server.json` 地址匹配时，会在 `~/.config/upass/vault-names/` 保存仅本机可读的明文名称，不上传名称，不写入服务数据库。忘记连接后名称仍保留，可删除此目录清除映射。
- `upass server rename <完整ID或至少8位唯一前缀> 工作库`：设置本机别名，优先于自动名称。不会重命名桌面库。`upass server pair --vault 工作库` 可按名称选择；同名时请用完整 ID。交互选择使用 ↑↓、Enter、Esc。
- `upass server devices` / `upass server revoke`：列出独立设备授权，或选择后确认撤销。

## 本机 Web 管理

运行 `upass server web` 打开管理台，粘贴终端显示的两分钟一次性登录码。`upass server web --no-open` 只显示地址和登录码。每次登录替换旧会话，15 分钟有效，刷新页面需重新登录。浏览器只管理元数据，不需要主密码。管理员权限依赖本地数据库写权限，保护好服务账户及目录。配对时请核对库 ID、设备和权限，再输入设备显示的六位码。

`upass server` 在同一个进程中同时监听同步 API（默认 `127.0.0.1:18765`）和 Web 管理（默认 `127.0.0.1:18766`）。`web` 仅打开页面并签发登录码，不启动新服务。用 `--bind` 和 `--admin-bind` 分别指定端口，`status` 可传同名参数检查本机端口。自定义管理端口时 `web` 也要传 `--admin-bind`。两个端口都必须可用；只需同步请加 `--no-admin`。不要通过公网或 Tailscale 转发管理端口。服务进程需设置正确的 HOME 以读取本机名称与 `server.json`。配对进度每 1.5 秒更新。

Web 管理台「保管库 → 删除」需输入完整库 ID。若库版本变化或备份失败，不执行删除。操作会删除服务器槽位、历史快照、成员权限及邀请，不会清除客户端本地副本、本机别名或独立 CI 授权。数据库 `sync.db` 同级的 `sync.deleted/` 保留该库的加密快照 SQLite 归档（不包含授权信息，不自动清理，无网页恢复入口）。

## 扫码或输入同步链接

Mac 与 Android 的同步和恢复页只需一个「同步链接」。Android 可直接扫码，也可粘贴完整 URL。推荐由所有者在 Mac 生成二维码后点「复制一次性配对链接」，或使用 `upass pair` 显示的同一条短期链接。扫码和粘贴都要核对服务器、在发起端批准六位码。

首次创建服务器槽位时可用 `upass server --provision --base-url https://你的域名` 输出完整链接（不要为已有库重新创建槽位）。旧服务器的地址和令牌可在本机拼成 `https://你的域名/v1/vaults/库ID#token=原同步令牌`。这是长期凭据，请直接粘贴到 Upass，不要用浏览器打开、发到聊天或放入日志。已保存的连接不需重新输入。

先升级并重启自托管的 `upass server`，保留原数据库。Mac 上用所有者令牌完成至少一次同步。配对不能代替首次创建服务器库或首次上传。

- **桌面端**：解锁源库，选「工具 → 连接与管理设备」，选择只读或读写，用系统认证确认。这个页面也可查看成员设备、最近同步时间和单独撤销。旧成员显示为 Legacy，使用同一所有者令牌的设备不能逐台区分。
- **Mac 终端**：先锁定源库，再在交付目录运行 `./upass pair --vault 私人保管库 --role editor`，输入主密码。省略角色默认只读 `reader`；省略库名使用私人保管库。仅使用私有交互式终端，窗口建议至少 90 列，禁止录屏。回车取消。
- **直接在服务器终端**：用同一个数据库运行 `upass server --pair https://你的域名/v1/vaults/库ID --role editor`，二维码功能已内置。Docker 见 server/README.md。
- **新 Android 设备**：在欢迎页选「扫码配对或从同步服务器恢复… → 扫描配对二维码」，允许相机，核对 HTTPS 地址和权限，输入设备名并申请。将新设备显示的六位码输入发起端批准，然后在 Android 点「下载加密快照」，用原库主密码在本机恢复到未占用的库名。关闭申请页面后若已批准但未保存，请先撤销旧设备再重新配对。

二维码仅含服务器库地址、权限和五分钟的一次性邀请。每库仅最新邀请有效；六位码用于确认，不是登录密码。不会在启动时自动显示。撤销仅阻止后续服务器访问，不会清除已下载的内容。

## 项目密钥：先盘点，再迁入（Mac）

在一个自己信任的项目目录中执行（`upass` 指交付目录里的 CLI）：

```sh
upass scan .                          # 或 upass status .；只读 JSON，不开库
upass migrate .env.local --vault 开发库          # 只预览变量名，不改文件
upass migrate .env.local --vault 开发库 --apply  # 明确确认；输入库主密码
upass run --vault 开发库 --env-file .env.local -- /绝对路径/原程序
```

- `scan` / `status` 只检查指定目录顶层 `.env`、`.env.*`、`.dev.vars*`，以及 `.github/workflows` 中直写的 `${{ secrets.NAME }}`。不执行项目代码，也不推断普通配置一定是密钥。`literal` 表示文件里有字面值；`reference-unverified` 表示引用尚未解锁验证。`tracked` / `previously-tracked` 表示当前被 Git 跟踪或本地可见历史里有这个路径；不会读取历史密钥，也不能排除其他路径、远端或已删除历史中的泄露。已暴露的密钥要去签发方轮换，改写文件不能撤回旧值。
- 迁移前请先锁定目标桌面库，暂时关闭会写这个文件的编辑器或生成器。一次只处理明确选中的一个文件，按 `.env.development.local` / `.env.production.local` 分开迁；建议开发和生产使用不同库。预览列出本次要入库的**所有**字面变量（不只是密码）。确认后新建一条安全笔记，标题包含项目目录名和文件名，字段名对应变量名。写库成功并核对字段后，同目录原子替换为引用，权限 `0600`；不创建明文备份。保留引号、换行和注释，**不会清理注释里的秘密**。若出现「Vault saved, but source file not replaced」，库内条目已保存，请先核对，不要盲目重试。不要用在不受信任或有并发写入的工作区。
- 每文件迁移/运行限 1–8 个绑定；变量名以大写字母开头，只用大写字母、数字、下划线，保留 `UPASS_`。支持简单单行 `NAME=value`、引号及注释。迁移拒绝空值、重复名、插值、命令替换、反斜杠转义、多行值及符号/硬链接；复杂语法请先整理为专用的简单文件。全是引用的文件重复迁移不会新增条目。
- `run --env-file` 只接受引用，不接受混合明文，不与 `--env` 混用；沿用下文三种授权模式。开发库名须和迁入时相同。每次请求仍受原有桌面批准长度限制。仅使用自己核对过的引用文件和可信程序；要确保框架不会用磁盘上的引用覆盖注入的环境变量。**目标进程仍能读取真实值**。本功能不需要服务器，不是 Agent 代理。

## 本机 OpenAI 文本代理（Mac 预览）

与 `run` 不同，`proxy` **不把上游 API Key 放进目标程序**。在项目目录执行（替换库名、字段引用和程序路径）：

```sh
upass proxy openai --vault 开发库 --key 'upass://123/custom/OPENAI_API_KEY' -- /绝对路径/你的客户端
```

1. 用同一交付目录的 `Upass.app` 解锁目标库，在「工具 → 授权命令行请求…」核对终端校验码、项目目录、程序、库、字段和授权范围，用本机 macOS 系统认证批准。可用 Touch ID，不需要手机；系统也可能要求 Mac 登录密码。不支持 `--standalone` 或服务账户绕过此确认。
2. 客户端通过 `OPENAI_BASE_URL` 连接随机端口的 `127.0.0.1`，`OPENAI_API_KEY` 里是临时令牌。CLI 不打印令牌，只继承 `PATH`、`HOME`、`TMPDIR`、`LANG`、`TERM`。不要运行会自行读取其他真实密钥、记录令牌或覆盖 base URL 的程序。项目名和程序名是批准时的上下文，不是进程隔离：持有令牌的其他本机进程也能在其范围内调用。
3. 仅支持 `POST /v1/chat/completions`，模型 `gpt-4.1-mini`，最多 32 条纯文本 `messages`（`role`、`content`），可选 `max_completion_tokens`（1–512），不支持流式输出、工具调用、Responses API 或自定义上游。标准 OpenAI Python SDK 示例（在上述命令启动的 Python 客户端中）：

   ```python
   from openai import OpenAI
   r = OpenAI().chat.completions.create(model="gpt-4.1-mini", messages=[{"role":"user", "content":"回复 OK"}])
   print(r.choices[0].message.content)
   ```

4. 授权自批准起 **5 分钟，最多 8 次上游请求**，失败请求也占次数。不续期。工具菜单可「撤销本机 API 代理授权」；锁库、退出、切库、保管库数据变更或批准新代理也会使旧授权失效。结束客户端本身不撤销；已受理的请求可能完成，无法回收已发送的内容。403 表示本地拒绝；502 表示供应商错误、凭据/账户问题或网络失败；过期/锁库时也可能直接拒绝连接。

不部署公网服务。使用时 **Upass 会将这些文本发送至 OpenAI，并可能产生 API 费用**；只在上游 HTTPS 请求中添加真实 Key（须为相应字段的 `sk-…` Key）。不转发客户端请求头，不跟随重定向，不记录提示词、响应或密钥。代理不能防止同用户恶意软件、外部应用的日志或模型响应本身泄露数据。

## 第一次试用

建议先在桌面端新建名为「CLI测试」的测试库，保存一条虚构登录并锁库。在交付目录运行：

```sh
./upass list --vault CLI测试
```

在终端提示处输入该库主密码。返回 JSON 数组，每行数据只有 `["数字ID", "标题"]`。以下用 `123` 作示例，请换成实际 ID。不指定 `--vault` 时只访问内置的私人保管库，不猜测桌面当前库。

```sh
./upass run --standalone --vault CLI测试 --env 'DEMO=upass://123/password' -- /bin/sh -c 'test -n "$DEMO" && echo OK'
```

独立模式每次经控制终端无回显输入主密码，不读管道、不缓存登录；与桌面端互斥（若报已打开，先锁库）。支持 `username`、登录类条目的 `password`、以及 `custom/字段名`，每次最多八项。不会返回归档/回收站、旧密码、TOTP 种子、SSH 私钥或整个条目。重名自定义字段会拒绝。目标命令使用绝对路径，`--` 后都是原始参数。

## 日常：用已解锁的桌面应用批准

打开同目录的新版 Mac App，解锁「CLI测试」。在终端执行：

```sh
./upass run --vault CLI测试 --env 'DEMO=upass://123/password' -- /bin/sh -c 'test -n "$DEMO" && echo OK'
```

60 秒内选择「工具 → 授权命令行请求…」。**核对系统提示中的随机校验码与发起命令的终端一致**，同时核对程序、库和字段，然后用 macOS 系统认证批准。取消、超时、锁库、切库或条目变更都不放行；失败不自动改用主密码。一次批准只用于本次请求，不会让 CLI 以后自由读取。App 不常驻 CLI 监听端口，CLI 仅在等待请求时创建本机同用户 socket。桌面端核对内核提供的对端身份及交付时签入 App 的 CLI 代码签名哈希；不要混用不同构建的两个文件。不要把可写目录共享给不受信任的人。这不是抵御已控制本机用户的恶意软件的机制。目前没有 Windows Hello 或 Linux PolKit 桌面集成。

## CI/CD：只读、可撤销的字段授权

**前提**：使用此版本的自托管 `upass server`，部署受信任 CA 签发证书的 HTTPS 服务。旧服务没有 `/v1/service`。本次交付不包含公网托管服务。每个任务单独发放，只选必要字段。

1. 在可信 Mac 上准备私有目录。锁定源库，输入一次主密码生成两个新文件，不覆盖已有文件：

   ```sh
   umask 077
   ./upass service issue https://sync.example.org/v1/service grant.json ci.token \
     --vault CLI测试 --env 'DEMO=upass://123/password'
   ```

2. **只有 `grant.json` 给服务器管理员**：里面是授权字段的加密快照和授权 ID，不是整个库。服务端使用与运行实例相同的数据库；例如在部署目录中：

   ```sh
   docker compose exec -T sync upass server --service-grant /dev/stdin --days 7 < grant.json
   ```

   保存打印的 Grant ID。授权默认 7 天，允许 1–30 天。服务器仅校验取件凭据，不能用它解密字段。

3. 将 `ci.token` 内容存进 CI 的受保护 secret `UPASS_SERVICE_ACCOUNT_TOKEN`。**不要上传 token 文件给同步服务器、提交 Git 或粘贴到命令参数中。** 仅向受信任分支与 runner 开放该 secret。保管好 token 后安全处置临时文件。按运行平台构建 CLI（`cargo build --locked --release -p upass-cli`）；Mac 随包的 Mach-O 不能直接在 Linux runner 上运行。CI 不需要主密码、GUI 或 TTY：

   ```sh
   upass run --service --env 'DEMO=upass://123/password' -- /bin/sh -c 'test -n "$DEMO" && echo OK'
   ```

   只读获取授权字段；传给子进程的是所选值，**不会继承 `UPASS_SERVICE_ACCOUNT_TOKEN`**。URL 在 token 中；拒绝 HTTP 和重定向。过期、撤销或引用未授权字段不会启动程序。

4. 撤销后不能再从服务器取件：`docker compose exec -T sync upass server --service-revoke GRANT_ID`。已取得的秘密无法撤回；疑似泄露须轮换原始凭据。**本版是签发时的字段快照**：原库改密后，签发新授权、切换 CI secret 并撤销旧授权。它不是对保管库的实时读取权限。数据库还原后须复核撤销状态。

### 授权清单与轮换检查

新签发时，可在 `service issue` 的参数中加 `--receipt nightly.upreceipt`。它是**只留在库主 Mac** 的加密核对单，与该次签发的 Grant ID 对应，不含 CI token 或可直接使用的字段值；不要上传给服务器或 CI。不加此选项仍只生成原来的两个文件。已签发且没有核对单的授权无法事后判断签发时的值，需重签才能启用这项检查。

管理员在**新版服务端**登记时可加 `--task nightly-build`（非敏感任务名）。在同一数据库上列清单：

```sh
docker compose exec -T sync upass server --service-list
```

返回 Grant ID、任务名、注册/到期/撤销时间（Unix 秒）和 `active`、`expired`、`revoked`，不返回字段或令牌。旧库中尚存的授权也能列出，缺失的任务名和注册时间为 `null`；升级前已经删除的历史无法还原。此清单只在服务器本地可查，不新增 HTTP 管理接口。

库主锁定桌面库后，在 Mac 输入该库主密码离线核对：

```sh
./upass service check nightly.upreceipt --vault CLI测试
```

按变量名报告 `unchanged`（当前值一致）、`changed`（当前值不同）、`unavailable`（条目或字段已删除、归档等，不能再解析）。退出码 0 表示值一致，2 表示需复核，1 表示检查失败。它不会联网，不代表授权在服务器仍有效，也不能验证 CI 实际安装了哪个 token。请按 Grant ID 对照两份结果。更换库主密码后，旧核对单无法验证；用新授权替换，不要将检查失败当作值未变化。**轮换顺序：签发并登记新授权 → 更新 CI secret、验证任务 → 撤销旧授权**。新服务端保留已撤销 ID，不允许重新登记同一份包。

## 离线检查已泄露密码

准备本地解压的 Pwned Passwords SHA-1 文本库（每行 `40位十六进制哈希:出现次数`），锁定桌面库，再运行 `./upass audit --pwned /absolute/corpus.txt --vault CLI测试`。CLI 逐行读取，不向网络发送密码或哈希，只输出命中活动登录类条目的 ID 和标题。清单可能很大；空结果只表示未在这份数据里找到，并不证明密码安全。此功能不监控网站泄露事件。
