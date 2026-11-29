use super::{Result, pack};
use crate::model::CustomField;
use mlx_rs::Array;
use regex::Regex;
use std::{path::Path, sync::LazyLock};
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Default, Zeroize, ZeroizeOnDrop)]
pub struct Draft {
    pub title: String,
    pub user: String,
    pub pass: String,
    pub site: String,
    pub otp: String,
    pub notes: String,
    pub custom: Vec<CustomField>,
}
const D: usize = 1024;
const BAD: &str = "未识别到字段。请使用「字段名：值」格式。";
const LIMIT: &str = "输入过长或字段过多，请分条粘贴。";
const GPU: &str = "MLX 无法运行，请检查应用安装。";
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    // Require an unambiguous inline delimiter. A single space followed by `x:y`
    // inside a password is data, not a new field. Support labels like `User Name`.
    Regex::new(r"(?:^[\t ]*([\p{L}\p{N}_-]{1,40}(?: [\p{L}\p{N}_-]{1,40}){0,3})|(?: {2,}|\t+)([\p{L}\p{N}_-]{1,40}))[\t ]*[:：]").unwrap()
});

// The classifier sees field names, never field values. Its only output is a class.
fn features(word: &str) -> Vec<f32> {
    let chars: Vec<char> = format!("^{}$", word.to_lowercase().replace([' ', '-', '_'], ""))
        .chars()
        .collect();
    let mut v = vec![0.; D];
    for n in 1..=3 {
        for w in chars.windows(n) {
            let mut h = 2166136261u32;
            for c in w {
                for &b in c.encode_utf8(&mut [0; 4]).as_bytes() {
                    h = (h ^ b as u32).wrapping_mul(16777619);
                }
            }
            v[h as usize % D] += n as f32;
        }
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    for x in &mut v {
        *x /= norm;
    }
    v
}
fn classes(pack: &[u8], labels: &[&str]) -> Result<Vec<Option<u8>>> {
    // Called only with the pinned, verified v1 pack (little-endian header + classes + u8 centroids).
    let n = u32::from_le_bytes(pack[12..16].try_into().unwrap()) as usize;
    let ids = &pack[16..16 + n];
    let centers: Vec<_> = pack[16 + n..].iter().map(|x| *x as f32 / 255.).collect();
    let matrix: Vec<_> = labels.iter().flat_map(|s| features(s)).collect();
    let x = Array::from_slice(&matrix, &[labels.len() as i32, D as i32]);
    let w = Array::from_slice(&centers, &[n as i32, D as i32]);
    let scores = x.matmul(w.t()).map_err(|_| GPU)?;
    scores.eval().map_err(|_| GPU)?;
    Ok(scores
        .try_as_slice::<f32>()
        .map_err(|_| GPU)?
        .chunks_exact(n)
        .map(|row| {
            let mut best = [0f32; 6];
            for (&id, &score) in ids.iter().zip(row) {
                best[id as usize] = best[id as usize].max(score);
            }
            let mut order = [0usize, 1, 2, 3, 4, 5];
            order.sort_by(|i, j| best[*j].total_cmp(&best[*i]));
            (best[order[0]] >= 0.55 && best[order[0]] - best[order[1]] >= 0.1)
                .then_some(order[0] as u8)
        })
        .collect())
}
type Segments<'a> = (Option<&'a str>, Vec<(&'a str, &'a str)>);
fn separate(text: &str) -> Result<Segments<'_>> {
    if text.len() > 16384 {
        return Err(LIMIT);
    }
    let mut fields = Vec::new();
    let mut heading = None;
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let markers: Vec<_> = MARK
            .captures_iter(line)
            .filter(|m| !line[m.get(0).unwrap().end()..].starts_with("//"))
            .collect();
        let Some(first) = markers.first() else {
            if heading.is_none() && fields.is_empty() {
                heading = Some(line.trim().trim_end_matches([':', '：']));
            } else {
                fields.push(("未分类", line));
            }
            continue;
        };
        let prefix = line[..first.get(0).unwrap().start()].trim();
        for (i, m) in markers.iter().enumerate() {
            let label = m.get(1).or_else(|| m.get(2)).unwrap();
            let word = label.as_str();
            let end = markers
                .get(i + 1)
                .map_or(line.len(), |m| m.get(0).unwrap().start());
            let raw = &line[m.get(0).unwrap().end()..end];
            // One optional formatting space after the colon. Preserve any others.
            let value = raw.strip_prefix(' ').unwrap_or(raw);
            if i == 0 && heading.is_none() && fields.is_empty() && value.is_empty() {
                heading = Some(line[..label.end()].trim());
                continue;
            }
            if i == 0 && !prefix.is_empty() {
                if heading.is_none() && fields.is_empty() {
                    heading = Some(prefix);
                } else {
                    fields.push(("未分类", prefix));
                }
            }
            fields.push((word, value));
        }
        if fields.len() > 64 {
            return Err(LIMIT);
        }
    }
    if fields.is_empty() || fields.iter().all(|(k, _)| *k == "未分类") {
        return Err(BAD);
    }
    if fields.len() > 64
        || fields.iter().any(|(_, v)| v.len() > 8192)
        || heading.is_some_and(|v| v.len() > 8192)
    {
        return Err(LIMIT);
    }
    Ok((heading, fields))
}
pub fn analyze(path: &Path, text: &str) -> Result<Draft> {
    let (heading, fields) = separate(text)?;
    let data = pack::load(path)?;
    if let Some(resources) = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.parent()?
                .parent()
                .map(|p| p.join("Resources/mlx.metallib"))
        })
        .filter(|p| p.is_file())
    {
        mlx_rs::metal::set_metallib_path(resources.to_str().ok_or(GPU)?).map_err(|_| GPU)?;
    }
    let predictions = classes(&data, &fields.iter().map(|(k, _)| *k).collect::<Vec<_>>())?;
    let mut d = Draft::default();
    if let Some(title) = heading {
        d.title.push_str(title);
    }
    for ((label, value), typ) in fields.into_iter().zip(predictions) {
        let slot = match typ {
            Some(0) => Some(&mut d.title),
            Some(1) => Some(&mut d.user),
            Some(2) => Some(&mut d.pass),
            Some(3) => Some(&mut d.site),
            Some(4) => Some(&mut d.otp),
            Some(5) => Some(&mut d.notes),
            _ => None,
        };
        if let Some(slot) = slot.filter(|s| s.is_empty()) {
            *slot = value.to_owned();
        } else {
            d.custom.push(CustomField {
                name: label.to_owned(),
                value: value.to_owned(),
            });
        }
    }
    Ok(d)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_mlx_draft() {
        let path = Path::new("models").join(pack::FILE);
        let d=analyze(&path,"google gmail:  用户：demo@example.test   密码：{{p:A@ss!}}\nwebsite: https://example.test/a:b\n备用码: 0009\npassword: second").unwrap();
        assert_eq!(d.title, "google gmail");
        assert_eq!(d.user, "demo@example.test");
        assert_eq!(d.pass, "{{p:A@ss!}}");
        assert_eq!(d.site, "https://example.test/a:b");
        assert_eq!(d.custom.len(), 2);
        assert_eq!(d.custom[0].value, "0009");
        assert_eq!(d.custom[1].value, "second");
    }
    #[test]
    fn preserve_literal_values() {
        let value = "  something xyz:12!  ";
        let input =
            format!("User Name: demo\r\n密码: {value}\r\n\tWebsite: https://example.test:8443/");
        let (_, f) = separate(&input).unwrap();
        assert_eq!(
            f,
            [
                ("User Name", "demo"),
                ("密码", value),
                ("Website", "https://example.test:8443/")
            ]
        );
    }
    #[test]
    fn no_fields_or_overflow() {
        assert!(separate("unstructured").is_err());
        assert!(separate(&"user:x\n".repeat(65)).is_err());
    }
}
