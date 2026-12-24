//! Finding free sounds on the internet. Runs the computer's own `curl`, which both systems have.

use crate::media::quiet;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub title: String,
    pub by: String,
    pub secs: f64,
    /// Where to download it.
    pub url: String,
    /// Credit to paste, empty when none is needed.
    pub credit: String,
    pub site: &'static str,
}

pub(crate) fn curl() -> std::process::Command {
    let mut c = quiet(if cfg!(windows) { "curl.exe" } else { "curl" });
    // -g: an address is used as it is, whatever brackets it has.
    c.args(["-sS", "-g", "-L", "--proto", "=https", "--proto-redir", "=https", "--max-time", "25", "-A", "edithelp/0.1"]);
    c
}

fn get(url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let mut c = curl();
    c.args(["-G", url]);
    for (k, v) in query { c.arg("--data-urlencode").arg(format!("{k}={v}")); }
    let out = c.output().map_err(|_| "Couldn't reach the internet.".to_owned())?;
    if !out.status.success() { return Err("Couldn't reach the internet. Check the connection and try again.".into()); }
    serde_json::from_slice(&out.stdout).map_err(|_| BUSY.to_owned())
}

const BUSY: &str = "The free sound library is busy. Try again in a minute, or use the built-in sounds.";

/// Licences that allow videos that earn money, and changes. Everything else is hidden.
fn credit(licence: &str, title: &str, by: &str, page: &str) -> Option<String> {
    let l = licence.to_lowercase().replace(' ', "-");
    if l.contains("nc") || l.contains("nd") || l.contains("sa") || l.contains("sampling") { return None; }
    if l.contains("cc0") || l.contains("zero") || l == "pdm" || l.contains("public-domain") { return Some(String::new()); }
    if l.starts_with("by") || l.starts_with("cc-by") || l.contains("/by/") || l.contains("attribution") {
        return Some(format!("\"{title}\" by {by}, CC BY, {page}"));
    }
    None
}

fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c { '<' => tag = true, '>' => tag = false, c if !tag => out.push(c), _ => {} }
    }
    out.trim().to_owned()
}

pub fn read_openverse(v: &Value) -> Result<Vec<Found>, String> {
    let Some(list) = v["results"].as_array() else { return Err(BUSY.into()) };
    Ok(list.iter().filter_map(|r| {
        let (title, by) = (r["title"].as_str()?.to_owned(), r["creator"].as_str().unwrap_or("Unknown").to_owned());
        Some(Found {
            credit: credit(r["license"].as_str()?, &title, &by, r["foreign_landing_url"].as_str().unwrap_or(""))?,
            secs: r["duration"].as_f64().unwrap_or(0.0) / 1000.0,
            url: r["url"].as_str()?.to_owned(), title, by, site: "Openverse",
        })
    }).collect())
}

pub fn read_commons(v: &Value) -> Result<Vec<Found>, String> {
    if v["error"].is_object() { return Err(BUSY.into()); }
    let Some(pages) = v["query"]["pages"].as_object() else { return Ok(Vec::new()) };
    let mut pages: Vec<&Value> = pages.values().collect();
    pages.sort_by_key(|p| p["index"].as_i64().unwrap_or(i64::MAX));
    Ok(pages.iter().filter_map(|p| {
        let i = &p["imageinfo"][0];
        let mime = i["mime"].as_str()?;
        if !(mime.starts_with("audio/") || mime == "application/ogg") { return None; }
        let name = p["title"].as_str()?.trim_start_matches("File:");
        // Dictionaries of spoken words, not sounds.
        if name.starts_with("LL-Q") { return None; }
        let title = name.rsplit_once('.').map_or(name, |n| n.0).replace('_', " ");
        let by = plain(i["extmetadata"]["Artist"]["value"].as_str().unwrap_or("Unknown"));
        Some(Found {
            credit: credit(i["extmetadata"]["LicenseShortName"]["value"].as_str()?, &title, &by, i["descriptionurl"].as_str().unwrap_or(""))?,
            secs: i["duration"].as_f64().unwrap_or(0.0),
            url: i["url"].as_str()?.to_owned(), title, by, site: "Wikimedia",
        })
    }).collect())
}

pub fn read_freesound(v: &Value) -> Result<Vec<Found>, String> {
    let Some(list) = v["results"].as_array() else { return Err("Freesound didn't accept the key. Check it in Settings.".into()) };
    Ok(list.iter().filter_map(|r| {
        let (title, by) = (r["name"].as_str()?.to_owned(), r["username"].as_str().unwrap_or("Unknown").to_owned());
        Some(Found {
            credit: credit(r["license"].as_str()?, &title, &by, r["url"].as_str().unwrap_or(""))?,
            secs: r["duration"].as_f64().unwrap_or(0.0),
            url: r["previews"]["preview-hq-mp3"].as_str()?.to_owned(), title, by, site: "Freesound",
        })
    }).collect())
}

