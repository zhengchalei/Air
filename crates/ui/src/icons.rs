//! Crisp vector icons, heraldic ranked tier emblems and skeleton placeholders
//! rendered directly with GPUI's `canvas` + `PathBuilder`.
//!
//! Drawing icons as scalable vector paths avoids Windows font fallback
//! mismatches (uneven Unicode symbol metrics across DPIs) and keeps emblems
//! sharp on every display without external asset files.

use gpui::{
    Bounds, Div, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Rgba, StrokeOptions, Window, canvas, div, point,
    prelude::*, px,
};

use crate::theme::{Theme, with_alpha};

/// Built-in UI icon set (drawn on a 16×16 logical viewBox, scaled to `size`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Home,
    Search,
    Live,
    Mini,
    Claim,
    Settings,
    Min,
    Max,
    Close,
    Refresh,
    Copy,
    Check,
    Download,
    Play,
    Ban,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    Theme,
    Star,
    StarFilled,
    Filter,
    Trash,
    Sparkles,
    Shield,
    Clipboard,
}

fn stroke_opts(width: f32) -> PathStyle {
    PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    })
}

/// Helper mapping normalized `(0..16, 0..16)` icon coordinates into `bounds`.
struct IconCtx {
    ox: f32,
    oy: f32,
    scale: f32,
}

impl IconCtx {
    fn new(bounds: Bounds<Pixels>) -> Self {
        let w = bounds.size.width.as_f32();
        let h = bounds.size.height.as_f32();
        let side = w.min(h);
        Self {
            ox: bounds.origin.x.as_f32() + (w - side) * 0.5,
            oy: bounds.origin.y.as_f32() + (h - side) * 0.5,
            scale: side / 16.0,
        }
    }

    fn pt(&self, x: f32, y: f32) -> gpui::Point<Pixels> {
        point(px(self.ox + x * self.scale), px(self.oy + y * self.scale))
    }

    fn stroke(&self, width: f32) -> PathBuilder {
        PathBuilder::stroke(px((width * self.scale).max(1.0)))
            .with_style(stroke_opts((width * self.scale).max(1.0)))
    }

    fn paint(&self, b: PathBuilder, color: Rgba, window: &mut Window) {
        if let Ok(path) = b.build() {
            window.paint_path(path, color);
        }
    }

    fn polyline(&self, pts: &[(f32, f32)], closed: bool, width: f32, color: Rgba, window: &mut Window) {
        if pts.is_empty() {
            return;
        }
        let mut b = self.stroke(width);
        b.move_to(self.pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            b.line_to(self.pt(x, y));
        }
        if closed {
            b.close();
        }
        self.paint(b, color, window);
    }

    fn fill_poly(&self, pts: &[(f32, f32)], color: Rgba, window: &mut Window) {
        if pts.len() < 3 {
            return;
        }
        let mut b = PathBuilder::fill();
        b.move_to(self.pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            b.line_to(self.pt(x, y));
        }
        b.close();
        self.paint(b, color, window);
    }

