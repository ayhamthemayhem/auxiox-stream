//! Wikidata, Wikipedia and Wikimedia Commons clients.
//! See docs/external-apis.md#wikipedia-wikidata-wikimedia-commons-m2.
//!
//! Wikipedia text is CC BY-SA: show the page link and the licence. Commons files carry their own
//! licences: show the attribution from [`CommonsImage`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{FetchError, Metadata, Source};
use crate::util::{encode_path_segment, form_encode, strip_html};

/// What Auxiox uses from a Wikidata item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikidataEntity {
    /// "Q44190" (the redirect target when the requested id was merged).
    pub id: String,
    /// Site id ("enwiki", "dewiki", …) → page title.
    pub sitelinks: BTreeMap<String, String>,
    /// First non-deprecated P18 (image) value: a Commons file name without "File:".
    pub image_file: Option<String>,
}

/// A Wikipedia page summary.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiSummary {
    pub lang: String,
    pub title: String,
    /// Plain-text first paragraph(s).
    pub extract: String,
    /// The page on Wikipedia (attribution link).
    pub page_url: String,
    /// Wikidata id of the page.
    pub wikibase_item: Option<String>,
}

/// A Commons file with its credit line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommonsImage {
    /// Without "File:".
    pub file_name: String,
    /// Original file URL.
    pub url: String,
    /// 1024 px wide rendition.
    pub thumb_url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Author, HTML stripped.
    pub artist: Option<String>,
    /// "CC BY-SA 4.0", "Public domain", …
    pub license_short_name: Option<String>,
    pub license_url: Option<String>,
    /// `false` only when Commons says so; when it does not say, attribution is shown.
    pub attribution_required: bool,
    pub credit: Option<String>,
    /// The file page on Commons.
    pub description_url: Option<String>,
}

fn is_qid(s: &str) -> bool {
    s.len() > 1 && s.starts_with('Q') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

fn is_lang(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `GET https://www.wikidata.org/wiki/Special:EntityData/{Q}.json`. A malformed id is `NotFound`.
pub async fn wikidata_entity(md: &Metadata, qid: &str) -> Result<WikidataEntity, FetchError> {
    let qid = qid.trim().to_ascii_uppercase();
    if !is_qid(&qid) {
        return Err(FetchError::NotFound);
    }
    let url = format!("https://www.wikidata.org/wiki/Special:EntityData/{qid}.json");
    let v: Value = md.get_json(Source::Wikidata, &url).await?;
    let entities = v.get("entities").and_then(Value::as_object).ok_or_else(|| decode("Wikidata: no entities"))?;
    let entity = entities.get(&qid).or_else(|| entities.values().next()).ok_or(FetchError::NotFound)?;
    let id = entity.get("id").and_then(Value::as_str).unwrap_or(&qid).to_owned();
    let sitelinks = entity
        .get("sitelinks")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter().filter_map(|(site, link)| Some((site.clone(), link.get("title")?.as_str()?.to_owned()))).collect()
        })
        .unwrap_or_default();
    let image_file = entity
        .pointer("/claims/P18")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|claim| claim.get("rank").and_then(Value::as_str) != Some("deprecated"))
        .find_map(|claim| claim.pointer("/mainsnak/datavalue/value").and_then(Value::as_str))
        .map(str::to_owned);
    Ok(WikidataEntity { id, sitelinks, image_file })
}

/// `GET https://{lang}.wikipedia.org/api/rest_v1/page/summary/{title}` (spaces become underscores,
/// the title is percent-encoded; redirects are followed). A malformed language code is `NotFound`.
pub async fn wikipedia_summary(md: &Metadata, lang: &str, title: &str) -> Result<WikiSummary, FetchError> {
    let lang = lang.trim().to_ascii_lowercase();
    if !is_lang(&lang) || title.trim().is_empty() {
        return Err(FetchError::NotFound);
    }
    let path_title = encode_path_segment(&title.trim().replace(' ', "_"));
    let url = format!("https://{lang}.wikipedia.org/api/rest_v1/page/summary/{path_title}");
    let v: Value = md.get_json(Source::Wikipedia, &url).await?;
    let str_at = |p: &str| v.pointer(p).and_then(Value::as_str).map(str::to_owned);
    let page_title = str_at("/title").unwrap_or_else(|| title.trim().to_owned());
    let page_url = str_at("/content_urls/desktop/page").unwrap_or_else(|| {
        format!("https://{lang}.wikipedia.org/wiki/{}", encode_path_segment(&page_title.replace(' ', "_")))
    });
    Ok(WikiSummary {
        lang: str_at("/lang").unwrap_or(lang),
        title: page_title,
        extract: str_at("/extract").unwrap_or_default(),
        page_url,
        wikibase_item: str_at("/wikibase_item"),
    })
}

/// `GET https://commons.wikimedia.org/w/api.php?action=query&prop=imageinfo&iiprop=url|size|extmetadata&iiurlwidth=1024&titles=File:…&format=json&formatversion=2`.
/// `file_name` may start with "File:". HTML in the credit fields is stripped.
pub async fn commons_image(md: &Metadata, file_name: &str) -> Result<CommonsImage, FetchError> {
    let name = file_name.trim();
    let name = name.strip_prefix("File:").or_else(|| name.strip_prefix("file:")).unwrap_or(name).trim();
    if name.is_empty() {
        return Err(FetchError::NotFound);
    }
    let title = format!("File:{name}");
    let query = form_encode(&[
        ("action", "query"),
        ("prop", "imageinfo"),
        ("iiprop", "url|size|extmetadata"),
        ("iiurlwidth", "1024"),
        ("titles", &title),
        ("format", "json"),
        ("formatversion", "2"),
    ]);
    let url = format!("https://commons.wikimedia.org/w/api.php?{query}");
    let v: Value = md.get_json(Source::Commons, &url).await?;
    let page = v.pointer("/query/pages/0").ok_or(FetchError::NotFound)?;
    if page.get("missing").and_then(Value::as_bool) == Some(true) || page.get("invalid").is_some() {
        return Err(FetchError::NotFound);
    }
    let info = page.pointer("/imageinfo/0").ok_or(FetchError::NotFound)?;
    let s = |p: &str| info.pointer(p).and_then(Value::as_str).map(str::to_owned);
    let n = |p: &str| info.pointer(p).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok());
    let meta = |key: &str| {
        info.pointer(&format!("/extmetadata/{key}/value"))
            .and_then(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                Value::Bool(b) => Some(b.to_string()),
                _ => None,
            })
            .map(|s| strip_html(&s))
            .filter(|s| !s.is_empty())
    };
    let file_name = page
        .get("title")
        .and_then(Value::as_str)
        .map(|t| t.strip_prefix("File:").unwrap_or(t).to_owned())
        .unwrap_or_else(|| name.to_owned());
    Ok(CommonsImage {
        file_name,
        url: s("/url").ok_or_else(|| decode("Commons: no file URL"))?,
        thumb_url: s("/thumburl"),
        width: n("/width"),
        height: n("/height"),
        artist: meta("Artist"),
        license_short_name: meta("LicenseShortName"),
        license_url: meta("LicenseUrl"),
        attribution_required: meta("AttributionRequired").is_none_or(|v| !v.eq_ignore_ascii_case("false")),
        credit: meta("Credit"),
        description_url: s("/descriptionurl"),
    })
}

fn decode(msg: &str) -> FetchError {
    FetchError::Decode(msg.to_owned())
}
