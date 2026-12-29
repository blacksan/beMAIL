//! CalDAV: finding the calendars, listing and fetching events, changing them.

use super::http::{Http, Response, Url, status_error};
use crate::api::{Error, Result};

const DAV: &str = "DAV:";
const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
const APPLE: &str = "http://apple.com/ns/ical/";
const CS: &str = "http://calendarserver.org/ns/";
const BATCH: usize = 50;
const MAX_EVENTS: usize = 20_000;

/// One `response` of a multistatus; only what was answered with success.
#[derive(Debug, Default)]
pub struct Entry {
    /// As given.
    pub href: String,
    /// The response's own status, if it has one.
    pub status: Option<u16>,
    pub name: String,
    pub collection: bool,
    pub calendar: bool,
    /// Which components it holds; empty if it does not say.
    pub components: Vec<String>,
    /// `None` if it does not say.
    pub privileges: Option<Vec<String>>,
    pub colour: String,
    pub ctag: String,
    pub sync_token: String,
    pub etag: String,
    pub data: String,
    pub principal: String,
    pub home: String,
    pub addresses: Vec<String>,
}

fn status_of(line: &str) -> Option<u16> {
    line.split_whitespace().nth(1)?.parse().ok()
}

pub fn parse_multistatus(body: &[u8]) -> Result<Vec<Entry>> {
    let fail = || Error::Server("the calendar's answer could not be read".into());
    let text = String::from_utf8_lossy(body);
    let document = roxmltree::Document::parse(text.trim_start_matches('\u{feff}').trim_start())
        .map_err(|_| fail())?;
    let root = document.root_element();
    if !root.has_tag_name((DAV, "multistatus")) {
        return Err(fail());
    }
    type Node<'a, 'b> = roxmltree::Node<'a, 'b>;
    fn child<'a, 'b>(n: Node<'a, 'b>, ns: &str, name: &str) -> Option<Node<'a, 'b>> {
        n.children().find(|c| c.has_tag_name((ns, name)))
    }
    let text_of = |n: Node<'_, '_>| -> String {
        n.descendants()
            .filter(|d| d.is_text())
            .filter_map(|d| d.text())
            .collect::<String>()
    };
    let href_in = |n: Node<'_, '_>| {
        child(n, DAV, "href")
            .map(|h| text_of(h).trim().to_owned())
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for response in root
        .children()
        .filter(|c| c.has_tag_name((DAV, "response")))
        .take(MAX_EVENTS)
    {
        let mut entry = Entry {
            href: href_in(response),
            status: child(response, DAV, "status").and_then(|s| status_of(&text_of(s))),
            ..Entry::default()
        };
        for propstat in response
            .children()
            .filter(|c| c.has_tag_name((DAV, "propstat")))
        {
            let ok = child(propstat, DAV, "status")
                .and_then(|s| status_of(&text_of(s)))
                .is_none_or(|s| (200..300).contains(&s));
            let Some(prop) = child(propstat, DAV, "prop").filter(|_| ok) else {
                continue;
            };
            for p in prop.children().filter(Node::is_element) {
                let value = || text_of(p).trim().to_owned();
                match (p.tag_name().namespace().unwrap_or(""), p.tag_name().name()) {
                    (DAV, "displayname") => entry.name = value(),
                    (DAV, "resourcetype") => {
                        entry.collection = child(p, DAV, "collection").is_some();
                        entry.calendar = child(p, CALDAV, "calendar").is_some();
                    }
                    (CALDAV, "supported-calendar-component-set") => {
                        entry.components = p
                            .children()
                            .filter_map(|c| c.attribute("name"))
                            .map(str::to_ascii_uppercase)
                            .collect();
                    }
                    (DAV, "current-user-privilege-set") => {
                        entry.privileges = Some(
                            p.children()
                                .filter(|c| c.has_tag_name((DAV, "privilege")))
                                .flat_map(|c| c.children().filter(Node::is_element))
                                .map(|c| c.tag_name().name().to_owned())
                                .collect(),
                        );
                    }
                    (APPLE, "calendar-color") => entry.colour = value(),
                    (CS, "getctag") => entry.ctag = value(),
                    (DAV, "sync-token") => entry.sync_token = value(),
                    (DAV, "getetag") => entry.etag = value(),
                    (CALDAV, "calendar-data") => entry.data = text_of(p),
                    (DAV, "current-user-principal") => entry.principal = href_in(p),
                    (CALDAV, "calendar-home-set") => entry.home = href_in(p),
                    (CALDAV, "calendar-user-address-set") => {
                        entry.addresses = p
                            .children()
                            .filter(|c| c.has_tag_name((DAV, "href")))
                            .map(|h| text_of(h).trim().to_owned())
                            .take(100)
                            .collect();
                    }
                    _ => {}
                }
            }
        }
        out.push(entry);
    }
    Ok(out)
}

/// Percent-decoded, so that the ways of writing one path compare equal.
pub fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) if bytes[i] == b'%' => {
                out.push(b);
                i += 3;
            }
            _ => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A decoded path ready for a request.