    fn circle(&self, cx: f32, cy: f32, r: f32, width: f32, color: Rgba, window: &mut Window) {
        let segs = 20usize;
        let mut b = self.stroke(width);
        for i in 0..=segs {
            let angle = std::f32::consts::TAU * (i as f32 / segs as f32);
            let p = self.pt(cx + r * angle.cos(), cy + r * angle.sin());
            if i == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
        b.close();
        self.paint(b, color, window);
    }

    fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Rgba, window: &mut Window) {
        let segs = 16usize;
        let mut b = PathBuilder::fill();
        for i in 0..segs {
            let angle = std::f32::consts::TAU * (i as f32 / segs as f32);
            let p = self.pt(cx + r * angle.cos(), cy + r * angle.sin());
            if i == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
        b.close();
        self.paint(b, color, window);
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, width: f32, color: Rgba, window: &mut Window) {
        self.polyline(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true, width, color, window);
    }
}

fn paint_icon(kind: Icon, bounds: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    let c = IconCtx::new(bounds);
    let sw = 1.55;
    match kind {
        Icon::Home => {
            // Trophy / Crest bar chart home icon (clean dashboard house)
            c.polyline(&[(2.5, 7.6), (8.0, 2.6), (13.5, 7.6)], false, sw, color, window);
            c.polyline(&[(4.0, 6.6), (4.0, 13.4), (12.0, 13.4), (12.0, 6.6)], false, sw, color, window);
            c.polyline(&[(6.8, 13.4), (6.8, 9.6), (9.2, 9.6), (9.2, 13.4)], false, sw, color, window);
        }
        Icon::Search => {
            c.circle(7.1, 7.1, 4.3, sw, color, window);
            c.polyline(&[(10.4, 10.4), (13.6, 13.6)], false, sw, color, window);
        }
        Icon::Live => {
            // Radar / Live match activity pulse
            c.polyline(
                &[(1.8, 8.2), (4.6, 8.2), (6.4, 3.6), (9.6, 12.6), (11.4, 8.2), (14.2, 8.2)],
                false,
                sw,
                color,
                window,
            );
        }
        Icon::Mini => {
            // Docked side panel
            c.rect(2.2, 2.8, 11.6, 10.4, sw, color, window);
            c.polyline(&[(9.8, 2.8), (9.8, 13.2)], false, sw, color, window);
            c.polyline(&[(11.4, 6.2), (12.4, 6.2)], false, sw, color, window);
            c.polyline(&[(11.4, 8.8), (12.4, 8.8)], false, sw, color, window);
        }
        Icon::Claim => {
            // Gift box
            c.rect(2.6, 6.4, 10.8, 2.6, sw, color, window);
            c.polyline(&[(3.6, 9.0), (3.6, 13.6), (12.4, 13.6), (12.4, 9.0)], false, sw, color, window);
            c.polyline(&[(8.0, 6.4), (8.0, 13.6)], false, sw, color, window);
            c.polyline(&[(8.0, 6.4), (5.3, 4.4), (6.0, 2.8), (8.0, 4.8), (10.0, 2.8), (10.7, 4.4), (8.0, 6.4)], false, 1.35, color, window);
        }
        Icon::Settings => {
            // Sliders (cleaner and more modern than jagged gear at 16px)
            c.polyline(&[(2.4, 4.4), (13.6, 4.4)], false, sw, color, window);
            c.polyline(&[(2.4, 8.0), (13.6, 8.0)], false, sw, color, window);
            c.polyline(&[(2.4, 11.6), (13.6, 11.6)], false, sw, color, window);
            c.fill_circle(5.6, 4.4, 1.65, color, window);
            c.fill_circle(10.6, 8.0, 1.65, color, window);
            c.fill_circle(6.8, 11.6, 1.65, color, window);
        }
        Icon::Min => {
            c.polyline(&[(3.2, 8.0), (12.8, 8.0)], false, 1.35, color, window);
        }
        Icon::Max => {
            c.rect(3.6, 3.6, 8.8, 8.8, 1.35, color, window);
        }
        Icon::Close => {
            c.polyline(&[(3.8, 3.8), (12.2, 12.2)], false, 1.45, color, window);
            c.polyline(&[(12.2, 3.8), (3.8, 12.2)], false, 1.45, color, window);
        }
        Icon::Refresh => {
            // Circular arrow arc (~290 deg)
            let mut b = c.stroke(sw);
            let segs = 16usize;
            for i in 0..=segs {
                let t = i as f32 / segs as f32;
                let angle = -0.35 + t * 5.05;
                let p = c.pt(8.0 + 4.8 * angle.cos(), 8.0 + 4.8 * angle.sin());
                if i == 0 {
                    b.move_to(p);
                } else {
                    b.line_to(p);
                }
            }
            c.paint(b, color, window);
            c.polyline(&[(10.4, 3.4), (12.9, 6.2), (10.0, 6.6)], false, sw, color, window);
        }
        Icon::Copy => {
            c.rect(5.6, 5.6, 7.6, 7.8, 1.4, color, window);
            c.polyline(&[(3.6, 10.4), (2.8, 10.4), (2.8, 2.8), (10.4, 2.8), (10.4, 3.6)], false, 1.4, color, window);
        }
        Icon::Check => {
            c.polyline(&[(3.0, 8.4), (6.5, 11.9), (13.2, 4.4)], false, 1.75, color, window);
        }
        Icon::Download => {
            c.polyline(&[(8.0, 2.8), (8.0, 10.4)], false, sw, color, window);
            c.polyline(&[(4.8, 7.6), (8.0, 10.8), (11.2, 7.6)], false, sw, color, window);
            c.polyline(&[(3.0, 13.0), (13.0, 13.0)], false, sw, color, window);
        }
        Icon::Play => {
            c.fill_poly(&[(5.0, 3.4), (13.0, 8.0), (5.0, 12.6)], color, window);
        }
        Icon::Ban => {
            c.circle(8.0, 8.0, 5.2, sw, color, window);
            c.polyline(&[(4.4, 4.4), (11.6, 11.6)], false, sw, color, window);
        }
        Icon::ChevronDown => {
            c.polyline(&[(4.0, 6.0), (8.0, 10.2), (12.0, 6.0)], false, sw, color, window);
        }
        Icon::ChevronUp => {
            c.polyline(&[(4.0, 10.0), (8.0, 5.8), (12.0, 10.0)], false, sw, color, window);
        }
        Icon::ChevronLeft => {
            c.polyline(&[(10.0, 4.0), (5.8, 8.0), (10.0, 12.0)], false, sw, color, window);
        }
        Icon::ChevronRight => {
            c.polyline(&[(6.0, 4.0), (10.2, 8.0), (6.0, 12.0)], false, sw, color, window);
        }
        Icon::Theme => {
            // Half-filled contrast circle
            c.circle(8.0, 8.0, 5.2, sw, color, window);
            let mut b = PathBuilder::fill();
            let segs = 12usize;
            for i in 0..=segs {
                let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / segs as f32);
                let p = c.pt(8.0 + 4.8 * angle.cos(), 8.0 + 4.8 * angle.sin());
                if i == 0 {
                    b.move_to(p);
                } else {
                    b.line_to(p);
                }
            }
            b.close();
            c.paint(b, color, window);
        }
        Icon::Star | Icon::StarFilled => {
            let mut pts: [(f32, f32); 10] = [(0.0, 0.0); 10];
            for (i, slot) in pts.iter_mut().enumerate() {
                let r = if i % 2 == 0 { 5.7 } else { 2.5 };
                let angle = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                *slot = (8.0 + r * angle.cos(), 8.2 + r * angle.sin());
            }
            if kind == Icon::StarFilled {
                c.fill_poly(&pts, color, window);
            } else {
                c.polyline(&pts, true, 1.4, color, window);
            }
        }
        Icon::Filter => {
            c.polyline(&[(2.4, 3.4), (13.6, 3.4), (9.4, 8.4), (9.4, 12.8), (6.6, 11.4), (6.6, 8.4)], true, 1.4, color, window);
        }
        Icon::Trash => {
            c.polyline(&[(3.0, 4.4), (13.0, 4.4)], false, sw, color, window);
            c.polyline(&[(6.0, 4.4), (6.4, 2.8), (9.6, 2.8), (10.0, 4.4)], false, sw, color, window);
            c.polyline(&[(4.4, 4.4), (4.9, 13.2), (11.1, 13.2), (11.6, 4.4)], false, sw, color, window);
        }
        Icon::Sparkles => {
            c.fill_poly(&[(8.0, 1.8), (9.6, 6.4), (14.2, 8.0), (9.6, 9.6), (8.0, 14.2), (6.4, 9.6), (1.8, 8.0), (6.4, 6.4)], color, window);
        }
        Icon::Shield => {
            c.polyline(&[(8.0, 2.2), (13.0, 4.4), (12.4, 9.6), (8.0, 13.8), (3.6, 9.6), (3.0, 4.4)], true, sw, color, window);
        }
        Icon::Clipboard => {
            c.rect(3.4, 3.6, 9.2, 10.2, 1.4, color, window);
            c.rect(5.8, 2.2, 4.4, 2.4, 1.3, color, window);
            c.polyline(&[(5.6, 7.6), (10.4, 7.6)], false, 1.3, color, window);
            c.polyline(&[(5.6, 10.4), (9.2, 10.4)], false, 1.3, color, window);
        }
    }
}

