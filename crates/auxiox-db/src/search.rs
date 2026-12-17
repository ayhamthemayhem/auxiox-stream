//! Search (§6.10): one document per entity, an FTS5 trigram index over folded text
//! (SRCH-002: case- and diacritic-insensitive, substring and typo-tolerant) and field
//! filters (SRCH-003).

use std::collections::HashSet;

use auxiox_core::normalize::fold;

use crate::{Db, Result};

// -----------------------------------------------------------------------------------------
// Index
// -----------------------------------------------------------------------------------------

struct Doc {
    entity_type: &'static str,
    entity_id: String,
    name: String,
    subtitle: Option<String>,
    text: String,
    artist_text: Option<String>,
    album_text: Option<String>,
    label_text: Option<String>,
    genre_text: Option<String>,
    roles: Option<String>,
    format: Option<String>,
    quality: Option<String>,
    year: Option<i64>,
    image_id: Option<String>,
    boost: f64,
}

fn tier_of(label: Option<&str>) -> Option<String> {
    let l = label?;
    Some(
        if l.starts_with("DSD") {
            "dsd"
        } else if l.starts_with("Hi-Res") {
            "hires"
        } else if l.starts_with("Lossless") {
            "lossless"
        } else if l == "Mixed" {
            "mixed"
        } else {
            "lossy"
        }
        .to_string(),
    )
}

fn opt_fold(s: Option<&str>) -> Option<String> {
    s.map(fold).filter(|s| !s.is_empty())
}

