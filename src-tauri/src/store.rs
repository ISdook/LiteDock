//! Install plugins from a link: Stream Dock store (Mirabox Space) product pages,
//! Elgato Marketplace (through the in-app store window), GitHub repos/releases and
//! direct `.streamDeckPlugin` / `.zip` links.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MIRABOX_API: [&str; 2] = ["https://space.mirabox.net/interface", "https://space.key123.vip/interface"];
const MAX_SIZE: u64 = 400 * 1024 * 1024;

/// What a pasted link points at.
#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    /// A product on Mirabox Space (the Stream Dock store).
    Mirabox(String),
    /// A page on the Elgato Marketplace (needs an Elgato sign-in, so it opens in the store window).
    Elgato(String),
    /// A GitHub repository: use its latest release.
    GitHub { owner: String, repo: String },
    /// Anything else on http(s): download it directly.
    Direct(String),
}

pub fn classify(raw: &str) -> Result<Link, String> {
    let raw = raw.trim().trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>');
    if raw.chars().all(|c| c.is_ascii_digit()) && raw.len() >= 8 {
        return Ok(Link::Mirabox(raw.to_string()));
    }
    if let Some((_, id)) = parse_deeplink(raw) {
        return Ok(Link::Mirabox(id));
    }
    let url = url::Url::parse(raw).map_err(|_| "That doesn't look like a link.".to_string())?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("Only http(s) links are supported.".into());
    }
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let segs: Vec<&str> = url.path_segments().map(|s| s.filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let query = |k: &str| url.query_pairs().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.to_string());

    if host.ends_with("key123.vip") || host.ends_with("mirabox.com") || host.ends_with("mirabox.net") {
        if host.starts_with("cdn") {
            return Ok(Link::Direct(raw.to_string()));
        }
        let id = segs
            .iter()
            .position(|s| s.eq_ignore_ascii_case("product"))
            .and_then(|i| segs.get(i + 1).map(|s| s.to_string()))
            .or_else(|| query("productID"))
            .or_else(|| query("productId"))
            .or_else(|| query("id"));
        return match id {
            Some(id) if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()) => Ok(Link::Mirabox(id)),
            _ => Err("Open a plugin's page in the Stream Dock store and paste that link (it looks like …/product/2026…).".into()),
        };
    }
    if host.ends_with("elgato.com") && !host.starts_with("mp-cdn") {
        return Ok(Link::Elgato(raw.to_string()));
    }
    if host == "github.com" && segs.len() >= 2 {
        let is_asset = segs.len() >= 5 && segs[2] == "releases" && segs[3] == "download";
        let is_file = segs.len() >= 4 && (segs[2] == "raw" || segs[2] == "blob");
        if !is_asset && !is_file {
            return Ok(Link::GitHub { owner: segs[0].to_string(), repo: segs[1].trim_end_matches(".git").to_string() });
        }
        if segs[2] == "blob" {
            // A file view page → its raw download.
            let raw_url = format!("https://github.com/{}/{}/raw/{}", segs[0], segs[1], segs[3..].join("/"));
            return Ok(Link::Direct(raw_url));
        }
    }
    Ok(Link::Direct(raw.to_string()))
}

/// `StreamDock://?event=downloadStreamDockPlugin&token=…&productID=…` → (event, productID).
pub fn parse_deeplink(raw: &str) -> Option<(String, String)> {
    let lower = raw.to_ascii_lowercase();
    if !lower.starts_with("streamdock:") {
        return None;
    }
    let q = raw.split_once('?')?.1;
    let mut event = String::new();
    let mut id = String::new();
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = url::form_urlencoded::parse(format!("v={v}").as_bytes()).next().map(|(_, v)| v.to_string()).unwrap_or_default();
        match k.to_ascii_lowercase().as_str() {
            "event" => event = v,
            "productid" => id = v,
            _ => {}
        }
    }
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then_some((event, id))
}

/// One file to download and install.
#[derive(Debug, Clone)]
pub struct Item {
    pub name: String,
    pub url: String,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(120))
        .user_agent(concat!("LiteDock/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn net_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("the server answered {code}"),
        ureq::Error::Transport(t) => match t.kind() {
            ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed => "no connection — check your internet".into(),
            ureq::ErrorKind::Io => "the connection dropped".into(),
            _ => t.kind().to_string(),
        },
    }
}

fn get_json(url: &str) -> Result<serde_json::Value, String> {
    let r = agent().get(url).set("Accept", "application/json").call().map_err(|e| format!("Couldn't reach the store ({}).", net_err(e)))?;
    r.into_json().map_err(|_| "The store sent an answer LiteDock doesn't understand.".to_string())
}

#[derive(Debug)]
pub struct Product {
    pub name: String,
    pub price: f64,
    pub product_type: i64,
    pub download: String,
    pub depends: Vec<String>,
}