/// Render one crisp vector UI icon at `size` × `size` px.
pub fn icon(kind: Icon, size: f32, color: Rgba) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _cx| {
                    paint_icon(kind, bounds, color, window);
                },
            )
            .size_full(),
        )
}

/// Vector heraldic ranked tier emblem drawn with layered shield, facets and crown/wings
/// tailored to each League tier (Iron → Challenger, plus Unranked).
pub fn rank_emblem(tier: &str, size: f32, tint_hex: u32, dark: bool) -> Div {
    let tier_key = tier.trim().to_ascii_uppercase();
    div()
        .flex_none()
        .size(px(size))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _cx| {
                    let c = IconCtx::new(bounds);
                    let base = with_alpha(tint_hex, 1.0);
                    let soft = with_alpha(tint_hex, if dark { 0.24 } else { 0.16 });
                    let mid = with_alpha(tint_hex, if dark { 0.55 } else { 0.42 });
                    let highlight = with_alpha(0xFFFFFF, if dark { 0.65 } else { 0.8 });

                    if tier_key.is_empty() || tier_key == "NONE" || tier_key == "UNRANKED" {
                        // Subtle unranked crest outline
                        let shield = [(8.0, 2.0), (13.0, 4.6), (12.2, 10.2), (8.0, 14.0), (3.8, 10.2), (3.0, 4.6)];
                        c.fill_poly(&shield, with_alpha(tint_hex, 0.10), window);
                        c.polyline(&shield, true, 1.3, with_alpha(tint_hex, 0.55), window);
                        c.polyline(&[(6.0, 8.0), (10.0, 8.0)], false, 1.3, with_alpha(tint_hex, 0.55), window);
                        return;
                    }

                    let apex = matches!(tier_key.as_str(), "MASTER" | "GRANDMASTER" | "CHALLENGER");
                    let high = matches!(tier_key.as_str(), "PLATINUM" | "EMERALD" | "DIAMOND") || apex;

                    // Side wings for Platinum+
                    if high {
                        let wing_l = [(3.4, 5.2), (0.8, 3.6), (1.6, 7.6), (3.6, 8.8)];
                        let wing_r = [(12.6, 5.2), (15.2, 3.6), (14.4, 7.6), (12.4, 8.8)];
                        c.fill_poly(&wing_l, mid, window);
                        c.fill_poly(&wing_r, mid, window);
                    }

                    // Crown / crest spire for Master / Grandmaster / Challenger
                    if apex {
                        let crown = [(4.4, 4.2), (5.4, 1.6), (8.0, 3.2), (10.6, 1.6), (11.6, 4.2)];
                        c.fill_poly(&crown, base, window);
                    }

                    // Main heraldic shield
                    let shield = [
                        (8.0, 2.4),
                        (13.0, 4.8),
                        (12.2, 10.4),
                        (8.0, 14.4),
                        (3.8, 10.4),
                        (3.0, 4.8),
                    ];
                    c.fill_poly(&shield, soft, window);
                    c.polyline(&shield, true, 1.35, base, window);

                    // Inner faceted gem (diamond / emerald / gold prism)
                    let gem = [(8.0, 4.6), (10.8, 8.2), (8.0, 11.8), (5.2, 8.2)];
                    c.fill_poly(&gem, base, window);
                    // Top-left facet highlight for metallic depth
                    let facet = [(8.0, 4.6), (8.0, 8.2), (5.2, 8.2)];
                    c.fill_poly(&facet, highlight, window);
                },
            )
            .size_full(),
        )
}

/// Quiet rounded skeleton bar used while panels are loading.
pub fn skeleton(theme: &Theme, width: Option<f32>, height: f32, radius: f32) -> Div {
    let mut d = div()
        .h(px(height))
        .rounded(px(radius))
        .bg(with_alpha(theme.text, if theme.dark { 0.08 } else { 0.065 }));
    if let Some(w) = width {
        d = d.w(px(w)).flex_none();
    } else {
        d = d.w_full();
    }
    d
}
