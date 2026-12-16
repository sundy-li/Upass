pub use crate::otp::totp;
use chrono::Utc;
use rand::{Rng, rngs::OsRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Login,
    Card,
    Note,
    Email,
    Bank,
    Identity,
    License,
    Wireless,
    Server,
    SshKey,
}
impl Kind {
    /// Types offered in navigation and creation. Older kinds remain readable and editable.
    pub const OFFERED: [Self; 7] = [
        Self::Login,
        Self::Card,
        Self::Note,
        Self::Email,
        Self::Identity,
        Self::Server,
        Self::SshKey,
    ];
    pub fn credentials(self) -> bool {
        matches!(self, Self::Login | Self::Email | Self::Server)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Login => "登录项目",
            Self::Card => "银行卡",
            Self::Note => "安全笔记",
            Self::Email => "电子邮箱",
            Self::Bank => "银行账户",
            Self::Identity => "身份证件",
            Self::License => "软件许可",
            Self::Wireless => "无线网络",
            Self::Server => "服务器",
            Self::SshKey => "SSH 密钥",
        }
    }
    pub fn account(self) -> &'static str {
        match self {
            Self::Card => "持卡人",
            Self::Bank => "账户名",
            Self::Identity => "持有人",
            Self::License => "注册人",
            Self::Wireless => "网络名称",
            Self::Email => "邮件地址",
            _ => "用户名",
        }
    }
    pub fn secret(self) -> &'static str {
        match self {
            Self::Card => "卡号",
            Self::Bank => "账户号码",
            Self::Identity => "证件号码",
            Self::License => "许可密钥",
            _ => "密码",
        }
    }
    pub fn extra(self) -> &'static str {
        match self {
            Self::Card | Self::Identity => "有效期",
            Self::Bank => "开户银行",
            Self::License => "发行商",
            Self::Wireless => "安全类型",
            Self::Server => "主机地址",
            _ => "网站",
        }
    }
}
#[derive(Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct CustomField {
    pub name: String,
    pub value: String,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    #[default]
    Private,
    Local,
    Shareable,
    ProxyOnly,
}
impl Access {
    pub fn label(self) -> &'static str {
        match self {
            Self::Private => "仅个人",
            Self::Local => "本机 CLI",
            Self::Shareable => "可授权给 CI",
            Self::ProxyOnly => "仅代理",
        }
    }
    #[cfg(target_os = "macos")]
    pub fn permits(self, requested: Self) -> bool {
        self != Self::Private
            && (self == requested || (self == Self::Shareable && requested == Self::Local))
    }
}
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Entry {
    pub id: u64,
    #[zeroize(skip)]
    pub kind: Kind,
    pub title: String,
    pub account: String,
    pub secret: String,
    pub extra: String,
    pub otp: String,
    pub tags: String,
    pub notes: String,
    #[serde(default)]
    pub custom: Vec<CustomField>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[zeroize(skip)]
    pub automation: std::collections::BTreeMap<String, Access>,
    pub favorite: bool,
    pub trashed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    pub updated: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<OldPassword>,
    #[serde(default)]
    pub password_changed: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_key: Option<AgentKey>,
}
/// Even inside an unlocked Records snapshot the SSH seed stays encrypted.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct AgentKey {
    pub public: [u8; 32],
    pub nonce: [u8; 12],
    pub sealed: Vec<u8>,
}
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct OldPassword {
    pub value: String,
    pub replaced: i64,
}
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Attachment {
    pub name: String,
    pub encoded: String,
}
// Track matched query prefixes rather than expanding all combinations of
// pronunciations. Restart at each character so 中国建设银行 also matches jsyh.
fn pinyin_matches(text: &str, query: &str, initials: bool) -> bool {
    use pinyin::ToPinyinMulti;
    let mut active = Vec::<usize>::new();
    let mut next = Vec::new();
    for c in text.chars() {
        let readings = c.to_pinyin_multi();
        active.push(0);
        for offset in active.drain(..) {
            let rest = &query[offset..];
            if let Some(readings) = readings {
                for sound in readings {
                    let part = if initials {
                        sound.first_letter()
                    } else {
                        sound.plain()
                    };
                    if part.starts_with(rest) {
                        return true;
                    }
                    if rest.starts_with(part) {
                        next.push(offset + part.len());
                    }
                }
            } else if rest.starts_with(c) {
                let end = offset + c.len_utf8();
                if end == query.len() {
                    return true;
                }
                next.push(end);
            }
        }
        next.sort_unstable();
        next.dedup();
        std::mem::swap(&mut active, &mut next);
    }
    false
}
impl Entry {
    pub fn subtitle(&self) -> String {
        if self.kind.credentials() {
            if !self.account.trim().is_empty() {
                return self.account.clone();
            }
            if let Some(host) = website(&self.extra)
                .and_then(|u| url::Url::parse(&u).ok())
                .and_then(|u| u.host_str().map(str::to_owned))
            {
                return host;
            }
        }
        crate::i18n::tr(self.kind.label()).to_owned()
    }
    pub fn blank(kind: Kind) -> Self {
        let mut e = Self::default();
        e.id = OsRng.r#gen();
        e.kind = kind;
        e
    }
    pub fn active(&self) -> bool {
        !self.trashed && !self.archived
    }
    pub fn automation_access(&self, field: &str) -> Access {
        if !self.active()
            || !matches!(
                self.kind,
                Kind::Login | Kind::Server | Kind::Email | Kind::Note
            )
        {
            return Access::Private;
        }
        if let Some(label) = field.strip_prefix("custom/") {
            if label.trim().is_empty()
                || self.custom.iter().filter(|f| f.name == label).count() != 1
            {
                return Access::Private;
            }
        } else if !self.kind.credentials() || !matches!(field, "username" | "password") {
            return Access::Private;
        }
        self.automation.get(field).copied().unwrap_or_default()
    }
    pub fn recategorize(&mut self, to: Kind) {
        if self.kind != to {
            self.automation.clear();
        }
        let from = self.kind;
        for (old, new, value) in [
            (from.account(), to.account(), &mut self.account),
            (from.secret(), to.secret(), &mut self.secret),
            (from.extra(), to.extra(), &mut self.extra),
        ] {
            if !value.is_empty() && (old != new || to == Kind::Note) {
                self.custom.push(CustomField {
                    name: old.to_owned(),
                    value: std::mem::take(value),
                });
            }
        }
        self.kind = to;
    }
    pub fn matches(&self, q: &str) -> bool {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let roman = q.bytes().any(|b| b.is_ascii_alphabetic());
        [&self.title, &self.account, &self.extra, &self.tags]
            .iter()
            .any(|v| {
                let text = v.to_lowercase();
                text.contains(&q)
                    || (roman
                        && !text.is_ascii()
                        && (pinyin_matches(&text, &q, true) || pinyin_matches(&text, &q, false)))
            })
    }
    pub fn validate(&self) -> Result<()> {
        if self.title.trim().is_empty() {
            return Err("请为条目填写名称。");
        }
        if [
            &self.title,
            &self.account,
            &self.extra,
            &self.tags,
            &self.secret,
            &self.otp,
        ]
        .iter()
        .any(|x| x.len() > 8192)
            || self.notes.len() > 131072
        {
            return Err("字段过长，请缩短后保存。");
        }
        if self.custom.len() > 64
            || self
                .custom
                .iter()
                .any(|f| f.name.trim().is_empty() || f.name.len() > 256 || f.value.len() > 8192)
        {
            return Err("自定义字段最多 64 项，每项需有名称且值不得超过 8 KiB。");
        }
        if self.history.len() > 5 || self.history.iter().any(|p| p.value.len() > 8192) {
            return Err("密码历史无效。");
        }
        if self.attachments.len() > 4
            || self.attachments.iter().any(|a| {
                !crate::transfer::safe_name(&a.name)
                    || a.encoded.len() > 1_398_104
                    || data_encoding::BASE64
                        .decode(a.encoded.as_bytes())
                        .map_or(true, |b| b.len() > 1_048_576)
            })
        {
            return Err("附件无效（每项最多 4 个，每个 1 MiB）。");
        }
        if !self.otp.is_empty() {
            totp(&self.otp, 0)?;
        }
        Ok(())
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Records {
    pub entries: Vec<Entry>,
    /// Explicitly created labels stay selectable even with no matching entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}
pub fn tag_names(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', '，'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
pub fn join_tags(text: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    tag_names(text)
        .filter(|t| seen.insert(t.to_lowercase()))
        .collect::<Vec<_>>()
        .join(", ")
}
impl Records {
    pub fn tag_counts(&self) -> Vec<(String, usize)> {
        let mut counts = std::collections::BTreeMap::new();
        for name in &self.labels {
            counts.insert(name.to_lowercase(), (name.clone(), 0));
        }
        for e in self.entries.iter().filter(|e| e.active()) {
            let mut seen = std::collections::HashSet::new();
            for t in tag_names(&e.tags) {
                let key = t.to_lowercase();
                if seen.insert(key.clone()) {
                    counts.entry(key).or_insert_with(|| (t.to_owned(), 0)).1 += 1;
                }
            }
        }
        counts.into_values().collect()
    }
    pub fn create_tag(&mut self, raw: &str) -> Result<()> {
        let name = raw.trim();
        if name.is_empty()
            || name.chars().count() > 64
            || name.contains([',', '，'])
            || name.chars().any(char::is_control)
        {
            return Err("请输入一个 1–64 字符、不含逗号的标签名。");
        }
        if self
            .tag_counts()
            .iter()
            .any(|(t, _)| t.to_lowercase() == name.to_lowercase())
        {
            return Err("这个标签已经存在。");
        }
        if self.labels.len() >= 1024 {
            return Err("已达到 1024 个独立标签的上限。");
        }
        self.labels.push(name.to_owned());
        Ok(())
    }
    pub fn change_tag(&mut self, from: &str, to: Option<&str>, merge: bool) -> Result<()> {
        let key = from.to_lowercase();
        let to = to.map(str::trim);
        if let Some(name) = to {
            let mut check = Records::default();
            check.create_tag(name)?;
            let exists = self
                .tag_counts()
                .iter()
                .any(|(s, _)| s.to_lowercase() == name.to_lowercase());
            if merge && (!exists || name.to_lowercase() == key) {
                return Err("请选择已有的其他标签。");
            }
            if !merge && exists && name.to_lowercase() != key {
                return Err("这个标签已经存在。");
            }
        }
        self.labels.retain(|x| x.to_lowercase() != key);
        if let Some(t) = to
            && !self
                .labels
                .iter()
                .any(|x| x.to_lowercase() == t.to_lowercase())
        {
            if self.labels.len() >= 1024 {
                return Err("已达到 1024 个独立标签的上限。");
            }
            self.labels.push(t.to_owned());
        }
        for e in &mut self.entries {
            if tag_names(&e.tags).any(|t| t.to_lowercase() == key) {
                e.tags = join_tags(
                    &tag_names(&e.tags)
                        .filter_map(|s| if s.to_lowercase() == key { to } else { Some(s) })
                        .collect::<Vec<_>>()
                        .join(","),
                );
                e.validate()?;
            }
        }
        Ok(())
    }
    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }
    pub fn put(&mut self, mut e: Entry) -> Result<()> {
        e.title = e.title.trim().to_string();
        let now = Utc::now().timestamp();
        if let Some(old) = self.get(e.id) {
            e.history = old.history.clone();
            e.password_changed = old.password_changed;
            if e.kind.credentials() && old.kind.credentials() && old.secret != e.secret {
                if !old.secret.is_empty() {
                    e.history.insert(
                        0,
                        OldPassword {
                            value: old.secret.clone(),
                            replaced: now,
                        },
                    );
                    e.history.truncate(5);
                }
                e.password_changed = now;
            }
        } else if e.kind.credentials() && !e.secret.is_empty() && e.password_changed == 0 {
            e.password_changed = now;
        }
        e.validate()?;
        e.updated = now;
        if let Some(old) = self.entries.iter_mut().find(|p| p.id == e.id) {
            *old = e;
        } else {
            if self.entries.len() >= 10_000 {
                return Err("保管库已达到 10,000 个条目上限。");
            }
            self.entries.push(e);
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn risk_ids(&self) -> std::collections::HashSet<u64> {
        self.filtered_risks(0)
    }
    pub fn filtered_risks(&self, filter: u8) -> std::collections::HashSet<u64> {
        let mut counts = std::collections::HashMap::<&str, usize>::new();
        let logins = || {
            self.entries
                .iter()
                .filter(|e| e.kind.credentials() && e.active())
        };
        for e in logins() {
            *counts.entry(e.secret.as_str()).or_default() += 1;
        }
        logins()
            .filter(|e| {
                let missing = e.secret.is_empty();
                let short = !missing && e.secret.chars().count() < 12;
                let reused = !missing && counts[e.secret.as_str()] > 1;
                match filter {
                    1 => reused,
                    2 => short,
                    3 => missing,
                    _ => missing || short || reused,
                }
            })
            .map(|e| e.id)
            .collect()
    }
    pub fn risk(&self, e: &Entry) -> Option<&'static str> {
        if !e.kind.credentials() || !e.active() {
            return None;
        }
        if e.secret.is_empty() {
            return Some("未设置密码");
        }
        if self
            .entries
            .iter()
            .any(|o| o.id != e.id && o.active() && o.kind.credentials() && o.secret == e.secret)
        {
            Some("密码重复使用")
        } else if e.secret.chars().count() < 12 {
            Some("密码少于 12 位")
        } else {
            None
        }
    }
    #[cfg(test)]
    pub fn demo() -> Self {
        Self::demo_localized(false)
    }
    pub fn demo_localized(english: bool) -> Self {
        // Choose sample text only when creating a disposable demo, never translate stored data.
        let sample = |zh, en| if english { en } else { zh };
        let mut s = Self::default();
        for (kind, title, user, secret, extra, tag, note, fav) in [
            (
                Kind::Login,
                sample("Arc 工作空间", "Arc workspace"),
                "studio@example.test",
                "demo-only-short",
                "arc.example.test",
                sample("工作, 设计", "Work, Design"),
                sample(
                    "设计小组的共享工作空间。此条目只用于演示。",
                    "Shared workspace for the design team. Demo item only.",
                ),
                true,
            ),
            (
                Kind::Login,
                sample("Git 仓库", "Git repository"),
                "lin@example.test",
                "Sample-only-a3D!v9Fg",
                "git.example.test",
                sample("开发", "Development"),
                "",
                true,
            ),
            (
                Kind::Note,
                sample("工作室 Wi-Fi", "Studio Wi-Fi"),
                "",
                "",
                "",
                sample("工作", "Work"),
                sample(
                    "访客网络：Studio Guest\n演示口令：demo-studio-guest",
                    "Guest network: Studio Guest\nDemo passphrase: demo-only",
                ),
                false,
            ),
            (
                Kind::Card,
                sample("旅行备用卡", "Travel card"),
                "LIN",
                "0000 0000 0000 0000",
                "12/30",
                sample("旅行", "Travel"),
                sample(
                    "虚拟示例，不可支付。",
                    "Fictional card; not valid for payment.",
                ),
                false,
            ),
            (
                Kind::Login,
                sample("邮箱", "Mailbox"),
                "lin@example.test",
                "demo-mail",
                "mail.example.test",
                sample("个人", "Personal"),
                "",
                false,
            ),
        ] {
            let mut e = Entry::blank(kind);
            e.title = title.into();
            e.account = user.into();
            e.secret = secret.into();
            e.extra = extra.into();
            e.tags = tag.into();
            e.notes = note.into();
            e.favorite = fav;
            if title.starts_with("Arc") {
                e.otp = "JBSWY3DPEHPK3PXP".into();
            }
            s.put(e).unwrap();
        }
        s
    }
}
/// Only an explicit user action can open a website; never pass arbitrary schemes to macOS.
pub fn website(value: &str) -> Option<String> {
    let s = value.trim();
    if s.is_empty() || s.chars().any(|c| c.is_control() || c.is_whitespace()) || s.contains('\\') {
        return None;
    }
    let url = if s.contains("://") {
        url::Url::parse(s).ok()?
    } else {
        if s.contains(':') || s.starts_with('/') || !s.contains('.') {
            return None;
        }
        url::Url::parse(&format!("https://{s}")).ok()?
    };
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}
pub fn generate(len: usize, symbols: bool) -> String {
    let groups: &[&[u8]] = if symbols {
        &[
            b"ABCDEFGHJKLMNPQRSTUVWXYZ",
            b"abcdefghijkmnopqrstuvwxyz",
            b"23456789",
            b"!#$%&()*+-=?@^",
        ]
    } else {
        &[
            b"ABCDEFGHJKLMNPQRSTUVWXYZ",
            b"abcdefghijkmnopqrstuvwxyz",
            b"23456789",
        ]
    };
    let pool = groups.concat();
    let mut rng = OsRng;
    let mut out: Vec<u8> = groups
        .iter()
        .map(|g| *g.choose(&mut rng).unwrap())
        .collect();
    while out.len() < len.clamp(12, 64) {
        out.push(*pool.choose(&mut rng).unwrap());
    }
    out.shuffle(&mut rng);
    String::from_utf8(out).unwrap()
}