/// Rebuilds the whole index. A 50k-track library takes a few seconds.
pub async fn rebuild(db: &Db) -> Result<u64> {
    let mut docs: Vec<Doc> = Vec::new();

    for a in sqlx::query!(
        r#"SELECT a.id, a.name, a.sort_name, a.disambiguation, a.type AS kind, a.album_count, a.track_count,
                  a.credit_count, a.image_id,
                  (SELECT group_concat(al.name, ' ') FROM artist_alias al WHERE al.artist_id = a.id) AS aliases,
                  (SELECT group_concat(DISTINCT c.role) FROM credit c WHERE c.artist_id = a.id AND c.hidden = 0) AS roles
           FROM artist a
           WHERE (a.in_library = 1 OR a.credit_count > 0) AND (a.mbid IS NULL OR a.mbid <> '89ad4ac3-39f7-470e-963a-56509c546377')"#
    )
    .fetch_all(&db.pool)
    .await?
    {
        let mut text = fold(&a.name);
        if a.sort_name != a.name {
            text.push(' ');
            text.push_str(&fold(&a.sort_name));
        }
        if let Some(al) = &a.aliases {
            text.push(' ');
            text.push_str(&fold(al));
        }
        // Always something that tells two people of the same name apart: the disambiguation
        // (or the kind of artist) and what of theirs is in the library.
        let count = |n: i64, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        // People only in the credits: the releases they are credited on and in how many roles.
        let roles = a.roles.as_deref().map_or(0, |r| r.split(',').filter(|r| !r.is_empty()).count() as i64);
        let holdings = if a.album_count > 0 {
            Some(count(a.album_count, "album"))
        } else if a.track_count > 0 {
            Some(count(a.track_count, "track"))
        } else if a.credit_count > 0 {
            Some(match roles {
                0 => count(a.credit_count, "release"),
                n => format!("{} · {}", count(a.credit_count, "release"), count(n, "role")),
            })
        } else {
            None
        };
        // The kind always leads ("Person", "Group"; "Artist" or "Credited" when unknown).
        let kind = a.kind.clone().filter(|k| !k.is_empty()).unwrap_or_else(|| {
            if a.album_count > 0 || a.track_count > 0 { "Artist" } else { "Credited" }.to_owned()
        });
        let subtitle = Some(
            std::iter::once(kind)
                .chain(a.disambiguation.clone().filter(|d| !d.is_empty()))
                .chain(holdings)
                .collect::<Vec<_>>()
                .join(" · "),
        );
        docs.push(Doc {
            entity_type: "artist",
            entity_id: a.id,
            name: a.name,
            subtitle,
            text,
            artist_text: None,
            album_text: None,
            label_text: None,
            genre_text: None,
            roles: a.roles,
            format: None,
            quality: None,
            year: None,
            image_id: a.image_id,
            boost: (a.album_count as f64 * 2.0 + a.track_count as f64 / 10.0 + a.credit_count as f64).ln_1p(),
        });
    }

    for g in sqlx::query!(
        r#"SELECT rg.id, rg.title, rg.year, rg.quality, rg.cover_image_id, rg.edition_count, ac.name AS "artist?",
                  (SELECT group_concat(DISTINCT l.name) FROM release r JOIN release_label rl ON rl.release_id = r.id
                   JOIN label l ON l.id = rl.label_id WHERE r.release_group_id = rg.id AND r.in_library = 1) AS labels,
                  (SELECT group_concat(DISTINCT r.format) FROM release r WHERE r.release_group_id = rg.id AND r.in_library = 1) AS formats,
                  (SELECT group_concat(DISTINCT g.name) FROM entity_genre eg JOIN genre g ON g.id = eg.genre_id
                   WHERE eg.entity_type = 'release_group' AND eg.entity_id = rg.id) AS genres,
                  (SELECT group_concat(DISTINCT f.container) FROM release r JOIN medium m ON m.release_id = r.id
                   JOIN track t ON t.medium_id = m.id JOIN file_track_link l ON l.track_id = t.id
                   JOIN audio_file f ON f.id = l.audio_file_id
                   WHERE r.release_group_id = rg.id AND f.deleted_at IS NULL) AS containers
           FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
           WHERE rg.in_library = 1"#
    )
    .fetch_all(&db.pool)
    .await?
    {
        let format = [g.formats.as_deref(), g.containers.as_deref(), g.quality.as_deref()]
            .into_iter()
            .flatten()
            .map(fold)
            .collect::<Vec<_>>()
            .join(" ");
        let subtitle = match (&g.artist, g.year) {
            (Some(a), Some(y)) => Some(format!("{a} · {y}")),
            (Some(a), None) => Some(a.clone()),
            (None, Some(y)) => Some(y.to_string()),
            _ => None,
        };
        docs.push(Doc {
            entity_type: "release_group",
            entity_id: g.id,
            text: fold(&g.title),
            name: g.title,
            subtitle,
            artist_text: opt_fold(g.artist.as_deref()),
            album_text: None,
            label_text: opt_fold(g.labels.as_deref()),
            genre_text: opt_fold(g.genres.as_deref()),
            roles: None,
            format: Some(format).filter(|f| !f.is_empty()),
            quality: tier_of(g.quality.as_deref()),
            year: g.year,
            image_id: g.cover_image_id,
            boost: 1.0 + (g.edition_count as f64).ln_1p(),
        });
    }

    for t in sqlx::query!(
        r#"SELECT t.id, t.title, ac.name AS "artist?", rg.title AS album, rg.year, rg.cover_image_id, r.format,
                  (SELECT f.container FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                   WHERE l.track_id = t.id AND f.deleted_at IS NULL LIMIT 1) AS container,
                  (SELECT CASE WHEN f.is_dsd THEN 'dsd' WHEN NOT f.is_lossless THEN 'lossy'
                               WHEN COALESCE(f.bit_depth, 16) > 16 OR COALESCE(f.sample_rate, 44100) > 48000 THEN 'hires'
                               ELSE 'lossless' END
                   FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                   WHERE l.track_id = t.id AND f.deleted_at IS NULL LIMIT 1) AS quality
           FROM track t
           JOIN medium m ON m.id = t.medium_id
           JOIN release r ON r.id = m.release_id
           JOIN release_group rg ON rg.id = r.release_group_id
           LEFT JOIN artist_credit ac ON ac.id = t.artist_credit_id
           WHERE EXISTS (SELECT 1 FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                         WHERE l.track_id = t.id AND f.deleted_at IS NULL)"#
    )
    .fetch_all(&db.pool)
    .await?
    {
        let subtitle = match &t.artist {
            Some(a) => Some(format!("{a} · {}", t.album)),
            None => Some(t.album.clone()),
        };
        let format = [t.format.as_deref(), t.container.as_deref()].into_iter().flatten().map(fold).collect::<Vec<_>>().join(" ");
        docs.push(Doc {
            entity_type: "track",
            entity_id: t.id,
            text: fold(&t.title),
            name: t.title,
            subtitle,
            artist_text: opt_fold(t.artist.as_deref()),
            album_text: Some(fold(&t.album)),
            label_text: None,
            genre_text: None,
            roles: None,
            format: Some(format).filter(|f| !f.is_empty()),
            quality: t.quality,
            year: t.year,
            image_id: t.cover_image_id,
            boost: 0.0,
        });
    }

    for w in sqlx::query!(
        r#"SELECT w.id, w.title, w.disambiguation,
                  (SELECT group_concat(name, ', ') FROM (SELECT DISTINCT a.name FROM work_credit wc
                   JOIN artist a ON a.id = wc.artist_id WHERE wc.work_id = w.id ORDER BY a.sort_name)) AS writers
           FROM work w"#
    )
    .fetch_all(&db.pool)
    .await?
    {
        docs.push(Doc {
            entity_type: "work",
            entity_id: w.id,
            text: fold(&w.title),
            name: w.title,
            subtitle: w.writers.clone().or(w.disambiguation),
            artist_text: opt_fold(w.writers.as_deref()),
            album_text: None,
            label_text: None,
            genre_text: None,
            roles: None,
            format: None,
            quality: None,
            year: None,
            image_id: None,
            boost: 0.0,
        });
    }

    for l in sqlx::query!(
        r#"SELECT l.id, l.name, l.country,
                  (SELECT COUNT(*) FROM release_label rl JOIN release r ON r.id = rl.release_id AND r.in_library = 1
                   WHERE rl.label_id = l.id) AS "n!: i64"
           FROM label l"#
    )
    .fetch_all(&db.pool)
    .await?
    .into_iter()
    .filter(|l| l.n > 0)
    {
        docs.push(Doc {
            entity_type: "label",
            entity_id: l.id,
            text: fold(&l.name),
            name: l.name,
            subtitle: l.country,
            artist_text: None,
            album_text: None,
            label_text: None,
            genre_text: None,
            roles: None,
            format: None,
            quality: None,
            year: None,
            image_id: None,
            boost: (l.n as f64).ln_1p(),
        });
    }

    for p in sqlx::query!(
        "SELECT p.id, p.name, p.area FROM place p WHERE EXISTS (SELECT 1 FROM credit c WHERE c.place_id = p.id)"
    )
    .fetch_all(&db.pool)
    .await?
    {
        docs.push(Doc {
            entity_type: "place",
            entity_id: p.id,
            text: fold(&p.name),
            name: p.name,
            subtitle: p.area,
            artist_text: None,
            album_text: None,
            label_text: None,
            genre_text: None,
            roles: None,
            format: None,
            quality: None,
            year: None,
            image_id: None,
            boost: 0.0,
        });
    }

    let mut tx = db.begin().await?;
    sqlx::query!("DELETE FROM search_doc").execute(&mut *tx).await?;
    let n = docs.len() as u64;
    for d in docs {
        let text = searchable(&d.text);
        let artist_text = d.artist_text.as_deref().map(searchable);
        let album_text = d.album_text.as_deref().map(searchable);
        let label_text = d.label_text.as_deref().map(searchable);
        sqlx::query!(
            "INSERT INTO search_doc (entity_type, entity_id, name, subtitle, text, artist_text, album_text, label_text,
                                     genre_text, roles, format, quality, year, image_id, boost)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            d.entity_type,
            d.entity_id,
            d.name,
            d.subtitle,
            text,
            artist_text,
            album_text,
            label_text,
            d.genre_text,
            d.roles,
            d.format,
            d.quality,
            d.year,
            d.image_id,
            d.boost
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(n)
}

// -----------------------------------------------------------------------------------------
// Queries
// -----------------------------------------------------------------------------------------

/// A parsed search: free text plus SRCH-003 filters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub label: Option<String>,
    pub genre: Option<String>,
    pub role: Option<String>,
    pub format: Option<String>,
    pub quality: Option<String>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
}

