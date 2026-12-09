//! NW.js domain model: `package.json` `window`/`chromium-args` config
//! and the security-relevant flag surface.
//!
//! NW.js apps configure the BrowserWindow via the top-level `window`
//! object in package.json (`title`, `width`, `height`, `icon`,
//! `position`, `resizable`, `fullscreen`, `frame`, `show`, `webview`),
//! runtime flags via `chromium-args` (string or array), and Node
//! integration via `node-remote` (deprecated) — the modern secure
//! default keeps `nodeIntegration`/`nodeRemote` OFF and uses
//! `nw.Window.get()` + preload scripts.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

/// Parsed `window` object from package.json.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WindowConfig {
    /// Window title.
    pub title: Option<String>,
    /// Width/height in DIP.
    pub width: Option<u32>,
    /// See width.
    pub height: Option<u32>,
    /// `position` as (x, y) — `center` becomes None+flag.
    pub position: Option<(i32, i32)>,
    /// Center on screen.
    pub center: bool,
    /// Window icon path.
    pub icon: Option<String>,
    /// Resizable flag (default true).
    pub resizable: Option<bool>,
    /// Fullscreen flag.
    pub fullscreen: Option<bool>,
    /// Show window frame/chrome.
    pub frame: Option<bool>,
    /// Show on creation (default true).
    pub show: Option<bool>,
    /// Allow `window.open` to create webviews.
    pub webview: Option<bool>,
    /// Toolbar visibility.
    pub toolbar: Option<bool>,
    /// Min width/height.
    pub min_width: Option<u32>,
    /// See min_width.
    pub min_height: Option<u32>,
    /// Always-on-top.
    pub always_on_top: Option<bool>,
    /// Kiosk mode.
    pub kiosk: Option<bool>,
}

/// Whole NW.js manifest view.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NwManifest {
    /// `main` HTML/JS entry.
    pub main: Option<String>,
    /// `name`, `version`.
    pub name: Option<String>,
    pub version: Option<String>,
    /// `window` config.
    pub window: WindowConfig,
    /// `chromium-args` normalized to a list.
    pub chromium_args: Vec<String>,
    /// `node-remote` flag (insecure legacy).
    pub node_remote: bool,
    /// `webkit`/`chrome` runtime flags of interest.
    pub inject_js_start: Option<String>,
    /// `inject_js_end`.
    pub inject_js_end: Option<String>,
}

// ---------- tiny JSON (same subset as needed) ----------

/// Minimal JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(BTreeMap<String, J>),
}

pub fn parse_json(text: &str) -> Option<J> {
    let b = text.as_bytes();
    let mut p = P { b, i: 0 };
    p.ws();
    let v = p.value()?;
    p.ws();
    Some(v)
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn value(&mut self) -> Option<J> {
        self.ws();
        match self.peek()? {
            b'{' => self.obj(),
            b'[' => self.arr(),
            b'"' => self.string().map(J::Str),
            b't' => self.lit(b"true", J::Bool(true)),
            b'f' => self.lit(b"false", J::Bool(false)),
            b'n' => self.lit(b"null", J::Null),
            _ => self.num(),
        }
    }
    fn lit(&mut self, s: &[u8], v: J) -> Option<J> {
        if self.b[self.i..].starts_with(s) {
            self.i += s.len();
            Some(v)
        } else {
            None
        }
    }
    fn num(&mut self) -> Option<J> {
        let start = self.i;
        while self.i < self.b.len()
            && matches!(
                self.b[self.i],
                b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'
            )
        {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[start..self.i])
            .ok()?
            .parse()
            .ok()
            .map(J::Num)
    }
    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            let cp = u32::from_str_radix(hex, 16).ok()?;
                            self.i += 4;
                            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                        }
                        o => out.push(o as char),
                    }
                }
                _ => out.push(c as char),
            }
        }
        None
    }
    fn obj(&mut self) -> Option<J> {
        self.i += 1;
        let mut map = BTreeMap::new();
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Some(J::Obj(map));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            if self.peek()? != b':' {
                return None;
            }
            self.i += 1;
            let v = self.value()?;
            map.insert(k, v);
            self.ws();
            match self.peek()? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(J::Obj(map));
                }
                _ => return None,
            }
        }
    }
    fn arr(&mut self) -> Option<J> {
        self.i += 1;
        let mut items = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Some(J::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.ws();
            match self.peek()? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(J::Arr(items));
                }
                _ => return None,
            }
        }
    }
}

fn get<'a>(j: &'a J, k: &str) -> Option<&'a J> {
    match j {
        J::Obj(m) => m.get(k),
        _ => None,
    }
}
fn s(j: Option<&J>) -> Option<String> {
    match j {
        Some(J::Str(v)) => Some(v.clone()),
        _ => None,
    }
}
fn b(j: Option<&J>) -> Option<bool> {
    match j {
        Some(J::Bool(v)) => Some(*v),
        _ => None,
    }
}
fn n(j: Option<&J>) -> Option<f64> {
    match j {
        Some(J::Num(v)) => Some(*v),
        _ => None,
    }
}