pub fn mirabox_product(id: &str) -> Result<Product, String> {
    let mut last = String::new();
    for base in MIRABOX_API {
        match get_json(&format!("{base}/user/productInfo/get/{id}")) {
            Ok(v) => return parse_product(id, &v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn parse_product(id: &str, v: &serde_json::Value) -> Result<Product, String> {
    let d = &v["data"];
    if !d.is_object() {
        return Err("That product wasn't found in the Stream Dock store.".into());
    }
    let num = |k: &str| d[k].as_f64().or_else(|| d[k].as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(0.0);
    // The price the store charges right now (a sale price when there is one).
    let price = if d["discountPrice"].is_null() { num("price") } else { num("discountPrice") };
    Ok(Product {
        name: d["name"].as_str().unwrap_or(id).to_string(),
        price,
        product_type: num("productType") as i64,
        download: d["download"].as_str().unwrap_or("").trim().to_string(),
        depends: d["frontPlugin"]
            .as_str()
            .unwrap_or("")
            .split([',', ';'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != id)
            .collect(),
    })
}

/// Product types that are Stream Deck SDK plugins (Stream Dock plugin, mKey plugin).
fn is_plugin_type(t: i64) -> bool {
    matches!(t, 1 | 6)
}

/// Resolve a Mirabox product (and the plugins it needs) to download links.
/// `entitled` is true when the store itself handed us the product (the user clicked
/// Get/Download inside the store window, so the site already checked it's free or owned).
/// The Stream Dock (Mirabox) store's own sites.
pub fn is_mirabox_host(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    ["key123.vip", "mirabox.net", "mirabox.com"].iter().any(|d| h == *d || h.ends_with(&format!(".{d}")))
}

/// Plugin stores whose downloads LiteDock installs without asking first.
pub fn is_trusted_store_host(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    is_mirabox_host(&h) || h == "elgato.com" || h.ends_with(".elgato.com")
}

pub fn resolve_mirabox(id: &str, entitled: bool) -> Result<Vec<Item>, String> {
    let p = mirabox_product(id)?;
    if !is_plugin_type(p.product_type) {
        return Err(format!("“{}” isn't a plugin (icons, scenes and backgrounds can't be installed from a link yet).", p.name));
    }
    if p.price > 0.0 && !entitled {
        return Err(format!(
            "“{}” is a paid plugin. Open it with “Browse Stream Dock store”, sign in, buy it there and press Download — LiteDock installs it from there.",
            p.name
        ));
    }
    if p.download.is_empty() {
        return Err(format!("The store didn't give a download for “{}”.", p.name));
    }
    let mut items = Vec::new();
    for dep in &p.depends {
        if let Ok(d) = mirabox_product(dep) {
            if is_plugin_type(d.product_type) && !d.download.is_empty() && (d.price <= 0.0 || entitled) {
                items.push(Item { name: d.name, url: d.download });
            }
        }
    }
    items.push(Item { name: p.name, url: p.download });
    Ok(items)
}

pub fn resolve_github(owner: &str, repo: &str) -> Result<Item, String> {
    let v = get_json(&format!("https://api.github.com/repos/{owner}/{repo}/releases/latest"))
        .map_err(|_| format!("No release found for {owner}/{repo}. Paste the link of the plugin file instead."))?;
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let score = |n: &str| {
        let n = n.to_ascii_lowercase();
        if n.ends_with(".streamdeckplugin") {
            3
        } else if n.ends_with(".sdplugin") || n.contains(".sdplugin") && n.ends_with(".zip") {
            2
        } else if n.ends_with(".zip") && !n.contains("source") {
            1
        } else {
            0
        }
    };
    let best = assets
        .iter()
        .filter_map(|a| Some((a["name"].as_str()?, a["browser_download_url"].as_str()?)))
        .filter(|(n, _)| score(n) > 0)
        .max_by_key(|(n, _)| score(n))
        .ok_or_else(|| format!("The latest release of {owner}/{repo} has no plugin file (.streamDeckPlugin)."))?;
    Ok(Item { name: best.0.to_string(), url: best.1.to_string() })
}

/// Download to a temp file and check it's a zip (all plugin packages are).
pub fn download(url: &str, dir: &Path) -> Result<PathBuf, String> {
    let r = agent().get(url).call().map_err(|e| format!("Download failed ({}).", net_err(e)))?;
    if let Some(len) = r.header("Content-Length").and_then(|l| l.parse::<u64>().ok()) {
        if len > MAX_SIZE {
            return Err("That file is too big to be a plugin.".into());
        }
    }
    let ctype = r.content_type().to_ascii_lowercase();
    let mut body = Vec::new();
    r.into_reader().take(MAX_SIZE).read_to_end(&mut body).map_err(|_| "Download failed (the connection dropped).".to_string())?;
    if !body.starts_with(b"PK\x03\x04") {
        if ctype.contains("html") {
            return Err("That link opens a web page, not a plugin file. Paste the plugin's download link, or use the store buttons.".into());
        }
        return Err("That link isn't a plugin package (.streamDeckPlugin / .zip).".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("dl-{}.zip", std::process::id() as u128 * 1_000_000 + now_nanos()));
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(path)
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() % 1_000_000).unwrap_or(0)
}

/// The script injected into the store window. Store "Get"/"Download" buttons call
/// `window.open("StreamDock://…")`; turn that into a navigation LiteDock can catch.
pub const STORE_SCRIPT: &str = r#"(function(){
  var open = window.open;
  window.open = function(u){
    try { var s = String(u); if (/^(streamdock|streamdeck|miraboxcraft|elgato[\w-]*):/i.test(s)) { location.href = s; return null; } } catch (e) {}
    return open.apply(window, arguments);
  };
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusts_only_store_hosts() {
        assert!(is_trusted_store_host("cdn.mirabox.net"));
        assert!(is_trusted_store_host("space.key123.vip"));
        assert!(is_trusted_store_host("marketplace.elgato.com"));
        assert!(is_trusted_store_host("Media.Elgato.com."));
        assert!(!is_trusted_store_host("elgato.com.evil.example"));
        assert!(!is_trusted_store_host("notmirabox.net"));
        assert!(!is_trusted_store_host("example.com"));
        assert!(is_mirabox_host("space.key123.vip"));
        assert!(!is_mirabox_host("marketplace.elgato.com"));
    }

    #[test]
    fn classifies_links() {
        assert_eq!(classify("https://space.key123.vip/product/20260520001318?lang=en").unwrap(), Link::Mirabox("20260520001318".into()));
        assert_eq!(classify(" 20260318002437 ").unwrap(), Link::Mirabox("20260318002437".into()));
        assert_eq!(
            classify("StreamDock://?event=downloadStreamDockPlugin&token=abc%2B%3D&productID=1794243538355271389").unwrap(),
            Link::Mirabox("1794243538355271389".into())
        );
        assert!(matches!(classify("https://space.key123.vip/StreamDock/plugins?lang=en"), Err(_)));
        assert_eq!(
            classify("https://cdn.mirabox.net/marketplace/streamDock/plugin/files/com.x.sdPlugin").unwrap(),
            Link::Direct("https://cdn.mirabox.net/marketplace/streamDock/plugin/files/com.x.sdPlugin".into())
        );
        assert!(matches!(classify("https://marketplace.elgato.com/product/fetcher-6b6b"), Ok(Link::Elgato(_))));
        assert_eq!(classify("https://github.com/foo/bar").unwrap(), Link::GitHub { owner: "foo".into(), repo: "bar".into() });
        assert_eq!(classify("https://github.com/foo/bar.git").unwrap(), Link::GitHub { owner: "foo".into(), repo: "bar".into() });
        assert!(matches!(classify("https://github.com/foo/bar/releases/download/v1/x.streamDeckPlugin"), Ok(Link::Direct(_))));
        assert_eq!(
            classify("https://github.com/foo/bar/blob/main/dist/x.streamDeckPlugin").unwrap(),
            Link::Direct("https://github.com/foo/bar/raw/main/dist/x.streamDeckPlugin".into())
        );
        assert!(classify("ftp://x/y").is_err());
        assert!(classify("hello").is_err());
    }

    #[test]
    fn parses_store_products() {
        // Trimmed answers from space.mirabox.net/interface/user/productInfo/get/<id>.
        let free: serde_json::Value = serde_json::from_str(r#"{"code":200,"data":{"id":"20260318002437","name":"Discord plug-ins","price":0,"discountPrice":0,"productType":6,"frontPlugin":"","download":"https://cdn.mirabox.net/marketplace/streamDock/plugin/files/com.hotspot.streamdock.discord.sdPlugin"}}"#).unwrap();
        let p = parse_product("20260318002437", &free).unwrap();
        assert_eq!((p.name.as_str(), p.price, p.product_type), ("Discord plug-ins", 0.0, 6));
        assert!(p.download.ends_with("discord.sdPlugin") && p.depends.is_empty());
        let paid: serde_json::Value = serde_json::from_str(r#"{"data":{"name":"Pro","price":2.99,"discountPrice":2.99,"productType":1,"frontPlugin":"111, 222","download":""}}"#).unwrap();
        let p = parse_product("9", &paid).unwrap();
        assert_eq!(p.price, 2.99);
        assert_eq!(p.depends, vec!["111", "222"]);
        assert!(parse_product("1", &serde_json::json!({"code":500,"data":null})).is_err());
    }

    #[test]
    fn parses_deeplinks() {
        let (ev, id) = parse_deeplink("StreamDock://?event=getStreamDockPlugin&token=U2Fs&productID=20260318002437").unwrap();
        assert_eq!((ev.as_str(), id.as_str()), ("getStreamDockPlugin", "20260318002437"));
        assert!(parse_deeplink("https://x/?productID=1").is_none());
        assert!(parse_deeplink("streamdock://?event=x&productID=../../a").is_none());
    }
}
