//! Enriching entities once their albums are matched: artists (PER-001, PER-002), release
//! groups (§6.7 About, Other editions, Listener data, Links), labels and studios (PER-005).
//! Optional sources (Wikipedia, Last.fm, ListenBrainz) degrade quietly; MusicBrainz errors
//! are returned so the entity is tried again later.

use auxiox_db::library::{self as lib, CreditName};
use auxiox_db::metadata::{self as m, EnrichTask, MbArtist, MbLabel, MbPlace, MbReleaseGroup};
use auxiox_db::{Db, Tx};
use auxiox_metadata::musicbrainz::{self as mb, ArtistCreditName, Relation};
use auxiox_metadata::{FetchError, Metadata, Source, lastfm, listenbrainz, wikimedia};
use tracing::debug;

use crate::ingest::{mb_artist, url_links};
use crate::mbclaims::VARIOUS_ARTISTS_MBID;
use crate::{Enricher, Result};

pub const WIKIPEDIA_LICENSE: &str = "CC BY-SA 4.0";

/// Enriches one entity. Returns false when the entity no longer exists.
pub async fn enrich(e: &Enricher, task: &EnrichTask, now: i64) -> Result<bool> {
    match task.entity_type.as_str() {
        "artist" => artist(e, task, now).await,
        "release_group" => release_group(e, task, now).await,
        "label" => label(e, task, now).await,
        "place" => place(e, task, now).await,
        _ => Ok(false),
    }
}

fn wikidata_id(rels: &[Relation]) -> Option<String> {
    rels.iter()
        .filter_map(|r| r.url_resource())
        .find_map(|u| u.split_once("wikidata.org/wiki/").map(|(_, q)| q.trim_end_matches('/').to_string()))
}

/// Optional sources: a failure is logged and skipped.
fn optional<T>(r: std::result::Result<T, FetchError>, what: &str) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(FetchError::NotFound) => None,
        Err(err) => {
            debug!(error = %err, "{what} unavailable");
            None
        }
    }
}

/// The Wikipedia summary in the first preferred language the Wikidata item has a page in.
async fn description(
    md: &Metadata,
    qid: &str,
    languages: &[String],
) -> Option<(m::Description, wikimedia::WikidataEntity)> {
    let entity = optional(wikimedia::wikidata_entity(md, qid).await, "Wikidata")?;
    for lang in languages.iter().map(String::as_str).chain(["en"]) {
        let Some(title) = entity.sitelinks.get(&format!("{lang}wiki")) else { continue };
        if let Some(s) = optional(wikimedia::wikipedia_summary(md, lang, title).await, "Wikipedia")
            && !s.extract.trim().is_empty()
        {
            let d = m::Description {
                language: s.lang.clone(),
                text: s.extract.clone(),
                source: "wikipedia".into(),
                source_url: Some(s.page_url.clone()),
                license: Some(WIKIPEDIA_LICENSE.into()),
            };
            return Some((d, entity));
        }
    }
    None
}

async fn resolve_credit(tx: &mut Tx, names: &[ArtistCreditName], now: i64) -> Result<Option<String>> {
    if names.is_empty() {
        return Ok(None);
    }
    let mut cn = Vec::with_capacity(names.len());
    for n in names {
        let id = m::upsert_mb_artist(tx, &mb_artist(&n.artist), false, now).await?;
        cn.push(CreditName { artist_id: id, credited_as: n.name.clone(), join_phrase: n.joinphrase.clone() });
    }
    Ok(Some(lib::resolve_credit(tx, &cn).await?))
}