impl Query {
    pub fn has_filters(&self) -> bool {
        self.artist.is_some()
            || self.album.is_some()
            || self.label.is_some()
            || self.genre.is_some()
            || self.role.is_some()
            || self.format.is_some()
            || self.quality.is_some()
            || self.year_from.is_some()
            || self.year_to.is_some()
    }
}

/// Parses `artist:"Steve Albini" year:1990..1999 role:engineer surfer rosa`. Values may be
/// quoted; unknown `key:` prefixes stay part of the free text.
pub fn parse(input: &str) -> Query {
    let mut q = Query::default();
    let mut free: Vec<String> = Vec::new();
    let mut rest = input.trim();
    while !rest.is_empty() {
        let (token, after) = next_token(rest);
        rest = after.trim_start();
        let Some((k, v)) = token.split_once(':') else {
            free.push(token);
            continue;
        };
        let v = v.trim_matches('"').trim().to_string();
        let value = (!v.is_empty()).then(|| fold(&v));
        match k.to_ascii_lowercase().as_str() {
            "artist" => q.artist = value,
            "album" => q.album = value,
            "label" => q.label = value,
            "genre" => q.genre = value,
            "role" => q.role = value.map(|r| r.replace([' ', '-'], "_")),
            "format" => q.format = value,
            "quality" => q.quality = value.map(|v| v.replace(['-', ' '], "")),
            "year" => {
                let (a, b) = match v.split_once("..") {
                    Some((a, b)) => (a.trim().parse().ok(), b.trim().parse().ok()),
                    None => {
                        let y = v.parse().ok();
                        (y, y)
                    }
                };
                q.year_from = a;
                q.year_to = b;
            }
            _ => free.push(token),
        }
    }
    q.text = fold(&free.join(" "));
    q
}

