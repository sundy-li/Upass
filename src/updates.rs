//! Read public release metadata only on explicit request. Never install a download.
use crate::{preferences::english, ui::*};
use nsh_core::prelude::*;
use serde_json::Value;

const RELEASES: &str = "https://github.com/sundy-li/Upass/releases";
fn latest(rows: &[Value], preview: bool) -> Option<&str> {
    rows.iter()
        .filter(|r| r["draft"] == false && r["prerelease"] == preview)
        .filter_map(|r| r["tag_name"].as_str())
        .filter_map(|tag| {
            let raw = tag.strip_prefix('v')?;
            let (base, n) = match raw.split_once("-preview.") {
                Some((base, n)) if preview => (base, n.parse::<u32>().ok()?),
                _ => (raw, 1),
            };
            let mut nums = base.split('.');
            let key = [
                nums.next()?.parse::<u32>().ok()?,
                nums.next()?.parse().ok()?,
                nums.next()?.parse().ok()?,
                n,
            ];
            nums.next().is_none().then_some((key, tag))
        })
        .max()
        .map(|(_, tag)| tag)
}
fn fetch() -> Option<Vec<Value>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .build()
        .into();
    let mut response = agent
        .get("https://api.github.com/repos/sundy-li/Upass/releases?per_page=50")
        .header("User-Agent", "Upass-update-check")
        .call()
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(2_000_000)
        .read_to_vec()
        .ok()?;
    serde_json::from_slice(&body).ok()
}
pub fn panel() -> View {
    let en = english();
    let result = signal(
        if en {
            "Checking GitHub…"
        } else {
            "正在查询 GitHub…"
        }
        .to_owned(),
    );
    spawn(async move {
        let text = match blocking(fetch).await {
            Ok(Some(data)) => {
                let empty = if en { "Not listed" } else { "暂无" };
                let stable = latest(&data, false).unwrap_or(empty);
                let preview = latest(&data, true).unwrap_or(empty);
                if en {
                    format!("Stable: {stable} · Preview: {preview}")
                } else {
                    format!("稳定版：{stable} · 预览版：{preview}")
                }
            }
            _ => if en {
                "Could not check. Open Releases to retry."
            } else {
                "查询失败，请打开发布页核对。"
            }
            .to_owned(),
        };
        result.try_set(text);
    });
    view()
        .gap_3()
        .child(label(
            format!("Upass {} · Preview 2 (36)", env!("CARGO_PKG_VERSION")),
            16.,
            INK,
        ))
        .child(label(move || result.get(), 14., MUTED))
        .child(action("打开发布页", true, || {
            let task = open_url(RELEASES.to_owned());
            spawn(async move {
                let _ = task.await;
            });
        }))
}
#[test]
fn separates_channels_and_sorts_versions() {
    let rows = serde_json::json!([{ "tag_name":"v0.5.0-preview.2","prerelease":true,"draft":false },{"tag_name":"v0.5.0","prerelease":true,"draft":false},{"tag_name":"v0.10.0","prerelease":false,"draft":false},{"tag_name":"v0.9.0","prerelease":false,"draft":false},{"tag_name":"v1.0.0","prerelease":false,"draft":true}]);
    let rows = rows.as_array().unwrap();
    assert_eq!(latest(rows, true), Some("v0.5.0-preview.2"));
    assert_eq!(latest(rows, false), Some("v0.10.0"));
}