pub fn encode(path: &str) -> String {
    path.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~/@!$&'()*+,;=:".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The stored form of an `href`: the address it names, its path decoded.
pub fn canonical(base: &Url, href: &str) -> Option<String> {
    let url = base.join(href)?;
    let origin = url.with_path("");
    Some(format!(
        "{}{}",
        origin.text().trim_end_matches('/'),
        decode(&url.path)
    ))
}

/// Back from the stored form.
pub fn url_of(stored: &str) -> Option<Url> {
    let rest = stored.strip_prefix("https://")?;
    let at = rest.find('/')?;
    let origin = Url::parse(&format!("https://{}", &rest[..at]))?;
    Some(origin.with_path(&encode(&rest[at..])))
}

fn propfind(http: &mut Http<'_>, url: &Url, depth: &str, props: &str) -> Result<(Response, Url)> {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <d:propfind xmlns:d=\"DAV:\" xmlns:c=\"{CALDAV}\" xmlns:a=\"{APPLE}\" xmlns:s=\"{CS}\">\
         <d:prop>{props}</d:prop></d:propfind>"
    );
    http.send(
        "PROPFIND",
        url,
        &[
            ("Depth", depth),
            ("Content-Type", "application/xml; charset=utf-8"),
        ],
        &body,
    )
}

fn multistatus(answer: (Response, Url)) -> Result<(Vec<Entry>, Url)> {
    let (response, url) = answer;
    if response.status != 207 {
        return Err(status_error(response.status));
    }
    Ok((parse_multistatus(&response.body)?, url))
}

/// Where an account's calendars are.
pub struct Home {
    pub url: Url,
    /// The user's own `mailto:` addresses, without the scheme.
    pub addresses: Vec<String>,
}

const WHO: &str = "<d:current-user-principal/><c:calendar-home-set/><d:resourcetype/>\
                   <c:calendar-user-address-set/>";