/// Next whitespace-separated token; a quoted value after `key:` may contain spaces.
fn next_token(s: &str) -> (String, &str) {
    let mut in_quote = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            c if c.is_whitespace() && !in_quote => return (s[..i].to_string(), &s[i..]),
            _ => {}
        }
    }
    (s.to_string(), "")
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub entity_type: String,
    pub entity_id: String,
    pub name: String,
    pub subtitle: Option<String>,
    pub image_id: Option<String>,
    pub score: f64,
    /// Why it matched when its name doesn't show it (see [`matched`]).
    pub matched: Option<&'static str>,
}

struct Row {
    entity_type: String,
    entity_id: String,
    name: String,
    subtitle: Option<String>,
    text: String,
    artist_text: Option<String>,
    album_text: Option<String>,
    label_text: Option<String>,
    genre_text: Option<String>,
    roles: Option<String>,
    format: Option<String>,
    quality: Option<String>,
    year: Option<i64>,
    image_id: Option<String>,
    boost: f64,
}

/// Folded text plus, for words with punctuation inside, the word without it, so that "acdc"
/// finds "AC/DC" and "rem" finds "R.E.M.".
pub(crate) fn searchable(folded: &str) -> String {
    let compact: Vec<String> = folded
        .split_whitespace()
        .filter(|w| w.chars().any(|c| !c.is_alphanumeric()))
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect();
    if compact.is_empty() { folded.to_owned() } else { format!("{folded} {}", compact.join(" ")) }
}

fn trigrams(s: &str) -> HashSet<String> {
    let padded: Vec<char> = format!("  {s} ").chars().collect();
    padded.windows(3).map(|w| w.iter().collect::<String>()).collect()
}

/// Trigram similarity (as pg_trgm): shared / union.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (x, y) = (trigrams(a), trigrams(b));
    let shared = x.intersection(&y).count() as f64;
    let union = (x.len() + y.len()) as f64 - shared;
    if union == 0.0 { 0.0 } else { shared / union }
}

/// How well folded free text matches a document (0 = not at all).
pub(crate) fn text_score(q: &str, text: &str, name: &str) -> f64 {
    if q.is_empty() {
        return 0.5;
    }
    let name = fold(name);
    if name == q {
        return 1.0;
    }
    if name.starts_with(q) {
        return 0.9;
    }
    if text.split_whitespace().any(|w| w.starts_with(q)) || text.contains(&format!(" {q}")) {
        return 0.8;
    }
    if text.contains(q) {
        return 0.65;
    }
    // Typo tolerance: best trigram similarity against the name or any word run of the text.
    let words: Vec<&str> = text.split_whitespace().collect();
    let n = q.split_whitespace().count().max(1);
    let mut best = similarity(q, &name);
    for w in words.windows(n.min(words.len().max(1))) {
        best = best.max(similarity(q, &w.join(" ")));
    }
    if best >= 0.3 { best * 0.6 } else { 0.0 }
}

/// Why a document matched free text, when its name alone doesn't show it: `other_text` (an
/// alias or sort name; a playlist's description) or `spelling` (only a close spelling).
pub(crate) fn matched(q: &str, text: &str, name: &str) -> Option<&'static str> {
    if q.is_empty() || searchable(&fold(name)).contains(q) {
        None
    } else if text.contains(q) {
        Some("other_text")
    } else {
        Some("spelling")
    }
}