async fn artist(e: &Enricher, task: &EnrichTask, now: i64) -> Result<bool> {
    let md = &e.md;
    if task.mbid == VARIOUS_ARTISTS_MBID {
        let mut tx = e.db.begin().await?;
        m::mark_artist_fetched(&mut tx, &task.id, now).await?;
        tx.commit().await?;
        return Ok(true);
    }
    let a = mb::artist(md, &task.mbid).await?;
    let groups = if task.album_count > 0 { Some(mb::browse_release_groups_of_artist(md, &a.id).await?) } else { None };
    let qid = wikidata_id(&a.relations);
    let langs = e.options().languages;
    let desc = match &qid {
        Some(q) => description(md, q, &langs).await,
        None => None,
    };
    let photo = match desc.as_ref().and_then(|(_, ent)| ent.image_file.clone()) {
        Some(file) => optional(wikimedia::commons_image(md, &file).await, "Commons"),
        None => None,
    };
    let lastfm = if md.check(Source::LastFm).is_ok() {
        optional(lastfm::artist_info(md, &a.name).await, "Last.fm")
    } else {
        None
    };
    let lb = if md.check(Source::ListenBrainz).is_ok() {
        optional(listenbrainz::artist_popularity(md, std::slice::from_ref(&a.id)).await, "ListenBrainz")
    } else {
        None
    };

    let mut tx = e.db.begin().await?;
    let id = m::upsert_mb_artist(
        &mut tx,
        &MbArtist {
            mbid: a.id.clone(),
            name: a.name.clone(),
            sort_name: Some(a.sort_name.clone()).filter(|s| !s.is_empty()),
            disambiguation: Some(a.disambiguation.clone()).filter(|s| !s.is_empty()),
            kind: a.r#type.clone(),
            gender: a.gender.clone(),
            country: a.country.clone(),
            area: a.area.as_ref().map(|x| x.name.clone()),
            begin_date: a.life_span.begin.clone(),
            end_date: a.life_span.end.clone(),
            ended: Some(a.life_span.ended),
        },
        false,
        now,
    )
    .await?;
    let aliases: Vec<m::Alias> = a
        .aliases
        .iter()
        .map(|x| m::Alias {
            name: x.name.clone(),
            sort_name: Some(x.sort_name.clone()).filter(|s| !s.is_empty()),
            locale: x.locale.clone(),
            primary: x.primary,
            kind: x.r#type.clone(),
        })
        .collect();
    m::replace_aliases(&mut tx, &id, "musicbrainz", &aliases).await?;

    let mut members = Vec::new();
    for (rel, is_group) in a.members().map(|r| (r, true)).chain(a.member_of().map(|r| (r, false))) {
        let Some(other) = &rel.artist else { continue };
        let other_id = m::upsert_mb_artist(&mut tx, &mb_artist(other), false, now).await?;
        let (group_id, member_id) = if is_group { (id.clone(), other_id) } else { (other_id, id.clone()) };
        members.push(m::Membership {
            group_id,
            member_id,
            roles: rel.attributes.iter().filter(|x| x.as_str() != "original").cloned().collect(),
            begin_date: rel.begin.clone(),
            end_date: rel.end.clone(),
            ended: rel.ended,
            original: rel.attributes.iter().any(|x| x == "original"),
        });
    }
    m::replace_memberships(&mut tx, &id, "musicbrainz", &members).await?;

    let mut links = vec![("musicbrainz".to_string(), format!("https://musicbrainz.org/artist/{}", a.id))];
    links.extend(url_links(&a.relations));
    m::replace_links(&mut tx, "artist", &id, "musicbrainz", &links).await?;
    let discogs_id =
        links.iter().find(|(k, _)| k == "discogs").and_then(|(_, u)| crate::discogs::id_from_url(u, "artist"));
    m::set_artist_details(
        &mut tx,
        &id,
        &m::ArtistDetails { wikidata_id: qid, discogs_id: discogs_id.map(|d| d as i64) },
        now,
    )
    .await?;
    let genres: Vec<(String, f64)> = a.genres.iter().map(|g| (g.name.clone(), f64::from(g.count))).collect();
    m::set_weighted_genres(&mut tx, "artist", &id, "musicbrainz", &genres).await?;
    if let Some((d, _)) = &desc {
        m::set_description(&mut tx, "artist", &id, d, now).await?;
    }
    if let Some(p) = photo {
        let attribution =
            [p.artist.clone(), p.license_short_name.clone()].into_iter().flatten().collect::<Vec<_>>().join(" / ");
        let img = m::RemoteImage {
            kind: "photo".into(),
            source: "commons".into(),
            source_ref: p.url.clone(),
            source_url: p.thumb_url.clone().or(Some(p.url.clone())),
            attribution: Some(if attribution.is_empty() { "Wikimedia Commons".into() } else { attribution }),
            license: p.license_short_name.clone(),
            comment: p.description_url.clone(),
            width: p.width.map(i64::from),
            height: p.height.map(i64::from),
        };
        let ids = m::replace_remote_images(&mut tx, "artist", &id, "commons", &[img], now).await?;
        m::set_artist_image(&mut tx, &id, ids.first().map(String::as_str)).await?;
    }
    if let Some(s) = lastfm {
        m::set_listener_stat(
            &mut tx,
            "artist",
            &id,
            "lastfm",
            s.listeners.map(|v| v as i64),
            s.playcount.map(|v| v as i64),
            now,
        )
        .await?;
        m::set_tags(&mut tx, "artist", &id, "lastfm", &weighted(&s.tags)).await?;
    }
    if let Some(p) = lb.and_then(|v| v.into_iter().next()) {
        let (users, listens) = (p.total_user_count.map(|v| v as i64), p.total_listen_count.map(|v| v as i64));
        m::set_listener_stat(&mut tx, "artist", &id, "listenbrainz", users, listens, now).await?;
    }
    // Discography outside the library (PER-003, DM-003): release groups as stubs.
    if let Some(groups) = groups {
        for g in groups {
            if g.id.is_empty() || m::release_group_id_by_mbid(&mut tx, &g.id).await?.is_some() {
                continue;
            }
            let credit = match resolve_credit(&mut tx, &g.artist_credit, now).await? {
                Some(c) => c,
                None => {
                    let cn =
                        [CreditName { artist_id: id.clone(), credited_as: a.name.clone(), join_phrase: String::new() }];
                    lib::resolve_credit(&mut tx, &cn).await?
                }
            };
            m::upsert_mb_release_group(&mut tx, &rg_data(&g, credit), None, now).await?;
        }
    }
    m::mark_artist_fetched(&mut tx, &id, now).await?;
    tx.commit().await?;
    Ok(true)
}

