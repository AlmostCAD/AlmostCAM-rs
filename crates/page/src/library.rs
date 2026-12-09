//! The fitting library's page choices and rules: which tiles show (the search with each tile's
//! aliases, the SHOW buttons, the family buttons, the favourites row), the tile size and the
//! favourites kept beside the jobs (the classic `passes`, `matchesFitQ`, `mkTile`, `toggleFav`
//! and `setFitDensity`), and each tile's baked icon.

use crate::catalog::{self, Tile};
use crate::catalog_find::{FIND, ICONS};
use almostcam_labels::stores;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The family buttons: (the group's name, the button's word), the classic `FAMS`.
pub const FAMILIES: [(&str, &str); 15] = [
    ("ALL", "ALL"),
    ("STRAIGHT & STOCK", "STRT"),
    ("TRANSITIONS & OFFSETS", "TRANS"),
    ("RECT ELBOWS", "ELBOW"),
    ("SQ-TO-ROUND", "SQ2R"),
    ("TAPS & COLLARS", "TAPS"),
    ("BRANCHES", "BRANCH"),
    ("ROUND", "ROUND"),
    ("CAPS & PANELS", "CAPS"),
    ("CURBS & ADAPTERS", "CURBS"),
    ("BOXES & PLENUMS", "BOXES"),
    ("HOODS & COWLS", "HOODS"),
    ("DAMPERS & SPECIALS", "DAMPER"),
    ("FLAT OVAL", "OVAL"),
    ("CUSTOM", "CUST"),
];

/// The SHOW buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    All,
    Cut,
    Est,
    Fav,
}

impl Show {
    pub const EACH: [Show; 4] = [Show::All, Show::Cut, Show::Est, Show::Fav];
    pub fn label(self) -> &'static str {
        match self {
            Show::All => "ALL",
            Show::Cut => "CUT-READY",
            Show::Est => "EST",
            Show::Fav => "FAVS",
        }
    }
}

/// The tiles' size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    S,
    M,
    L,
}

impl Density {
    pub const EACH: [Density; 3] = [Density::S, Density::M, Density::L];
    pub fn key(self) -> &'static str {
        match self {
            Density::S => "S",
            Density::M => "M",
            Density::L => "L",
        }
    }
    pub fn from_key(k: &str) -> Option<Density> {
        Self::EACH.into_iter().find(|d| d.key() == k)
    }
    /// The tiles across (the classic `fitCols`).
    pub fn cols(self) -> usize {
        match self {
            Density::S => 4,
            Density::M => 3,
            Density::L => 2,
        }
    }
    /// The icon's width in points (the classic `fitIconW`).
    pub fn icon_w(self) -> f32 {
        match self {
            Density::S => 34.0,
            Density::M => 44.0,
            Density::L => 58.0,
        }
    }
    pub fn aria(self) -> &'static str {
        match self {
            Density::S => "Small tiles",
            Density::M => "Medium tiles",
            Density::L => "Large tiles",
        }
    }
}

/// What the library shows and keeps.
#[derive(Debug, Clone)]
pub struct Lib {
    /// The family button pressed (a group's name, or `ALL`).
    pub fam: &'static str,
    pub show: Show,
    pub density: Density,
    pub favs: Vec<String>,
    prefs: Option<PathBuf>,
}

impl Default for Lib {
    fn default() -> Self {
        Self {
            fam: "ALL",
            show: Show::All,
            density: Density::M,
            favs: Vec::new(),
            prefs: None,
        }
    }
}

impl Lib {
    /// The library with the favourites and tile size kept in the page's choices file in `root`.
    pub fn load(root: &Path) -> Self {
        let p = stores::prefs(root);
        let mut l = Self {
            prefs: Some(root.to_path_buf()),
            ..Self::default()
        };
        if let Some(a) = p.get("favs").and_then(Value::as_array) {
            l.favs = a.iter().filter_map(|v| v.as_str().map(String::from)).collect();
        }
        if let Some(d) = p.get("fit_density").and_then(Value::as_str).and_then(Density::from_key) {
            l.density = d;
        }
        l
    }

    fn save(&self, key: &str, value: &Value) {
        if let Some(root) = &self.prefs {
            let _ = stores::save_pref(root, key, value);
        }
    }

    pub fn is_fav(&self, name: &str) -> bool {
        self.favs.iter().any(|n| n == name)
    }

