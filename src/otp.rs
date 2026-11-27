//! RFC 6238, bounded parameters. otpauth URIs are parsed locally, never opened.
use crate::model::Result;
use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use url::Url;
use zeroize::Zeroizing;
#[derive(Clone, Copy)]
enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}
pub struct Otp {
    key: Zeroizing<Vec<u8>>,
    algorithm: Algorithm,
    digits: u32,
    pub period: u64,
}
impl Otp {
    pub fn parse(input: &str) -> Result<Self> {
        let input = input.trim();
        let mut raw = Zeroizing::new(String::new());
        let mut digits = 6;
        let mut period = 30;
        let mut algorithm = Algorithm::Sha1;
        if input.len() > 8192 {
            return Err("验证码密钥过长。");
        }
        if input.contains("://") {
            let uri = Url::parse(input).map_err(|_| "验证码 URI 无效。")?;
            if uri.scheme() != "otpauth" || uri.host_str() != Some("totp") {
                return Err("仅支持基于时间的 otpauth://totp 验证码。");
            }
            for (k, v) in uri.query_pairs() {
                match k.to_ascii_lowercase().as_str() {
                    "secret" => {
                        if !raw.is_empty() {
                            return Err("验证码 URI 包含重复密钥。");
                        }
                        raw.push_str(&v);
                    }
                    "algorithm" => {
                        algorithm = match v.to_ascii_uppercase().as_str() {
                            "SHA1" => Algorithm::Sha1,
                            "SHA256" => Algorithm::Sha256,
                            "SHA512" => Algorithm::Sha512,
                            _ => return Err("不支持此验证码算法。"),
                        }
                    }
                    "digits" => {
                        digits = match v.as_ref() {
                            "6" => 6,
                            "8" => 8,
                            _ => return Err("仅支持 6 位或 8 位验证码。"),
                        }
                    }
                    "period" => {
                        period = v.parse().map_err(|_| "验证码周期无效。")?;
                        if !(1..=300).contains(&period) {
                            return Err("验证码周期需在 1–300 秒之间。");
                        }
                    }
                    _ => {}
                }
            }
        } else {
            raw.push_str(input);
        }
        raw.retain(|c| !c.is_whitespace());
        raw.make_ascii_uppercase();
        let key = Zeroizing::new(
            BASE32_NOPAD
                .decode(raw.trim_end_matches('=').as_bytes())
                .map_err(|_| "请输入 Base32 密钥或 otpauth://totp 链接。")?,
        );
        if key.len() < 10 {
            return Err("验证码密钥至少需要 80 位。");
        }
        Ok(Self {
            key,
            digits,
            period,
            algorithm,
        })
    }
    pub fn code(&self, time: u64) -> String {
        let counter = (time / self.period).to_be_bytes();
        macro_rules! truncate {
            ($algo:ty) => {{
                let mut mac =
                    Hmac::<$algo>::new_from_slice(&self.key).expect("HMAC accepts any key length");
                mac.update(&counter);
                let hash = mac.finalize().into_bytes();
                let offset = (*hash.last().unwrap() & 15) as usize;
                u32::from_be_bytes(hash[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff
            }};
        }
        let n = match self.algorithm {
            Algorithm::Sha1 => truncate!(Sha1),
            Algorithm::Sha256 => truncate!(Sha256),
            Algorithm::Sha512 => truncate!(Sha512),
        };
        format!(
            "{:0width$}",
            n % 10u32.pow(self.digits),
            width = self.digits as usize
        )
    }
}
pub fn totp(seed: &str, time: u64) -> Result<String> {
    Ok(Otp::parse(seed)?.code(time))
}