fn rg_data(g: &mb::ReleaseGroup, artist_credit_id: String) -> MbReleaseGroup {
    MbReleaseGroup {
        mbid: g.id.clone(),
        title: g.title.clone(),
        disambiguation: Some(g.disambiguation.clone()).filter(|s| !s.is_empty()),
        primary_type: g.primary_type.clone(),
        secondary_types: g.secondary_types.iter().map(|s| s.to_lowercase()).collect(),
        first_release_date: g.first_release_date.clone().filter(|s| !s.is_empty()),
        artist_credit_id,
    }
}

/// Folksonomy tags, most used first, as weights 1.0 down to 0.1.
fn weighted(tags: &[String]) -> Vec<(String, f64)> {
    let n = tags.len().max(1) as f64;
    tags.iter().take(10).enumerate().map(|(i, t)| (t.clone(), (1.0 - i as f64 / n).max(0.1))).collect()
}

async fn release_group(e: &Enricher, task: &EnrichTask, now: i64) -> Result<bool> {
    let md = &e.md;
    let g = mb::release_group(md, &task.mbid).await?;
    let editions = mb::browse_releases_of_group(md, &g.id).await?;
    let qid = wikidata_id(&g.relations);
    let langs = e.options().languages;
    let desc = match &qid {
        Some(q) => description(md, q, &langs).await,
        None => None,
    };
    let artist_name = mb::credit_text(&g.artist_credit);
    let lastfm = if md.check(Source::LastFm).is_ok() && !artist_name.is_empty() {
        optional(lastfm::album_info(md, &artist_name, &g.title).await, "Last.fm")
    } else {
        None
    };
    let lb = if md.check(Source::ListenBrainz).is_ok() {
        optional(listenbrainz::release_group_popularity(md, std::slice::from_ref(&g.id)).await, "ListenBrainz")
    } else {
        None
    };

    let mut tx = e.db.begin().await?;
    let id = task.id.clone();
    if let Some(credit) = resolve_credit(&mut tx, &g.artist_credit, now).await? {
        m::upsert_mb_release_group(&mut tx, &rg_data(&g, credit), None, now).await?;
    }
    let mut links = vec![("musicbrainz".to_string(), format!("https://musicbrainz.org/release-group/{}", g.id))];
    links.extend(url_links(&g.relations));
    m::replace_links(&mut tx, "release_group", &id, "musicbrainz", &links).await?;
    let genres: Vec<(String, f64)> = g.genres.iter().map(|x| (x.name.clone(), f64::from(x.count))).collect();
    m::set_weighted_genres(&mut tx, "release_group", &id, "musicbrainz", &genres).await?;
    if let Some((d, _)) = &desc {
        m::set_description(&mut tx, "release_group", &id, d, now).await?;
    }
    if let Some(s) = lastfm {
        m::set_listener_stat(
            &mut tx,
            "release_group",
            &id,
            "lastfm",
            s.listeners.map(|v| v as i64),
            s.playcount.map(|v| v as i64),
            now,
        )
        .await?;
        m::set_tags(&mut tx, "release_group", &id, "lastfm", &weighted(&s.tags)).await?;
    }
    if let Some(p) = lb.and_then(|v| v.into_iter().next()) {
        let (users, listens) = (p.total_user_count.map(|v| v as i64), p.total_listen_count.map(|v| v as i64));
        m::set_listener_stat(&mut tx, "release_group", &id, "listenbrainz", users, listens, now).await?;
    }
    // Other editions (ED-004).
    let group_credit = resolve_credit(&mut tx, &g.artist_credit, now).await?;
    for r in editions {
        let credit = match resolve_credit(&mut tx, &r.artist_credit, now).await? {
            Some(c) => c,
            None => match &group_credit {
                Some(c) => c.clone(),
                None => continue,
            },
        };
        let mut labels = Vec::new();
        for li in &r.label_info {
            let label_id = match &li.label {
                Some(l) if !l.id.is_empty() => Some(
                    m::upsert_mb_label(
                        &mut tx,
                        &MbLabel {
                            mbid: l.id.clone(),
                            name: l.name.clone(),
                            disambiguation: Some(l.disambiguation.clone()).filter(|s| !s.is_empty()),
                            kind: l.r#type.clone(),
                            country: l.country.clone(),
                            label_code: l.label_code.map(i64::from),
                        },
                        now,
                    )
                    .await?,
                ),
                _ => None,
            };
            labels.push((label_id, li.catalog_number.clone().filter(|c| !c.is_empty())));
        }
        let format = {
            let mut fs: Vec<String> = Vec::new();
            for medium in &r.media {
                fs.push(medium.format.clone().unwrap_or_else(|| "Unknown".into()));
            }
            (!fs.is_empty()).then(|| fs.join(" + "))
        };
        m::ensure_edition_stub(
            &mut tx,
            &m::EditionStub {
                mbid: r.id.clone(),
                release_group_id: id.clone(),
                title: r.title.clone(),
                disambiguation: Some(r.disambiguation.clone()).filter(|s| !s.is_empty()),
                status: r.status.clone(),
                date: r.date.clone().filter(|s| !s.is_empty()),
                country: r.country.clone().filter(|s| !s.is_empty()),
                barcode: r.barcode.clone().filter(|s| !s.is_empty()),
                format,
                track_count: r.media.iter().map(|x| i64::from(x.track_count)).sum(),
                artist_credit_id: credit,
                labels,
            },
            now,
        )
        .await?;
    }
    lib::refresh_release_group_summary(&mut tx, &id).await?;
    m::mark_release_group_fetched(&mut tx, &id, now).await?;
    tx.commit().await?;
    Ok(true)
}