fn contains(field: &Option<String>, needle: &Option<String>) -> bool {
    match needle {
        None => true,
        Some(n) => field.as_deref().is_some_and(|f| f.contains(n.as_str())),
    }
}

fn passes(r: &Row, q: &Query) -> bool {
    let year_ok = match (q.year_from, q.year_to) {
        (None, None) => true,
        (a, b) => r.year.is_some_and(|y| a.is_none_or(|a| y >= a) && b.is_none_or(|b| y <= b)),
    };
    let role_ok = match &q.role {
        None => true,
        Some(role) => r.roles.as_deref().is_some_and(|rs| rs.split(',').any(|x| x == role)),
    };
    let quality_ok = match &q.quality {
        None => true,
        Some(want) => r.quality.as_deref() == Some(want.as_str()),
    };
    let artist_ok = match (&q.artist, r.entity_type.as_str()) {
        (None, _) => true,
        // `artist:` on people matches their own name.
        (Some(a), "artist") => r.text.contains(a.as_str()),
        _ => contains(&r.artist_text, &q.artist),
    };
    let album_ok = match (&q.album, r.entity_type.as_str()) {
        (None, _) => true,
        (Some(a), "release_group") => r.text.contains(a.as_str()),
        _ => contains(&r.album_text, &q.album),
    };
    year_ok
        && role_ok
        && quality_ok
        && artist_ok
        && album_ok
        && contains(&r.label_text, &q.label)
        && contains(&r.genre_text, &q.genre)
        && contains(&r.format, &q.format)
}

/// Which entity types a query can return: filters narrow it down (e.g. `role:` → people,
/// `year:` → albums and tracks).
fn types_for(q: &Query) -> Vec<&'static str> {
    if q.role.is_some() {
        return vec!["artist"];
    }
    if q.year_from.is_some()
        || q.year_to.is_some()
        || q.format.is_some()
        || q.quality.is_some()
        || q.label.is_some()
        || q.genre.is_some()
    {
        return vec!["release_group", "track"];
    }
    if q.artist.is_some() || q.album.is_some() {
        return vec!["artist", "release_group", "track"];
    }
    vec!["artist", "release_group", "track", "work", "label", "place"]
}

