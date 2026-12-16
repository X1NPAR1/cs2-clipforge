//! HLTV match data for the broadcast HUD. The user pastes the match link; the page opens in a
//! normal in-app browser window (the user passes any Cloudflare check themselves — nothing is
//! bypassed). A script reads team names/logos and player nicks/countries/photos from the page
//! and hands them back by navigating to a reserved URL, which the app intercepts.

use crate::meta::{self, MatchMeta};
use clipforge_domain::{Side, SteamId};
use serde::Deserialize;
use std::path::Path;

pub const RESULT_HOST: &str = "clipforge-result.invalid";

/// Runs in the HLTV page; retries until the lineups are on the page.
pub const SCRIPT: &str = r#"
(function () {
  if (location.hostname.indexOf('hltv.org') < 0) return;
  var tries = 0;
  function abs(u) { try { return new URL(u, location.href).href; } catch (e) { return ''; } }
  // Images can only be read from inside the page (the image CDN refuses outside requests),
  // so each is fetched here, scaled down on a canvas and sent as a PNG data URL.
  function shrink(url, size) {
    return new Promise(function (res) {
      if (!url) return res('');
      var im = new Image();
      im.crossOrigin = 'anonymous';
      im.onload = function () {
        try {
          var s = Math.min(1, size / Math.max(im.naturalWidth, im.naturalHeight));
          var c = document.createElement('canvas');
          c.width = Math.max(1, Math.round(im.naturalWidth * s));
          c.height = Math.max(1, Math.round(im.naturalHeight * s));
          c.getContext('2d').drawImage(im, 0, 0, c.width, c.height);
          res(c.toDataURL('image/png'));
        } catch (e) { res(''); }
      };
      im.onerror = function () { res(''); };
      im.src = url;
    });
  }
  function grab() {
    var out = { teams: [] };
    var lineups = document.querySelectorAll('.lineups .lineup');
    lineups.forEach(function (l) {
      var nameEl = l.querySelector('.box-headline .text-ellipsis') || l.querySelector('.box-headline a');
      var logoEl = l.querySelector('.box-headline img.logo') || l.querySelector('img.logo');
      var team = { name: nameEl ? nameEl.textContent.trim() : '', logo: logoEl ? abs(logoEl.getAttribute('src')) : '', players: [] };
      var cells = l.querySelectorAll('td.player');
      var photos = [].slice.call(l.querySelectorAll('img.player-photo, img.player-picture')).map(function (i) { return abs(i.getAttribute('src')); });
      var idx = 0;
      cells.forEach(function (c) {
        var nick = c.querySelector('.text-ellipsis');
        var flag = c.querySelector('img.flag');
        var pic = c.querySelector('img.player-picture');
        if (!nick || !nick.textContent.trim()) return;
        var photoUrl = pic ? abs(pic.getAttribute('src')) : (photos[idx] || '');
        idx++;
        var cc = '';
        if (flag) {
          var m = (flag.getAttribute('src') || '').match(/\/([A-Za-z]{2})\.gif/);
          if (m) cc = m[1].toLowerCase();
        }
        team.players.push({ nick: nick.textContent.trim(), country: cc, country_name: flag ? (flag.getAttribute('title') || '') : '', photo: photoUrl });
      });
      if (team.name) out.teams.push(team);
    });
    // Fallback for logos: the big team boxes at the top of the match page.
    if (out.teams.length === 2) {
      ['.team1-gradient', '.team2-gradient'].forEach(function (sel, i) {
        var img = document.querySelector(sel + ' img.logo');
        if (img && !out.teams[i].logo) out.teams[i].logo = abs(img.getAttribute('src'));
      });
    }
    return out;
  }
  function tick() {
    tries++;
    var d = grab();
    var ok = d.teams.length >= 2 && d.teams.every(function (t) { return t.players.length >= 5; });
    if (ok || tries > 120) {
      var jobs = [];
      d.teams.forEach(function (t) {
        jobs.push(shrink(t.logo, 192).then(function (u) { t.logo_data = u; }));
        t.players.forEach(function (p) { jobs.push(shrink(p.photo, 220).then(function (u) { p.photo_data = u; })); });
      });
      Promise.all(jobs).then(function () {
        location.href = 'https://__HOST__/r#' + encodeURIComponent(JSON.stringify(d));
      });
      return;
    }
    setTimeout(tick, 1000);
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', function () { setTimeout(tick, 800); });
  else setTimeout(tick, 800);
})();
"#;

#[derive(Debug, Deserialize)]
pub struct HPlayer {
    pub nick: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub photo: String,
    /// PNG data URL read inside the page.
    #[serde(default)]
    pub photo_data: String,
}

#[derive(Debug, Deserialize)]
pub struct HTeam {
    pub name: String,
    #[serde(default)]
    pub logo: String,
    #[serde(default)]
    pub logo_data: String,
    #[serde(default)]
    pub players: Vec<HPlayer>,
}

#[derive(Debug, Deserialize)]
pub struct HResult {
    #[serde(default)]
    pub teams: Vec<HTeam>,
}

pub fn valid_match_url(u: &str) -> bool {
    reqwest::Url::parse(u).is_ok_and(|u| u.scheme() == "https" && matches!(u.host_str(), Some("www.hltv.org") | Some("hltv.org")) && u.path().starts_with("/matches/"))
}

fn image_host_ok(u: &str) -> bool {
    reqwest::Url::parse(u).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with("hltv.org")))
}