async fn label(e: &Enricher, task: &EnrichTask, now: i64) -> Result<bool> {
    let l = mb::label(&e.md, &task.mbid).await?;
    let mut tx = e.db.begin().await?;
    let id = m::upsert_mb_label(
        &mut tx,
        &MbLabel {
            mbid: l.id.clone(),
            name: l.name.clone(),
            disambiguation: Some(l.disambiguation.clone()).filter(|s| !s.is_empty()),
            kind: l.r#type.clone(),
            country: l.country.clone(),
            label_code: l.label_code.map(i64::from),
        },
        now,
    )
    .await?;
    let mut links = vec![("musicbrainz".to_string(), format!("https://musicbrainz.org/label/{}", l.id))];
    links.extend(url_links(&l.relations));
    m::replace_links(&mut tx, "label", &id, "musicbrainz", &links).await?;
    m::mark_label_fetched(&mut tx, &id, now).await?;
    tx.commit().await?;
    Ok(true)
}

async fn place(e: &Enricher, task: &EnrichTask, now: i64) -> Result<bool> {
    let p = mb::place(&e.md, &task.mbid).await?;
    let mut tx = e.db.begin().await?;
    let id = m::upsert_place(
        &mut tx,
        &MbPlace {
            mbid: Some(p.id.clone()),
            discogs_id: None,
            name: p.name.clone(),
            kind: p.r#type.clone(),
            address: Some(p.address.clone()).filter(|s| !s.is_empty()),
            area: p.area.as_ref().map(|a| a.name.clone()),
            coordinates: p.coordinates.as_ref().and_then(|c| Some(format!("{},{}", c.latitude?, c.longitude?))),
            disambiguation: Some(p.disambiguation.clone()).filter(|s| !s.is_empty()),
            begin_date: p.life_span.as_ref().and_then(|l| l.begin.clone()),
            end_date: p.life_span.as_ref().and_then(|l| l.end.clone()),
        },
        "musicbrainz",
        now,
    )
    .await?;
    let mut links = vec![("musicbrainz".to_string(), format!("https://musicbrainz.org/place/{}", p.id))];
    links.extend(url_links(&p.relations));
    m::replace_links(&mut tx, "place", &id, "musicbrainz", &links).await?;
    m::mark_place_fetched(&mut tx, &id, now).await?;
    tx.commit().await?;
    Ok(true)
}

/// Marks an entity fetched without data (it vanished from MusicBrainz), so the queue moves on.
pub async fn give_up(db: &Db, task: &EnrichTask, now: i64) -> Result<()> {
    let mut tx = db.begin().await?;
    match task.entity_type.as_str() {
        "artist" => m::mark_artist_fetched(&mut tx, &task.id, now).await?,
        "release_group" => m::mark_release_group_fetched(&mut tx, &task.id, now).await?,
        "label" => m::mark_label_fetched(&mut tx, &task.id, now).await?,
        "place" => m::mark_place_fetched(&mut tx, &task.id, now).await?,
        _ => {}
    }
    tx.commit().await?;
    Ok(())
}
