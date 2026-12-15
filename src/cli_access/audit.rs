//! Offline membership check against a local Pwned Passwords SHA-1:COUNT corpus.
//! SHA-1 here is only a public dataset index, never a password storage format.
use super::*;
use sha1::{Digest, Sha1};
use std::io::{BufRead, BufReader};
use zeroize::Zeroize;

pub fn audit(name: Option<&str>, path: &str) -> Result<Vec<(String, String)>> {
    let file = fs::File::open(path).map_err(|_| "Cannot open password hash corpus.")?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("Expected a regular corpus file.");
    }
    let mut wanted = BTreeMap::<[u8; 20], Vec<(String, String)>>::new();
    {
        let s = open(name)?;
        for e in s
            .data
            .entries
            .iter()
            .filter(|e| e.active() && e.kind.credentials() && !e.secret.is_empty())
        {
            wanted
                .entry(Sha1::digest(e.secret.as_bytes()).into())
                .or_default()
                .push((e.id.to_string(), e.title.clone()));
        }
    } // Drop the decrypted vault and its lock before scanning the corpus.
    scan(BufReader::new(file), wanted)
}
fn scan(
    mut reader: impl BufRead,
    mut wanted: BTreeMap<[u8; 20], Vec<(String, String)>>,
) -> Result<Vec<(String, String)>> {
    let bad = "Invalid corpus. Expected one SHA1:positive-count record per line.";
    let mut line = Vec::with_capacity(70);
    let mut hits = Vec::new();
    let mut seen = false;
    loop {
        line.clear();
        let n = reader
            .by_ref()
            .take(70)
            .read_until(b'\n', &mut line)
            .map_err(|_| bad)?;
        if n == 0 {
            break;
        }
        if n == 70 {
            return Err(bad);
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.get(40) != Some(&b':')
            || line.len() < 42
            || !line[41..].iter().all(u8::is_ascii_digit)
            || !line[41..].iter().any(|v| *v != b'0')
        {
            return Err(bad);
        }
        let mut hash = [0u8; 20];
        data_encoding::HEXUPPER_PERMISSIVE
            .decode_mut(&line[..40], &mut hash)
            .map_err(|_| bad)?;
        seen = true;
        if let Some(mut rows) = wanted.remove(&hash) {
            hits.append(&mut rows);
        }
        hash.zeroize();
    }
    if !seen {
        return Err(bad);
    }
    for (mut hash, _) in wanted {
        hash.zeroize()
    }
    Ok(hits)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_corpus() {
        let key = [0xAB; 20];
        let corpus = format!("{}:3\r\n", "ab".repeat(20));
        let index = BTreeMap::from([(key, vec![("1".into(), "test".into())])]);
        assert_eq!(scan(corpus.as_bytes(), index).unwrap().len(), 1);
        assert!(scan(&b"invalid\n"[..], BTreeMap::new()).is_err());
    }
}
