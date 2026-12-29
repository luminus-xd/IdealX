use std::env;

use tracing::warn;
use url::Url;

/// 作成ページの公開オリジン。専用の値がなければ、ほかのHTTP機能と同じものを使う。
/// `None` なら作成ページは使わず、`/chousei` はDiscordの入力フォームを開く。
pub fn public_base_url_from_env() -> Option<String> {
    let (name, value) = [
        "CHOSEI_PUBLIC_BASE_URL",
        "ARTIFACT_PUBLIC_BASE_URL",
        "OVERLAY_PUBLIC_BASE_URL",
    ]
    .into_iter()
    .find_map(|name| {
        let value = env::var(name).ok()?;
        (!value.trim().is_empty()).then_some((name, value))
    })?;

    let origin = https_origin(&value);
    if origin.is_none() {
        warn!("{name} must be an HTTPS origin; /chousei falls back to the Discord form");
    }
    origin
}

fn https_origin(value: &str) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    let is_origin = url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none();
    is_origin.then(|| url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_origins_are_accepted() {
        assert_eq!(
            https_origin(" https://bot.example.com/ ").as_deref(),
            Some("https://bot.example.com")
        );
        for value in [
            "http://bot.example.com",
            "https://bot.example.com/path",
            "https://user@bot.example.com",
            "bot.example.com",
        ] {
            assert_eq!(https_origin(value), None, "{value}");
        }
    }
}