/// Parse an NW.js package.json.
pub fn manifest(text: &str) -> Option<NwManifest> {
    let j = parse_json(text)?;
    let mut m = NwManifest {
        main: s(get(&j, "main")),
        name: s(get(&j, "name")),
        version: s(get(&j, "version")),
        node_remote: b(get(&j, "node-remote")).unwrap_or(false),
        inject_js_start: s(get(&j, "inject_js_start")),
        inject_js_end: s(get(&j, "inject_js_end")),
        ..Default::default()
    };
    // chromium-args: string (split on spaces, honoring quotes) or array
    m.chromium_args = match get(&j, "chromium-args") {
        Some(J::Str(v)) => split_args(v),
        Some(J::Arr(items)) => items.iter().filter_map(|i| s(Some(i))).collect(),
        _ => Vec::new(),
    };
    if let Some(w) = get(&j, "window") {
        let wc = &mut m.window;
        wc.title = s(get(w, "title"));
        wc.width = n(get(w, "width")).map(|v| v as u32);
        wc.height = n(get(w, "height")).map(|v| v as u32);
        wc.icon = s(get(w, "icon"));
        wc.resizable = b(get(w, "resizable"));
        wc.fullscreen = b(get(w, "fullscreen"));
        wc.frame = b(get(w, "frame"));
        wc.show = b(get(w, "show"));
        wc.webview = b(get(w, "webview"));
        wc.toolbar = b(get(w, "toolbar"));
        wc.min_width = n(get(w, "min_width")).map(|v| v as u32);
        wc.min_height = n(get(w, "min_height")).map(|v| v as u32);
        wc.always_on_top = b(get(w, "always_on_top"));
        wc.kiosk = b(get(w, "kiosk"));
        wc.center = b(get(w, "center")).unwrap_or(false);
        wc.position = match get(w, "position") {
            Some(J::Str(p)) if p == "center" => {
                wc.center = true;
                None
            }
            Some(J::Arr(items)) if items.len() == 2 => {
                let x = n(items.first())? as i32;
                let y = n(items.get(1))? as i32;
                Some((x, y))
            }
            _ => None,
        };
    }
    Some(m)
}

/// Split a chromium-args string respecting double quotes.
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for c in s.chars() {
        match c {
            '"' => in_q = !in_q,
            c if c.is_whitespace() && !in_q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Security audit of the manifest — returns warnings (empty = clean).
pub fn security_warnings(m: &NwManifest) -> Vec<String> {
    let mut w = Vec::new();
    if m.node_remote {
        w.push("node-remote enabled: remote pages can require() Node modules".into());
    }
    for arg in &m.chromium_args {
        if arg.contains("disable-web-security") {
            w.push(format!("chromium-args disables web security: {arg}"));
        }
        if arg.contains("allow-running-insecure") {
            w.push(format!("chromium-args allows insecure content: {arg}"));
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    const PKG: &str = r#"{
        "name": "nwapp",
        "version": "0.1.0",
        "main": "index.html",
        "window": {
            "title": "NW App",
            "width": 1024, "height": 768,
            "position": [100, 50],
            "resizable": true, "fullscreen": false,
            "show": false, "frame": true
        },
        "chromium-args": "--disable-gpu --force-device-scale-factor=2"
    }"#;

    #[test]
    fn parses_window_config() {
        let m = manifest(PKG).unwrap();
        assert_eq!(m.name.as_deref(), Some("nwapp"));
        assert_eq!(m.main.as_deref(), Some("index.html"));
        assert_eq!(m.window.title.as_deref(), Some("NW App"));
        assert_eq!(m.window.width, Some(1024));
        assert_eq!(m.window.position, Some((100, 50)));
        assert_eq!(m.window.show, Some(false));
        assert_eq!(
            m.chromium_args,
            vec!["--disable-gpu", "--force-device-scale-factor=2"]
        );
        assert!(security_warnings(&m).is_empty());
    }

    #[test]
    fn center_position() {
        let m = manifest(r#"{"window":{"position":"center"}}"#).unwrap();
        assert!(m.window.center);
        assert_eq!(m.window.position, None);
    }

    #[test]
    fn security_flags() {
        let m =
            manifest(r#"{"node-remote":true,"chromium-args":"--disable-web-security"}"#).unwrap();
        let w = security_warnings(&m);
        assert_eq!(w.len(), 2);
        assert!(m.node_remote);
    }

    #[test]
    fn quoted_args() {
        assert_eq!(
            split_args(r#"--flag="a b" --other"#),
            vec!["--flag=a b", "--other"]
        );
    }
}
