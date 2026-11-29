# 官网维护与发布

线上地址：https://upass-vault.pages.dev/ 。网站只介绍产品，不提供在线保管库、在线 AI 或登录入口；没有第三方字体、分析脚本或需要填写密码的表单。

## 修改与预览

英文默认页是 `site/index.html`，中文页是 `site/zh.html`，两者共用 `site/style.css`。截图使用仓库 `docs/` 中的演示库素材，不要截取个人库、系统通知、密钥或真实账号。将图片压为 WebP 后放到 `site/media/`，填写实际宽高和替代文本。移动端也应能查看整张截图。

```sh
just site-check
just site
```

## Cloudflare Pages

项目为 `upass-vault`（Direct Upload），生产分支为 `main`。`.github/workflows/pages.yml` 在每次推送 `main` 或手动运行时校验站点，然后用 `tools/pages/package-lock.json` 锁定的 Wrangler 上传 **`site/`**。不上传项目根目录、应用数据、`.git`、`dist` 或开发环境文件。PR 不执行生产部署。

部署凭据由 GitHub Environment **pages-production** 管理，仅允许 `main`：

- Secret `CLOUDFLARE_API_TOKEN`：使用仅限目标账户的 **Cloudflare Pages: Edit** API Token；请勿使用 Global API Key、浏览器会话或 OAuth refresh token。
- Variable `CLOUDFLARE_ACCOUNT_ID`：目标账户 ID，不是用户邮箱。

轮换时在 Cloudflare 创建新的最小权限 token，更新 Environment Secret，在 Actions 中手动运行 **Publish product website**。检查部署记录、线上首页、下载链接，然后撤销旧 token。出错时先查看该工作流日志及 Pages 部署记录；回滚网页可 revert 对应提交并推送 `main`，不会改动发行包。

## 版本与下载

GitHub Releases 存放带版本的 macOS ZIP、SHA-256 与可选的 `field-label-v1.upmodel`。官网按钮链接到 Releases 列表（包含预发行版），不引用开发者机器上的 `dist/`。更新 main 上的版本后使用 `just release 版本号` 发起四端校验，成功后由 Actions 发布附件、校验和及标签。源码仓库变量 `UPASS_FIELD_MODEL_URL` 指向可选模型的 HTTPS 附件；不使用 AI 的用户无需下载。未公证、未经独立审计等边界应与发行说明保持一致。