/// Ask every library at once. An error only when none of them answered.
pub fn search(words: &str, freesound_key: &str) -> Result<Vec<Found>, String> {
    let (a, b, c) = std::thread::scope(|s| {
        let open = s.spawn(|| get("https://api.openverse.org/v1/audio/", &[("q", words), ("license", "cc0,pdm,by"), ("page_size", "20")]).and_then(|v| read_openverse(&v)));
        let wiki = s.spawn(|| {
            let q = format!("filetype:audio {words}");
            get("https://commons.wikimedia.org/w/api.php", &[
                ("action", "query"), ("format", "json"), ("generator", "search"), ("gsrsearch", &q), ("gsrnamespace", "6"), ("gsrlimit", "30"),
                ("prop", "imageinfo"), ("iiprop", "url|size|mime|extmetadata"), ("iiextmetadatafilter", "LicenseShortName|Artist"),
            ]).and_then(|v| read_commons(&v))
        });
        let free = (!freesound_key.is_empty()).then(|| s.spawn(|| get("https://freesound.org/apiv2/search/text/", &[
            ("query", words), ("fields", "name,username,license,url,duration,previews"), ("page_size", "30"), ("filter", "duration:[0.2 TO 60]"), ("token", freesound_key),
        ]).and_then(|v| read_freesound(&v))));
        let no = || Err(BUSY.to_owned());
        (free.map(|f| f.join().unwrap_or_else(|_| no())), open.join().unwrap_or_else(|_| no()), wiki.join().unwrap_or_else(|_| no()))
    });
    let mut all = Vec::new();
    let mut error = None;
    for r in [a.unwrap_or_else(|| Ok(Vec::new())), b, c] {
        match r { Ok(v) => all.extend(v), Err(e) => error = error.or(Some(e)) }
    }
    // Short sounds are what people want between clips.
    all.sort_by_key(|f| f.secs > 20.0);
    match error { Some(e) if all.is_empty() => Err(e), _ => Ok(all) }
}

/// Fetch one sound into `folder`. Refuses anything that isn't a sound FFmpeg can read.
pub fn download(f: &Found, folder: &Path) -> Result<(PathBuf, f64), String> {
    // Addresses come from the libraries, and anything else could be read as a setting for curl.
    if !f.url.starts_with("https://") { return Err("That sound couldn't be downloaded. Try another one.".into()); }
    std::fs::create_dir_all(folder).map_err(|_| "Couldn't save the sound.".to_owned())?;
    let mut id = 0xcbf2_9ce4_8422_2325u64;
    for b in f.url.bytes() { id = (id ^ u64::from(b)).wrapping_mul(0x100_0000_01b3); }
    let ext = [".mp3", ".ogg", ".wav", ".flac", ".opus", ".m4a"].into_iter().find(|e| f.url.to_lowercase().contains(e)).unwrap_or(".mp3");
    let to = folder.join(format!("{id:016x}{ext}"));
    if !to.is_file() {
        let tmp = to.with_extension("part");
        let ok = curl().args(["-f", "--max-filesize", "60000000", "-o"]).arg(&tmp).arg(&f.url).status().is_ok_and(|s| s.success());
        if !ok { let _ = std::fs::remove_file(&tmp); return Err("That sound couldn't be downloaded. Try another one.".into()); }
        std::fs::rename(&tmp, &to).map_err(|_| "Couldn't save the sound.".to_owned())?;
    }
    match crate::media::probe(&to) {
        Ok(i) if i.has_audio => Ok((to, i.len)),
        _ => { let _ = std::fs::remove_file(&to); Err("That file isn't a sound that works here. Try another one.".into()) }
    }
}

/// Free libraries to look through by hand; downloads can be dropped onto the timeline.
pub const SITES: &[(&str, &str)] = &[
    ("BigSoundBank", "https://bigsoundbank.com/search?q="),
    ("Pixabay", "https://pixabay.com/sound-effects/search/"),
    ("YouTube Audio Library", "https://studio.youtube.com/channel/UC/music"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_sounds_safe_to_use_are_offered_with_their_credit() {
        let r = |l: &str| json!({"title": "Laugh", "creator": "Ann", "license": l, "duration": 2500, "url": "https://x/a.mp3", "foreign_landing_url": "https://x/a"});
        let v = json!({"results": [r("cc0"), r("by"), r("by-nc"), r("by-sa"), r("by-nd")]});
        let f = read_openverse(&v).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].credit.as_str(), f[0].secs), ("", 2.5));
        assert_eq!(f[1].credit, "\"Laugh\" by Ann, CC BY, https://x/a");
    }

    #[test]
    fn only_safe_addresses_are_downloaded() {
        let folder = std::env::temp_dir().join(format!("edithelp-sounds-{}", std::process::id()));
        for url in ["-o/tmp/x", "http://x/a.mp3", "file:///etc/hosts", ""] {
            assert!(download(&Found { title: String::new(), by: String::new(), secs: 1.0, url: url.into(), credit: String::new(), site: "" }, &folder).is_err());
        }
        assert!(!folder.exists(), "curl was never started");
    }

    #[test]
    fn a_busy_library_is_a_sentence_not_an_empty_list() {
        assert!(read_openverse(&json!({"detail": "Request was throttled."})).is_err());
        assert!(read_commons(&json!({"error": {"code": "cirrussearch-too-busy-error"}})).is_err());
    }

    #[test]
    fn commons_answers_are_read_and_spoken_words_are_skipped() {
        let page = |n: i64, title: &str, l: &str| json!({"index": n, "title": title, "imageinfo": [{"mime": "audio/wav", "duration": 1.1, "url": "https://x/s.wav", "descriptionurl": "https://x/p", "extmetadata": {"LicenseShortName": {"value": l}, "Artist": {"value": "<a href='x'>Jo S</a>"}}}]});
        let v = json!({"query": {"pages": {"1": page(2, "File:Big_scream.wav", "CC BY 4.0"), "2": page(1, "File:LL-Q188 (deu)-x-lachen.wav", "CC0"), "3": page(3, "File:Ahh.wav", "CC BY-SA 4.0")}}});
        let f = read_commons(&v).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].title.as_str(), f[0].by.as_str()), ("Big scream", "Jo S"));
    }
}
