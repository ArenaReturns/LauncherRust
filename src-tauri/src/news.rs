use crate::http;
use anyhow::{Result, ensure};
use reqwest::redirect::Policy;
use std::time::Duration;

const STRAPI: &str = "https://strapi.arenareturns.com/api/articles?sort[0]=publishedAt:desc&pagination[limit]=3&populate=cover";
// Shared with the public website and the original launcher. Only use a public
// token here: anyone with the executable can recover it.
const PUBLIC_ARTICLES_TOKEN: &str = "76eddb3f5a761672248072c8f9766181b0fe99c22a09def192e8ba6fa17ae7e030790812e7bccd43b3498ca3ab454096a685530a304fadc1ef211c5578ab31d4c26e3c5231721742f444776652bf263a4f13c405fb4972865f7fb7dda4d5341ba039bec6f67f6385edec2d03641753c91965f2b62e063faa60d43d01dc527b0b";

pub fn fetch() -> Result<serde_json::Value> {
    let client = http::client()
        .timeout(Duration::from_secs(10))
        .redirect(Policy::none())
        .build()?;
    let override_token = std::env::var("ARENA_STRAPI_TOKEN").ok();
    let token = override_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(PUBLIC_ARTICLES_TOKEN);
    let request = client
        .get(STRAPI)
        .bearer_auth(token)
        .header("Content-Type", "application/json");
    let mut payload: serde_json::Value = http::json(request, 512 * 1024)?;
    ensure!(payload["data"].is_array(), "Flux invalide");
    Ok(payload["data"].take())
}

pub fn article_url(slug: &str) -> Result<String> {
    ensure!(
        !slug.is_empty()
            && slug.len() <= 255
            && slug
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
        "Lien refusé"
    );
    Ok(format!("https://www.arenareturns.com/fr/news/{slug}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_article_paths() {
        for slug in ["", "../news", "a?b", "a/b", "a%2fb", "https://example.org"] {
            assert!(article_url(slug).is_err());
        }
        assert_eq!(
            article_url("sortie-2").unwrap(),
            "https://www.arenareturns.com/fr/news/sortie-2"
        );
    }

    #[test]
    #[ignore = "Requires access to the live feed"]
    fn live_news() {
        let data = fetch().unwrap();
        let articles = data.as_array().unwrap();
        assert!(!articles.is_empty() && articles.len() <= 3);
        for article in articles {
            article_url(article["slug"].as_str().unwrap()).unwrap();
            assert!(article["publishedAt"].is_string());
        }
    }
}