    /// Adds the fitting to the favourites or takes it out; true when it is one now.
    pub fn toggle_fav(&mut self, name: &str) -> bool {
        let on = !self.is_fav(name);
        if on {
            self.favs.push(name.to_string());
        } else {
            self.favs.retain(|n| n != name);
        }
        self.save("favs", &json!(self.favs));
        on
    }

    pub fn set_density(&mut self, d: Density) {
        self.density = d;
        self.save("fit_density", &json!(d.key()));
    }

    /// The tile's name, group, tip or one of its aliases holds the search (already lower case).
    pub fn matches_q(t: &Tile, q: &str) -> bool {
        if q.is_empty() || t.name.to_lowercase().contains(q) || t.cat.to_lowercase().contains(q) {
            return true;
        }
        let Some(f) = find_of(t.name) else { return false };
        (!f.tip.is_empty() && f.tip.to_lowercase().contains(q))
            || f.aka.iter().any(|a| a.to_lowercase().contains(q))
    }

    /// The classic `passes`: the search, the family and the SHOW button.
    pub fn passes(&self, t: &Tile, q: &str) -> bool {
        Self::matches_q(t, q)
            && (self.fam == "ALL" || t.cat == self.fam)
            && match self.show {
                Show::All => true,
                Show::Cut => !t.est,
                Show::Est => t.est,
                Show::Fav => self.is_fav(t.name),
            }
    }

    /// The groups of tiles shown, in the library's order; with nothing narrowing it a FAVORITES
    /// group comes first when there are favourites.
    pub fn rows(&self, q: &str) -> Vec<(String, Vec<&'static Tile>)> {
        let mut out: Vec<(String, Vec<&'static Tile>)> = Vec::new();
        for t in in_order() {
            if !self.passes(t, q) {
                continue;
            }
            match out.iter_mut().find(|g| g.0 == t.cat) {
                Some(g) => g.1.push(t),
                None => out.push((t.cat.to_string(), vec![t])),
            }
        }
        if self.show == Show::All && self.fam == "ALL" && q.is_empty() {
            let favs: Vec<&'static Tile> = in_order().filter(|t| self.is_fav(t.name)).collect();
            if !favs.is_empty() {
                out.insert(0, ("FAVORITES".to_string(), favs));
            }
        }
        out
    }
}

/// Every tile in the classic registry's order (the order the library lists them in).
pub fn in_order() -> impl Iterator<Item = &'static Tile> {
    FIND.iter().filter_map(|r| catalog::tile_of(r.0))
}

/// A tile's search words and icon key.
pub struct Found {
    pub name: &'static str,
    pub cat: &'static str,
    pub tip: &'static str,
    pub aka: &'static [&'static str],
    pub icon: &'static str,
}

pub fn find_of(name: &str) -> Option<Found> {
    FIND.iter().find(|r| r.0 == name).map(|r| Found {
        name: r.0,
        cat: r.1,
        tip: r.2,
        aka: r.3,
        icon: r.4,
    })
}

/// The tile's hover words: its tip, and for an EST tile what that means.
pub fn tile_tip(name: &str) -> String {
    let tip = find_of(name).map(|f| f.tip).unwrap_or("");
    if catalog::tile_of(name).is_some_and(|t| t.est) {
        format!("{tip} \u{b7} pattern is display-grade until this fitting is built")
    } else {
        tip.to_string()
    }
}

/// One baked icon part: its fill (red, green, blue) and its polygons in the 72 by 72 box.
pub type IconPart = ([u8; 3], Vec<Vec<[f32; 2]>>);

fn parse_icon(d: &str) -> Vec<Vec<[f32; 2]>> {
    d.split('M')
        .filter(|s| !s.is_empty())
        .map(|sub| {
            sub.trim_end_matches('Z')
                .split('L')
                .filter_map(|p| {
                    let (x, y) = p.split_once(',')?;
                    Some([x.parse().ok()?, y.parse().ok()?])
                })
                .collect()
        })
        .collect()
}

fn hex3(s: &str) -> [u8; 3] {
    let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x808080);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// The icon of a tile (by name), as polygons to fill in the order they are baked.
pub fn icon_of(name: &str) -> Option<&'static [IconPart]> {
    static CACHE: OnceLock<HashMap<&'static str, Vec<IconPart>>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        ICONS
            .iter()
            .map(|(k, parts)| (*k, parts.iter().map(|(f, d)| (hex3(f), parse_icon(d))).collect()))
            .collect()
    });
    map.get(find_of(name)?.icon).map(Vec::as_slice)
}