/// Bytes of a `data:image/...;base64,` URL.
fn data_url(u: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let b64 = u.strip_prefix("data:image/")?.split_once(";base64,")?.1;
    let v = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    (v.len() < 4_000_000).then_some(v)
}

fn fetch(u: &str) -> Option<Vec<u8>> {
    if !image_host_ok(u) {
        return None;
    }
    let c = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .ok()?;
    let b = c.get(u).header("Referer", "https://www.hltv.org/").send().ok()?.error_for_status().ok()?.bytes().ok()?;
    (b.len() < 4_000_000).then(|| b.to_vec())
}

/// Matches HLTV players to the demo and stores names, countries, photos and logos.
pub fn apply(app_data: &Path, match_id: &str, players: &[(SteamId, String, Option<Side>)], team_ct_start: &str, team_t_start: &str, r: &HResult) -> MatchMeta {
    let mut m = meta::load(app_data, match_id);
    m.source = "hltv".into();
    let dir = app_data.join("meta");
    let _ = std::fs::create_dir_all(dir.join("logos"));
    let _ = std::fs::create_dir_all(dir.join("photos"));
    for team in &r.teams {
        let mut sides = vec![];
        for hp in &team.players {
            let n = meta::norm(&hp.nick);
            let found = players.iter().find(|(_, name, _)| meta::norm(name) == n).or_else(|| players.iter().find(|(_, name, _)| {
                let d = meta::norm(name);
                !n.is_empty() && (d.contains(&n) || n.contains(&d)) && d.len() >= 3
            }));
            let Some((sid, _, side)) = found else { continue };
            sides.push(*side);
            m.names.insert(sid.to_string(), hp.nick.clone());
            let cc = if hp.country.len() == 2 { Some(hp.country.clone()) } else { meta::code_for_country(&hp.country_name) };
            if let Some(cc) = cc {
                m.countries.insert(sid.to_string(), cc);
            }
            if let Some(bytes) = data_url(&hp.photo_data).or_else(|| (!hp.photo.is_empty()).then(|| fetch(&hp.photo)).flatten()) {
                if meta::decode_logo(&bytes, 64).is_some() {
                    let f = format!("{sid}.img");
                    if std::fs::write(dir.join("photos").join(&f), &bytes).is_ok() {
                        m.photos.insert(sid.to_string(), f);
                    }
                }
            }
        }
        // The demo team this HLTV team is: by its players' starting side, else by name.
        let ct = sides.iter().filter(|s| **s == Some(Side::Ct)).count();
        let t = sides.iter().filter(|s| **s == Some(Side::T)).count();
        let demo_team = if ct > t {
            team_ct_start.to_string()
        } else if t > ct {
            team_t_start.to_string()
        } else if meta::norm(team_ct_start) == meta::norm(&team.name) {
            team_ct_start.to_string()
        } else {
            team_t_start.to_string()
        };
        if let Some(bytes) = data_url(&team.logo_data).or_else(|| (!team.logo.is_empty()).then(|| fetch(&team.logo)).flatten()) {
            if meta::decode_logo(&bytes, 64).is_some() {
                let f = format!("{}.img", meta::norm(&demo_team));
                if std::fs::write(dir.join("logos").join(&f), &bytes).is_ok() {
                    m.logos.insert(demo_team.clone(), f);
                }
            }
        }
    }
    let _ = meta::save(app_data, match_id, &m);
    m
}
