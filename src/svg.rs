//! SVG output: one `<g data-layer="...">` per template layer, all in a single ink colour.

use std::fmt::Write;

use crate::template::{Guide, P2, Template};

/// Default line colour: non-photo blue, which disappears when scanned with the blue channel dropped.
pub const NON_PHOTO_BLUE: &str = "#6fc3ea";

/// Accept only `#rgb`, `#rrggbb` (and with alpha) so user input can't inject markup.
pub fn safe_ink(ink: &str) -> &str {
    let hex = ink.strip_prefix('#').unwrap_or("");
    if matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) { ink } else { NON_PHOTO_BLUE }
}

fn segs(s: &[[P2; 2]]) -> String {
    let mut d = String::with_capacity(s.len() * 24);
    for [a, b] in s {
        let _ = write!(d, "M{:.1} {:.1}L{:.1} {:.1}", a[0], a[1], b[0], b[1]);
    }
    d
}

fn loops(l: &[Vec<P2>]) -> String {
    let mut d = String::new();
    for lp in l {
        for (i, p) in lp.iter().enumerate() {
            let _ = write!(d, "{}{:.1} {:.1}", if i == 0 { 'M' } else { 'L' }, p[0], p[1]);
        }
        d.push('Z');
    }
    d
}

fn guides(g: &[Guide], w: usize, h: usize) -> String {
    let mut s = String::new();
    for gd in g {
        let _ = match *gd {
            Guide::Horizon { y0, y1 } => write!(
                s,
                r#"<line x1="0" y1="{y0:.1}" x2="{w}" y2="{y1:.1}" stroke-width="0.8" stroke-dasharray="10 4 2 4"/><text x="10" y="{:.1}" stroke="none">horizon · eye level</text>"#,
                y0 - 6.0
            ),
            Guide::HorizonOffPage { above } => write!(
                s,
                r#"<text x="10" y="{}" stroke="none">eye level is {} the page</text>"#,
                if above { 18 } else { h.saturating_sub(28) },
                if above { "above" } else { "below" }
            ),
            Guide::Vp { name, at: [x, y] } => write!(
                s,
                r#"<path d="M{:.1} {y:.1}h14M{x:.1} {:.1}v14" stroke-width="1.2"/><circle cx="{x:.1}" cy="{y:.1}" r="4" fill="none"/><text x="{:.1}" y="{:.1}" stroke="none">VP {name}</text>"#,
                x - 7.0, y - 7.0, x + 8.0, y - 8.0
            ),
            Guide::VpOffPage { name, edge: [x, y], angle, pages_away } => {
                let (dx, dy) = (angle.cos(), angle.sin());
                write!(
                    s,
                    r#"<g transform="translate({x:.1} {y:.1}) rotate({:.1})"><path d="M-12 0h12m-5 -4l5 4l-5 4" fill="none" stroke-width="1.2"/></g><text x="{:.1}" y="{:.1}" stroke="none">VP {name} {pages_away:.1}× off page</text>"#,
                    angle.to_degrees(),
                    x - if dx > 0.0 { 120.0 } else { -14.0 },
                    y + if dy > 0.0 { -8.0 } else { 16.0 }
                )
            }
        };
    }
    s
}

/// The complete SVG document. `background` adds a white rectangle (for files, not overlays).
pub fn render(t: &Template, ink: &str, background: bool) -> String {
    let ink = safe_ink(ink);
    let (w, h) = (t.w, t.h);
    let mut s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">"#);
    if background {
        let _ = write!(s, r##"<rect width="{w}" height="{h}" fill="#fff"/>"##);
    }
    let _ = write!(
        s,
        concat!(
            r#"<g data-layer="shadow"><path d="{}" fill="{ink}" fill-opacity="0.13" fill-rule="evenodd" stroke="{ink}" stroke-width="0.8" stroke-dasharray="1.5 2.5"/></g>"#,
            r#"<g data-layer="hidden"><path d="{}" fill="none" stroke="{ink}" stroke-width="0.7" stroke-dasharray="4 3" stroke-opacity="0.75"/></g>"#,
            r#"<g data-layer="contour"><path d="{}" fill="none" stroke="{ink}" stroke-width="0.6" stroke-opacity="0.8"/></g>"#,
            r#"<g data-layer="detail"><path d="{}" fill="none" stroke="{ink}" stroke-width="0.9"/></g>"#,
            r#"<g data-layer="visible"><path d="{}" fill="none" stroke="{ink}" stroke-width="1.3" stroke-linecap="round"/></g>"#,
            r#"<g data-layer="guide" font-family="system-ui,sans-serif" font-size="11" fill="{ink}" stroke="{ink}">{}</g>"#,
        ),
        loops(&t.shadow),
        segs(&t.hidden),
        segs(&t.contour),
        segs(&t.detail),
        segs(&t.visible),
        guides(&t.guides, w, h),
        ink = ink
    );
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_is_sanitised() {
        assert_eq!(safe_ink("#a3a3a3"), "#a3a3a3");
        assert_eq!(safe_ink("#fff"), "#fff");
        assert_eq!(safe_ink(r#"red"/><script>"#), NON_PHOTO_BLUE);
        assert_eq!(safe_ink("#12345"), NON_PHOTO_BLUE);
    }
}