/// Follows one starting place to the calendar home. `None`: nothing of the sort there.
fn follow(http: &mut Http<'_>, start: &Url) -> Result<Option<Home>> {
    let answer = propfind(http, start, "0", WHO)?;
    if answer.0.status == 401 {
        return Err(Error::Auth);
    }
    if answer.0.status != 207 {
        return match answer.0.status {
            429 | 500..=599 => Err(status_error(answer.0.status)),
            _ => Ok(None),
        };
    }
    let Ok((entries, mut url)) = multistatus(answer) else {
        return Ok(None);
    };
    let Some(mut entry) = entries.into_iter().next() else {
        return Ok(None);
    };
    if entry.home.is_empty() {
        let Some(principal) = url
            .join(&entry.principal)
            .filter(|_| !entry.principal.is_empty())
        else {
            return Ok(None);
        };
        let (entries, at) = match multistatus(propfind(http, &principal, "0", WHO)?) {
            Ok(found) => found,
            Err(Error::NotFound | Error::Server(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let Some(found) = entries.into_iter().next() else {
            return Ok(None);
        };
        (entry, url) = (found, at);
    }
    let Some(home) = url.join(&entry.home).filter(|_| !entry.home.is_empty()) else {
        return Ok(None);
    };
    let addresses = entry
        .addresses
        .iter()
        .filter_map(|a| {
            let email = super::event::email_of(a);
            (!email.is_empty()).then(|| decode(&email))
        })
        .collect();
    Ok(Some(Home {
        url: home,
        addresses,
    }))
}

fn hidden(e: Error) -> Result<Option<Home>> {
    match e {
        // A redirect elsewhere or an answer that is not CalDAV: try the next place.
        Error::Server(t) if !t.contains("(429)") && !t.contains("problem") => Ok(None),
        Error::NotFound => Ok(None),
        e => Err(e),
    }
}

/// The places to look, in order. `manual` is an address given by hand.
pub fn discover(
    http: &mut Http<'_>,
    origin: &Url,
    email: &str,
    manual: bool,
) -> Result<Option<Home>> {
    let user = format!("/dav/{}/", encode(email));
    let places = if manual {
        vec![origin.clone(), origin.with_path("/.well-known/caldav")]
    } else {
        vec![
            origin.with_path("/.well-known/caldav"),
            origin.with_path(&user),
            origin.with_path("/"),
        ]
    };
    for place in &places {
        match follow(http, place) {
            Ok(Some(home)) => return Ok(Some(home)),
            Ok(None) => {}
            Err(e) => {
                hidden(e)?;
            }
        }
    }
    // A server without principals: the user's folder may hold calendars itself, and an
    // address given by hand may be one.
    let fallback = if manual {
        origin.clone()
    } else {
        origin.with_path(&user)
    };
    match calendars(http, &fallback) {
        Ok(found) if !found.is_empty() => Ok(Some(Home {
            url: fallback,
            addresses: Vec::new(),
        })),
        Ok(_) => Ok(None),
        Err(e) => hidden(e),
    }
}

#[derive(Debug)]
pub struct Collection {
    /// Canonical.
    pub href: String,
    pub name: String,
    pub colour: Option<u32>,
    pub writable: bool,
    /// Changes when anything in it does; empty if the server offers nothing.
    pub tag: String,
}

/// `#RRGGBB` or `#RRGGBBAA`.
fn colour(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    u32::from_str_radix(hex.get(..6)?, 16).ok()
}

/// The calendars at `home` that hold events.
pub fn calendars(http: &mut Http<'_>, home: &Url) -> Result<Vec<Collection>> {
    let props = "<d:resourcetype/><d:displayname/><c:supported-calendar-component-set/>\
                 <d:current-user-privilege-set/><a:calendar-color/><s:getctag/><d:sync-token/>";
    let (entries, url) = multistatus(propfind(http, home, "1", props)?)?;
    let mut out = Vec::new();
    for entry in entries.into_iter().take(200) {
        let events = entry.components.is_empty() || entry.components.iter().any(|c| c == "VEVENT");
        if !entry.calendar || !events {
            continue;
        }
        let Some(mut href) = canonical(&url, &entry.href) else {
            continue;
        };
        if !href.ends_with('/') {
            href.push('/');
        }
        let writable = entry.privileges.as_ref().is_none_or(|p| {
            p.iter()
                .any(|p| matches!(p.as_str(), "all" | "write" | "write-content" | "bind"))
        });
        let name = if entry.name.is_empty() {
            href.trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned()
        } else {
            entry.name
        };
        let tag = if entry.ctag.is_empty() {
            entry.sync_token
        } else {
            entry.ctag
        };
        out.push(Collection {
            href,
            name,
            colour: colour(&entry.colour),
            writable,
            tag,
        });
    }
    Ok(out)
}

fn report(http: &mut Http<'_>, url: &Url, depth: &str, body: &str) -> Result<(Vec<Entry>, Url)> {
    let body = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>{body}");
    multistatus(http.send(
        "REPORT",
        url,
        &[
            ("Depth", depth),
            ("Content-Type", "application/xml; charset=utf-8"),
        ],
        &body,
    )?)
}

/// `(href, etag)` of the events between two `YYYYMMDDTHHMMSSZ` times.
pub fn list(
    http: &mut Http<'_>,
    calendar: &Url,
    start: &str,
    end: &str,
) -> Result<Vec<(String, String)>> {
    let query = format!(
        "<c:calendar-query xmlns:d=\"DAV:\" xmlns:c=\"{CALDAV}\">\
         <d:prop><d:getetag/></d:prop><c:filter><c:comp-filter name=\"VCALENDAR\">\
         <c:comp-filter name=\"VEVENT\"><c:time-range start=\"{start}\" end=\"{end}\"/>\
         </c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"
    );
    let (entries, url) = match report(http, calendar, "1", &query) {
        Ok(found) => found,
        // A server that will not filter is asked for everything.
        Err(Error::Server(_)) => multistatus(propfind(
            http,
            calendar,
            "1",
            "<d:getetag/><d:resourcetype/>",
        )?)?,
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        if entry.collection || entry.status.is_some_and(|s| s >= 300) || entry.etag.is_empty() {
            continue;
        }
        if let Some(href) = canonical(&url, &entry.href) {
            out.push((href, entry.etag));
        }
    }
    Ok(out)
}

pub struct Fetched {
    pub href: String,
    pub etag: String,
    /// `None`: it is gone.
    pub data: Option<String>,
}

/// The events named, in batches. Ones the server leaves out are not returned.
pub fn multiget(http: &mut Http<'_>, calendar: &Url, hrefs: &[String]) -> Result<Vec<Fetched>> {
    let mut out = Vec::new();
    for batch in hrefs.chunks(BATCH) {
        let mut query = format!(
            "<c:calendar-multiget xmlns:d=\"DAV:\" xmlns:c=\"{CALDAV}\">\
             <d:prop><d:getetag/><c:calendar-data/></d:prop>"
        );
        for href in batch {
            if let Some(url) = url_of(href) {
                let path = url.path.replace('&', "&amp;").replace('<', "&lt;");
                query.push_str(&format!("<d:href>{path}</d:href>"));
            }
        }
        query.push_str("</c:calendar-multiget>");
        let (entries, url) = report(http, calendar, "1", &query)?;
        for entry in entries {
            let Some(href) = canonical(&url, &entry.href) else {
                continue;
            };
            if entry.status == Some(404) {
                out.push(Fetched {
                    href,
                    etag: String::new(),
                    data: None,
                });
            } else if !entry.data.is_empty() {
                out.push(Fetched {
                    href,
                    etag: entry.etag,
                    data: Some(entry.data),
                });
            }
        }
    }
    Ok(out)
}

/// The event and its tag as the server has them now; `None` if it has none.
pub fn get(http: &mut Http<'_>, url: &Url) -> Result<Option<(String, String)>> {
    let (response, _) = http.send("GET", url, &[], "")?;
    match response.status {
        200 => {
            let etag = response.header("etag").unwrap_or_default().to_owned();
            Ok(Some((
                String::from_utf8_lossy(&response.body).into_owned(),
                etag,
            )))
        }
        404 | 410 => Ok(None),
        status => Err(status_error(status)),
    }
}

pub enum Put {
    /// With the new tag, if the server said.
    Done(Option<String>),
    /// What we based it on is not what the server has.
    Changed,
    Refused(Error),
}

/// Creates the event (`base` of `None`) or replaces the version tagged `base`.
pub fn put(http: &mut Http<'_>, url: &Url, data: &str, base: Option<&str>) -> Result<Put> {
    let condition = match base {
        None => ("If-None-Match", "*"),
        Some(tag) => ("If-Match", tag),
    };
    let headers = [("Content-Type", "text/calendar; charset=utf-8"), condition];
    let (response, _) = http.send("PUT", url, &headers, data)?;
    Ok(match response.status {
        200 | 201 | 204 => {
            // A weak tag cannot be used with `If-Match`.
            let tag = response.header("etag").filter(|t| !t.starts_with("W/"));
            Put::Done(tag.map(str::to_owned))
        }
        412 => Put::Changed,
        404 | 410 if base.is_some() => Put::Changed,
        status => refused(status)?,
    })
}

/// A "no" that will not change by itself; other troubles are errors, to try again.
fn refused(status: u16) -> Result<Put> {
    match status {
        400 | 403 | 405 | 409 | 413 | 415 | 507 => Ok(Put::Refused(status_error(status))),
        status => Err(status_error(status)),
    }
}

pub fn delete(http: &mut Http<'_>, url: &Url, base: &str) -> Result<Put> {
    let headers: &[(&str, &str)] = if base.is_empty() {
        &[]
    } else {
        &[("If-Match", base)]
    };
    let (response, _) = http.send("DELETE", url, headers, "")?;
    Ok(match response.status {
        200 | 202 | 204 | 404 | 410 => Put::Done(None),
        412 => Put::Changed,
        status => refused(status)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_multistatus_keeps_only_what_succeeded() {
        let entries = parse_multistatus(
            br#"<?xml version="1.0"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
            <D:response><D:href>/dav/a%40b.test/Calendar/</D:href>
              <D:propstat><D:status>HTTP/1.1 200 OK</D:status><D:prop>
                <D:displayname>Work &amp; travel</D:displayname>
                <D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
              </D:prop></D:propstat>
              <D:propstat><D:prop><D:getetag>"no"</D:getetag></D:prop>
                <D:status>HTTP/1.1 404 Not Found</D:status></D:propstat>
            </D:response></D:multistatus>"#,
        )
        .unwrap();
        assert_eq!(entries[0].name, "Work & travel");
        assert!(entries[0].calendar && entries[0].etag.is_empty());
        assert!(parse_multistatus(b"<html/>").is_err());
        assert!(parse_multistatus(b"<!DOCTYPE x [<!ENTITY a \"b\">]><x>&a;</x>").is_err());
    }

    #[test]
    fn hrefs_compare_however_written() {
        let base = Url::parse("https://mail.example.test/dav/").unwrap();
        let a = canonical(&base, "/dav/a%40b.test/Calendar/x%20y.ics").unwrap();
        let b = canonical(
            &base,
            "https://mail.example.test/dav/a@b.test/Calendar/x y.ics",
        )
        .unwrap();
        assert_eq!(a, b);
        assert_eq!(url_of(&a).unwrap().path, "/dav/a@b.test/Calendar/x%20y.ics");
    }
}