/// Runs a search. Returns hits of every type, best first; the caller groups them.
pub async fn search(db: &Db, q: &Query, limit_per_type: usize) -> Result<Vec<Hit>> {
    let types = types_for(q);
    let candidates: Vec<Row> = if q.text.chars().count() >= 3 {
        // Substring candidates, plus trigram-overlap candidates for typo tolerance.
        let phrase = format!("\"{}\"", q.text.replace('"', ""));
        let grams: Vec<String> = trigrams(&q.text)
            .into_iter()
            .filter(|g| g.trim().chars().count() == 3)
            .map(|g| format!("\"{}\"", g.replace('"', "")))
            .collect();
        let any = if grams.is_empty() { phrase.clone() } else { grams.join(" OR ") };
        let mut rows = fetch_fts(db, &phrase, 400).await?;
        let seen: HashSet<(String, String)> =
            rows.iter().map(|r| (r.entity_type.clone(), r.entity_id.clone())).collect();
        for r in fetch_fts(db, &any, 400).await? {
            if !seen.contains(&(r.entity_type.clone(), r.entity_id.clone())) {
                rows.push(r);
            }
        }
        rows
    } else if !q.text.is_empty() {
        let prefix = format!("{}%", q.text);
        let word = format!("% {}%", q.text);
        fetch_like(db, &prefix, &word, 400).await?
    } else if q.has_filters() {
        fetch_all_of(db, &types).await?
    } else {
        Vec::new()
    };

    let mut hits: Vec<Hit> = candidates
        .into_iter()
        .filter(|r| types.contains(&r.entity_type.as_str()) && passes(r, q))
        .filter_map(|r| {
            let s = text_score(&q.text, &r.text, &r.name);
            (s > 0.0).then(|| Hit {
                matched: matched(&q.text, &r.text, &r.name),
                score: s + r.boost * 0.02,
                entity_type: r.entity_type,
                entity_id: r.entity_id,
                name: r.name,
                subtitle: r.subtitle,
                image_id: r.image_id,
            })
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    let mut per_type: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    hits.retain(|h| {
        let n = per_type.entry(h.entity_type.clone()).or_default();
        *n += 1;
        *n <= limit_per_type
    });
    Ok(hits)
}

async fn fetch_fts(db: &Db, fts: &str, limit: i64) -> Result<Vec<Row>> {
    Ok(sqlx::query_as!(
        Row,
        r#"SELECT d.entity_type AS "entity_type!", d.entity_id AS "entity_id!", d.name AS "name!", d.subtitle, d.text AS "text!",
                  d.artist_text, d.album_text, d.label_text, d.genre_text, d.roles, d.format, d.quality, d.year, d.image_id,
                  d.boost AS "boost!"
           FROM search_fts f JOIN search_doc d ON d.rowid = f.rowid
           WHERE search_fts MATCH ?1 ORDER BY bm25(search_fts) LIMIT ?2"#,
        fts,
        limit
    )
    .fetch_all(&db.pool)
    .await?)
}

async fn fetch_like(db: &Db, prefix: &str, word: &str, limit: i64) -> Result<Vec<Row>> {
    Ok(sqlx::query_as!(
        Row,
        r#"SELECT entity_type, entity_id, name, subtitle, text, artist_text, album_text, label_text, genre_text, roles,
                  format, quality, year, image_id, boost
           FROM search_doc WHERE text LIKE ?1 OR text LIKE ?2 ORDER BY boost DESC LIMIT ?3"#,
        prefix,
        word,
        limit
    )
    .fetch_all(&db.pool)
    .await?)
}

async fn fetch_all_of(db: &Db, types: &[&str]) -> Result<Vec<Row>> {
    let list = types.join(",");
    Ok(sqlx::query_as!(
        Row,
        r#"SELECT entity_type, entity_id, name, subtitle, text, artist_text, album_text, label_text, genre_text, roles,
                  format, quality, year, image_id, boost
           FROM search_doc WHERE instr(',' || ?1 || ',', ',' || entity_type || ',') > 0
           ORDER BY boost DESC LIMIT 2000"#,
        list
    )
    .fetch_all(&db.pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filters() {
        let q = parse(r#"artist:"Steve Albini" year:1990..1999 role:engineer Surfer Rosa"#);
        assert_eq!(q.artist.as_deref(), Some("steve albini"));
        assert_eq!((q.year_from, q.year_to), (Some(1990), Some(1999)));
        assert_eq!(q.role.as_deref(), Some("engineer"));
        assert_eq!(q.text, "surfer rosa");
        let q = parse("quality:Hi-Res format:dsd year:1977 genre:jazz label:ECM album:köln");
        assert_eq!(q.quality.as_deref(), Some("hires"));
        assert_eq!(q.format.as_deref(), Some("dsd"));
        assert_eq!((q.year_from, q.year_to), (Some(1977), Some(1977)));
        assert_eq!(q.album.as_deref(), Some("koln"));
        assert_eq!(parse("role:recording engineer").role.as_deref(), Some("recording"));
        assert_eq!(parse("time: 12").text, "time: 12");
    }

    #[test]
    fn scores_typos_and_prefixes() {
        assert_eq!(text_score("bjork", "bjork", "Björk"), 1.0);
        assert!(text_score("bjo", "bjork", "Björk") >= 0.9);
        assert!(text_score("radiohed", "radiohead", "Radiohead") > 0.3);
        assert_eq!(text_score("zzzz", "radiohead", "Radiohead"), 0.0);
        assert!(similarity("earth wind fire", "earth wind & fire") > 0.6);
    }

    #[test]
    fn punctuation_inside_words_is_optional() {
        assert_eq!(searchable("ac/dc"), "ac/dc acdc");
        assert_eq!(searchable("r.e.m. live"), "r.e.m. live rem");
        assert_eq!(searchable("hollow coast"), "hollow coast");
        assert_eq!(searchable("- (live)"), "- (live) live");
        assert!(text_score("acdc", &searchable("ac/dc"), "AC/DC") >= 0.8);
    }

    #[test]
    fn says_why_when_the_name_does_not() {
        assert_eq!(matched("hollow", "hollow coast", "Hollow Coast"), None);
        assert_eq!(matched("acdc", &searchable("ac/dc"), "AC/DC"), None);
        assert_eq!(matched("", "anything", "Anything"), None);
        // An alias or a sort name.
        assert_eq!(matched("zimmerman", "bob dylan robert zimmerman", "Bob Dylan"), Some("other_text"));
        // Typo tolerance: "harbour" finds "Golden Hour".
        assert_eq!(matched("harbour", "golden hour", "Golden Hour"), Some("spelling"));
    }
}
