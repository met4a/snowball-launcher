use std::collections::HashSet;

use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use reqwest::{Request, Response, ResponseBuilderExt, StatusCode};
use rust_embed::RustEmbed;

use oneclient_common::constants::META_URL_BASE;

/// The versions, artwork, performance packs and Snowball mod that ship inside the launcher, built by
/// `tools/build_catalog.py`
///
/// Serving them through the request client means everything that syncs, checks and repairs remote
/// content treats them the same way, with no server to run and nothing to break when offline
#[derive(RustEmbed)]
#[folder = "catalog/"]
struct Catalog;

/// SHA-1 of the Snowball mod jars that ship inside the launcher
#[must_use]
pub fn shipped_mod_hashes() -> HashSet<String> {
    Catalog::iter()
        .filter(|path| path.starts_with("snowball/mods/"))
        .filter_map(|path| Catalog::get(&path))
        .map(|file| polyio::sha1_bytes(&file.data))
        .collect()
}

pub(crate) fn respond(request: &Request) -> Option<Response> {
    let url = request.url();
    let path = url.as_str().strip_prefix(META_URL_BASE)?;
    let path = path.strip_prefix('/')?.split(['?', '#']).next()?;

    let builder = http::Response::builder().url(url.clone());
    let Some(file) = Catalog::get(path) else {
        return builder
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .map(Response::from)
            .ok();
    };

    let hash: String = file.metadata.sha256_hash()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let etag = format!("\"{hash}\"");
    let builder = builder.header(ETAG, &etag);

    if request
        .headers()
        .get(IF_NONE_MATCH)
        .is_some_and(|known| known.as_bytes() == etag.as_bytes())
    {
        return builder
            .status(StatusCode::NOT_MODIFIED)
            .body(Vec::new())
            .map(Response::from)
            .ok();
    }

    builder
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, content_type(path))
        .header(CONTENT_LENGTH, file.data.len())
        .body(file.data.into_owned())
        .map(Response::from)
        .ok()
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "json" => "application/json",
        "md" => "text/markdown; charset=utf-8",
        "jpg" => "image/jpeg",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(path: &str) -> Request {
        Request::new(
            reqwest::Method::GET,
            format!("{META_URL_BASE}{path}").parse().unwrap(),
        )
    }

    #[tokio::test]
    async fn serves_the_catalogue_with_an_etag_that_revalidates() {
        let path = "/oneclient/versions/metadata.json";
        let response = respond(&get(path)).unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.url().path(), path);
        let etag = response.headers()[ETAG].clone();
        let body: serde_json::Value = response.json().await.unwrap();
        assert!(body["clusters"].as_array().is_some_and(|all| !all.is_empty()));

        let mut again = get(path);
        again.headers_mut().insert(IF_NONE_MATCH, etag);
        assert_eq!(respond(&again).unwrap().status(), StatusCode::NOT_MODIFIED);
    }

    #[test]
    fn unknown_files_are_missing_and_other_hosts_are_left_alone() {
        assert_eq!(respond(&get("/nope.json")).unwrap().status(), StatusCode::NOT_FOUND);

        for other in [
            "https://api.modrinth.com/v2/search",
            "https://catalog.snowballclient.internal.example.com/oneclient/tos.json",
        ] {
            let request = Request::new(reqwest::Method::GET, other.parse().unwrap());
            assert!(respond(&request).is_none(), "{other} was answered locally");
        }
    }

    /// A pack that lists a file the catalogue does not hold would fail on every install
    #[tokio::test]
    async fn every_listed_pack_and_picture_is_present() {
        let mut listed = Vec::new();
        for path in [
            "/oneclient/bundles/stable/metadata.json",
            "/oneclient/versions/metadata.json",
            "/oneclient/versions/arts.json",
        ] {
            let text = respond(&get(path)).unwrap().text().await.unwrap();
            listed.extend(
                text.split('"')
                    .filter(|part| part.starts_with("/oneclient/"))
                    .map(str::to_owned),
            );
        }
        assert!(listed.len() >= 10, "{listed:?}");
        for path in listed {
            let found = respond(&get(&path)).unwrap().status();
            assert_eq!(found, StatusCode::OK, "{path} is listed but missing");
        }
    }
}
