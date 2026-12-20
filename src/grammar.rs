//! The stacking grammar.
//!
//! A jagged rock gets a stone root house on top. Then, until the module count is reached, we pick
//! a host (weighted toward higher, less crowded houses) and propose a child house or tower in one
//! of five [`Mode`]s. A proposal is rejected if its box hits any module other than its host. Each
//! bottom corner of a house must then find support: resting on something, a vertical stilt, or a
//! diagonal brace back toward the host. Always visibly supported, never adequately: that is the
//! whimsy.
//!
//! Towers never stand on stilts, and the underside of a tower is never seen: its cylinder runs
//! down until its whole bottom circle is buried in something solid (a roof or house below, or
//! rock). Where that would mean a long drop to rock, or there is nothing below, a jagged rock
//! pillar rises to carry it instead.

use std::f64::consts::{FRAC_PI_2, TAU};

use glam::{DMat4, DQuat, DVec3, EulerRot};
use serde::Serialize;

use crate::collide::{self, Obb};
use crate::mesh::{Cat, Kind, Line, Mat, Piece, Scene, Tri, orient, quad, transform_pts, transform_tris};
use crate::params::Params;
use crate::prims;
use crate::rng::Rng;

/// Roof overhang past the walls.
const EAVE: f64 = 0.28;
/// Lines float this far off a surface so they don't z-fight with it.
const LIFT: f64 = 0.012;
/// A corner this close above a surface rests on it without a stilt.
const REST_GAP: f64 = 0.15;
/// Houses stop accepting children after this many.
const MAX_KIDS: usize = 5;
/// After this many failed top/terrace/stilt proposals, a host only gets side children.
const TOP_FAIL_LIMIT: u32 = 6;
/// How far a tower may run down to bury its base, and how deep it goes into what it stands in.
const MAX_DROP: f64 = 4.0;
const EMBED: f64 = 0.25;
/// The bottom circle is checked just under the bottom face and this far under it, so the face is
/// inside with room.
const BURY_MARGIN: f64 = 0.05;
/// A tower that would run down further than this to reach rock gets a rock pillar instead.
const ROCK_REACH: f64 = 1.5;
/// How deep a tower sits in the top of its rock pillar.
const PILLAR_SINK: f64 = 0.3;
/// Placement attempts allowed per requested module.
const TRIES_PER_MODULE: usize = 150;

const fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// How a child relates to its host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Sits on the host; the host's roof is removed.
    Terrace,
    /// Sits on a host that is already roofless.
    Top,
    /// Perches above the host's ridge on stilts.
    Stilts,
    /// Hangs off an outward-facing wall at some height.
    Side,
    /// A tower through the host's roof, which stays.
    Through,
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    House { w: f64, d: f64, floors: u32, floor_h: f64, mat: Mat },
    Tower { r: f64, h: f64 },
}

impl Shape {
    /// Footprint half-extents (x, z).
    fn half(&self) -> (f64, f64) {
        match *self {
            Shape::House { w, d, .. } => (w / 2.0, d / 2.0),
            Shape::Tower { r, .. } => (r, r),
        }
    }
}

/// A placed house or tower.
#[derive(Clone, Debug)]
pub struct Module {
    pub shape: Shape,
    pub m: DMat4,
    pub yaw: f64,
    pub level: u32,
    /// Wall height.
    pub h: f64,
    /// Roof rise above the walls.
    pub rise: f64,
    /// Towers: how far the cylinder runs below the module's origin to bury its base.
    pub drop: f64,
    /// Index of the roof piece, until a terrace removes it.
    pub roof: Option<usize>,
    /// Collision box: body plus roof, or body only once the roof is gone.
    pub obb: Obb,
    body_obb: Obb,
    pub kids: usize,
    /// Something rests on this roof, so it can no longer be replaced by a terrace.
    pub roof_landed: bool,
    pub top_fails: u32,
}

impl Module {
    fn is_house(&self) -> bool {
        matches!(self.shape, Shape::House { .. })
    }
}

/// A proposed module, not yet in the scene.
struct Candidate {
    shape: Shape,
    m: DMat4,
    yaw: f64,
    body: Piece,
    roof: Piece,
    lines: Vec<Line>,
    h: f64,
    rise: f64,
    /// Bottom points that need support.
    corners: Vec<DVec3>,
    obb: Obb,
    body_obb: Obb,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub tries: usize,
    pub collide: usize,
    pub no_support: usize,
    pub too_long: usize,
    pub skipped: usize,
    /// Towers whose base could not be buried or carried on a pillar.
    pub no_base: usize,
    /// Towers carried on rock pillars.
    pub pillars: usize,
}

pub struct Tower {
    pub scene: Scene,
    pub modules: Vec<Module>,
    pub stats: Stats,
}

impl Tower {
    pub fn root_yaw(&self) -> f64 {
        self.modules.first().map_or(0.0, |m| m.yaw)
    }
}

/// Grow a tower from `par`. Deterministic for a given `par`.
pub fn build(par: &Params) -> Tower {
    let mut b = Builder { par, rng: Rng::new(par.seed), pieces: Vec::new(), owner: Vec::new(), lines: Vec::new(), mods: Vec::new(), stats: Stats::default() };
    let rock_top = b.rock();
    b.root(rock_top);
    b.grow();
    b.decorate();
    b.door();
    let Builder { mut pieces, lines, mods, stats, .. } = b;
    pieces.retain(|p| !p.tris.is_empty()); // removed roofs
    Tower { scene: Scene { pieces, lines }, modules: mods, stats }
}

struct Builder<'a> {
    par: &'a Params,
    rng: Rng,
    pieces: Vec<Piece>,
    /// Module that owns each piece (None for the rock and timbers).
    owner: Vec<Option<usize>>,
    lines: Vec<Line>,
    mods: Vec<Module>,
    stats: Stats,
}

impl Builder<'_> {
    fn add(&mut self, piece: Piece, owner: Option<usize>) -> usize {
        self.pieces.push(piece);
        self.owner.push(owner);
        self.pieces.len() - 1
    }

    fn r(&mut self, a: f64, b: f64) -> f64 {
        self.rng.range(a, b)
    }

    /// Jagged rock: four rings of radial jitter, stacked and shifted. Returns its top height.
    fn rock(&mut self) -> f64 {
        const N: usize = 18;
        const BASE: f64 = 4.3;
        const SCALE: [f64; 4] = [1.32, 1.18, 1.0, 0.84];
        let h = self.r(3.2, 4.6);
        let heights = [0.0, h * self.r(0.3, 0.4), h * self.r(0.65, 0.8), h];
        let rad: Vec<f64> = (0..N).map(|_| self.r(0.82, 1.15)).collect();
        let ang: Vec<f64> = (0..N).map(|i| (i as f64 + self.r(-0.3, 0.3)) / N as f64 * TAU).collect();
        let mut rings: Vec<Vec<DVec3>> = Vec::new();
        for (l, &y) in heights.iter().enumerate() {
            let (ox, oz) = if l > 0 { (self.r(-0.3, 0.3), self.r(-0.3, 0.3)) } else { (0.0, 0.0) };
            let ring = (0..N)
                .map(|i| {
                    let f = BASE * SCALE[l] * rad[i] * self.r(0.9, 1.1);
                    let dy = if l == 1 || l == 2 { self.r(-0.3, 0.3) } else { 0.0 };
                    v(ang[i].cos() * f + ox, y + dy, ang[i].sin() * f + oz)
                })
                .collect();
            rings.push(ring);
        }
        let mut tris: Vec<Tri> = Vec::new();
        for l in 0..3 {
            for i in 0..N {
                let j = (i + 1) % N;
                let (a, b, c, d) = (rings[l][i], rings[l][j], rings[l + 1][j], rings[l + 1][i]);
                quad(&mut tris, a, b, c, d, v(0.0, (a.y + c.y) / 2.0, 0.0));
            }
        }
        let top_c = rings[3].iter().fold(DVec3::ZERO, |s, p| s + *p) / N as f64;
        let bot_c = DVec3::ZERO;
        for i in 0..N {
            let j = (i + 1) % N;
            tris.push(orient([top_c, rings[3][i], rings[3][j]], top_c - DVec3::Y));
            tris.push(orient([bot_c, rings[0][j], rings[0][i]], DVec3::Y));
        }
        self.add(Piece::new(tris, Mat::Rock, Kind::Rock), None);
        // Strata contours: interpolate each column of the rings at height y, nudged outward.
        let mut y = 0.45;
        while y < h - 0.25 {
            let pts = (0..=N)
                .map(|i| {
                    let k = i % N;
                    let mut l = 0;
                    while l < 2 && rings[l + 1][k].y < y {
                        l += 1;
                    }
                    let (a, b) = (rings[l][k], rings[l + 1][k]);
                    let t = ((y - a.y) / (b.y - a.y)).clamp(0.0, 1.0);
                    let p = a.lerp(b, t);
                    v(p.x * 1.015, p.y, p.z * 1.015)
                })
                .collect();
            self.lines.push(Line { cat: Cat::Contour, pts });
            y += 0.55;
        }
        h
    }

    fn root(&mut self, rock_top: f64) {
        let shape = Shape::House { w: self.r(4.0, 5.0), d: self.r(3.3, 4.1), floors: 2, floor_h: self.r(1.4, 1.6), mat: Mat::Stone };
        let yaw = self.r(-0.4, 0.4);
        let pos = v(self.r(-0.4, 0.4), rock_top, self.r(-0.4, 0.4));
        let m = DMat4::from_rotation_translation(DQuat::from_rotation_y(yaw), pos);
        let cand = self.candidate(shape, m, yaw);
        // The root may stand on very long stilts if the rock top is uneven.
        self.try_place(cand, None, Mode::Top, 0, 50.0);
    }

    fn grow(&mut self) {
        let par = self.par;
        while self.mods.len() < par.count && self.stats.tries < par.count * TRIES_PER_MODULE {
            self.stats.tries += 1;
            let hosts: Vec<usize> = (0..self.mods.len()).filter(|&i| self.mods[i].is_house() && self.mods[i].kids < MAX_KIDS).collect();
            if hosts.is_empty() {
                break;
            }
            let weights: Vec<f64> = hosts.iter().map(|&i| (1.0 + self.mods[i].level as f64).powf(0.7) / (1.0 + self.mods[i].kids as f64 * 0.8)).collect();
            let pi = hosts[self.rng.pick_weighted(&weights)];
            self.propose(pi);
        }
    }

    /// One placement attempt on host `pi`.
    fn propose(&mut self, pi: usize) {
        let par = self.par;
        let level = self.mods[pi].level + 1;
        let is_tower = self.rng.chance(par.towers * if level >= 2 { 1.0 } else { 0.4 });
        let s = (1.0 - 0.05 * level as f64).max(0.65);
        let shape = if is_tower {
            Shape::Tower { r: self.r(0.65, 1.05), h: self.r(2.2, 4.2) }
        } else {
            let (w, d) = (self.r(2.0, 3.4) * s, self.r(1.8, 3.0) * s);
            let floors = if self.rng.chance(0.5) { 1 } else { 2 };
            let floor_h = self.r(1.3, 1.6);
            let mat = if level < 2 && self.rng.chance(0.5) { Mat::Stone } else { Mat::Plank };
            Shape::House { w, d, floors, floor_h, mat }
        };
        let side = self.mods[pi].top_fails > TOP_FAIL_LIMIT || self.rng.chance(0.55);
        let placement = if side { Some(self.side_spot(pi, shape)) } else { self.top_spot(pi, shape, is_tower) };
        let Some((mode, local, swap)) = placement else {
            self.stats.skipped += 1;
            return;
        };
        let host = &self.mods[pi];
        let (host_m, host_yaw) = (host.m, host.yaw);
        let pos = host_m.transform_point3(local);
        let jitter = if side { 0.4 } else { 1.0 };
        let yaw = host_yaw + self.rng.signed() * 0.35 * par.wobble * jitter + if swap { FRAC_PI_2 } else { 0.0 };
        let (tx, tz) = (self.rng.signed() * 0.05 * par.wobble, self.rng.signed() * 0.05 * par.wobble);
        let m = DMat4::from_rotation_translation(DQuat::from_euler(EulerRot::YXZ, yaw, tx, tz), pos);
        let cand = self.candidate(shape, m, yaw);
        let ok = self.try_place(cand, Some(pi), mode, level, par.stilt);
        if !ok && !side {
            self.mods[pi].top_fails += 1;
        }
    }

    /// Spot on an outward-facing wall of house `pi`, in the host's local frame.
    fn side_spot(&mut self, pi: usize, shape: Shape) -> (Mode, DVec3, bool) {
        let host = &self.mods[pi];
        let Shape::House { w, d, .. } = host.shape else { unreachable!("hosts are houses") };
        let (m, h) = (host.m, host.h);
        // Prefer faces pointing away from the rock's axis.
        let centre = m.transform_point3(DVec3::ZERO);
        let radial = v(centre.x, 0.0, centre.z);
        let weights: Vec<f64> = (0..4)
            .map(|f| if radial.length() < 0.5 { 1.0 } else { (m.transform_vector3(face_normal(f)).dot(radial) / radial.length() + 0.35).max(0.04) })
            .collect();
        let f = self.rng.pick_weighted(&weights);
        let (half, off) = face_extent(f, w, d);
        let n = face_normal(f);
        let t = v(n.z, 0.0, -n.x);
        let (cw, cd) = shape.half();
        let child_depth = if f < 2 { cd } else { cw };
        let y = self.r(0.3, (h - 0.5).max(0.4));
        let along = self.r(-half, half) * 0.9;
        (Mode::Side, n * (off + child_depth + 0.03) + t * along + DVec3::Y * y, false)
    }

    /// Spot on top of (or above) house `pi`; None if a tower has nowhere sensible to go.
    fn top_spot(&mut self, pi: usize, shape: Shape, is_tower: bool) -> Option<(Mode, DVec3, bool)> {
        let par = self.par;
        let host = &self.mods[pi];
        let Shape::House { w, d, .. } = host.shape else { unreachable!("hosts are houses") };
        let (has_roof, roof_landed, h, rise) = (host.roof.is_some(), host.roof_landed, host.h, host.rise);
        let (cw, cd) = shape.half();
        let mx = (w / 2.0 - cw).max(0.0) + par.overhang * cw * 1.5;
        let mz = (d / 2.0 - cd).max(0.0) + par.overhang * cd * 1.5;
        let (ox, oz) = (self.r(-mx, mx), self.r(-mz, mz));
        let covers = ox.abs() < cw * 0.7 && oz.abs() < cd * 0.7;
        let mode = if !has_roof {
            Mode::Top
        } else if is_tower {
            // Replace the roof, or go through it (its base then sinks into the roof).
            if !roof_landed && self.rng.chance(0.5) { Mode::Terrace } else { Mode::Through }
        } else if !roof_landed && (covers || self.rng.chance(0.75)) {
            Mode::Terrace
        } else {
            Mode::Stilts
        };
        let y = h + match mode {
            Mode::Stilts => rise + self.r(0.25, 0.7),
            Mode::Through => rise + 0.2,
            _ => 0.0,
        };
        let swap = self.rng.chance(0.15);
        Some((mode, v(ox, y, oz), swap))
    }

    fn candidate(&mut self, shape: Shape, m: DMat4, yaw: f64) -> Candidate {
        match shape {
            Shape::House { w, d, floors, floor_h, mat } => self.make_house(shape, w, d, floors, floor_h, mat, m, yaw),
            Shape::Tower { r, h } => self.make_tower(shape, r, h, m, yaw),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_house(&mut self, shape: Shape, w: f64, d: f64, floors: u32, floor_h: f64, mat: Mat, m: DMat4, yaw: f64) -> Candidate {
        let h = floors as f64 * floor_h;
        let mut body = prims::cuboid(w / 2.0, h, d / 2.0);
        let pitch = self.r(0.75, 1.25);
        let hip = self.rng.chance(0.3);
        let (mut roof, rise) = prims::roof(w, d, h, pitch, hip, EAVE);
        transform_tris(&mut body, &m);
        transform_tris(&mut roof, &m);
        let mut lines = Vec::new();
        for k in 1..floors {
            lines.push(Line { cat: Cat::Contour, pts: prims::rect_xz(w / 2.0 + LIFT, d / 2.0 + LIFT, k as f64 * floor_h) });
        }
        // Windows: up to three per floor per face, some left out.
        for f in 0..4 {
            let (half, off) = face_extent(f, w, d);
            let n = ((half * 2.0 / 1.2).floor() as usize).clamp(1, 3);
            for k in 0..floors {
                for j in 0..n {
                    if self.rng.chance(0.25) {
                        continue;
                    }
                    let (cx, ww, wh) = (-half + (j as f64 + 0.5) * (2.0 * half / n as f64), 0.36, 0.52);
                    let y0 = k as f64 * floor_h + floor_h * 0.36;
                    let p = |u: f64, y: f64| face_point(f, off + LIFT, u, y);
                    let (l, r) = (cx - ww / 2.0, cx + ww / 2.0);
                    lines.push(Line { cat: Cat::Detail, pts: vec![p(l, y0), p(r, y0), p(r, y0 + wh), p(l, y0 + wh), p(l, y0)] });
                    lines.push(Line { cat: Cat::Detail, pts: vec![p(cx, y0), p(cx, y0 + wh)] });
                }
            }
        }
        for l in &mut lines {
            transform_pts(&mut l.pts, &m);
        }
        let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)]
            .iter()
            .map(|&(a, b)| m.transform_point3(v(a * (w / 2.0 - 0.06), 0.0, b * (d / 2.0 - 0.06))))
            .collect();
        Candidate {
            shape, m, yaw, h, rise, lines, corners,
            body: Piece::new(body, mat, Kind::Body),
            roof: Piece::new(roof, Mat::Roof, Kind::Roof),
            obb: module_obb(&m, w / 2.0 + EAVE, d / 2.0 + EAVE, h + rise),
            body_obb: module_obb(&m, w / 2.0, d / 2.0, h),
        }
    }

    fn make_tower(&mut self, shape: Shape, r: f64, h: f64, m: DMat4, yaw: f64) -> Candidate {
        let (cone_r, rise) = (r * 1.3, r * 2.2);
        let mut body = prims::cylinder(r, h, 24);
        let mut roof = prims::cone(cone_r, h, rise, 24);
        transform_tris(&mut body, &m);
        transform_tris(&mut roof, &m);
        let mut lines = Vec::new();
        let mut y = 0.7;
        while y < h - 0.2 {
            lines.push(Line { cat: Cat::Contour, pts: prims::ring_pts(r + LIFT, y, 32) });
            y += 0.75;
        }
        lines.push(Line { cat: Cat::Contour, pts: prims::ring_pts(cone_r * 0.55 + 0.01, h + rise * 0.45, 32) });
        // Arched windows at random angles.
        let mut y = 0.8;
        while y < h - 0.6 {
            for _ in 0..1 + self.rng.below(2) {
                let ph = self.r(0.0, TAU);
                let c = v(ph.cos(), 0.0, ph.sin()) * (r + LIFT);
                let t = v(-ph.sin(), 0.0, ph.cos());
                let (ww, wh) = (0.17, 0.5);
                let q = |u: f64, dv: f64| c + t * u + DVec3::Y * (y + dv);
                lines.push(Line { cat: Cat::Detail, pts: vec![q(-ww, 0.0), q(ww, 0.0), q(ww, wh), q(0.0, wh + 0.18), q(-ww, wh), q(-ww, 0.0)] });
            }
            y += 1.1;
        }
        for l in &mut lines {
            transform_pts(&mut l.pts, &m);
        }
        let corners = (0..6).map(|i| {
            let a = i as f64 / 6.0 * TAU;
            m.transform_point3(v(a.cos() * r * 0.88, 0.0, a.sin() * r * 0.88))
        }).collect();
        Candidate {
            shape, m, yaw, h, rise, lines, corners,
            body: Piece::new(body, Mat::Stone, Kind::Body),
            roof: Piece::new(roof, Mat::Roof, Kind::Roof),
            obb: module_obb(&m, cone_r, cone_r, h + rise),
            body_obb: module_obb(&m, r, r, h),
        }
    }

    /// Check collision and support for `c`; on success add it (with stilts and braces) and return true.
    fn try_place(&mut self, c: Candidate, parent: Option<usize>, mode: Mode, level: u32, max_stilt: f64) -> bool {
        if self.mods.iter().enumerate().any(|(i, m)| Some(i) != parent && m.obb.intersects(&c.obb)) {
            self.stats.collide += 1;
            return false;
        }
        // A terrace replaces the host's roof, so that roof can't hold anything up.
        let doomed_roof = if mode == Mode::Terrace { parent.and_then(|p| self.mods[p].roof) } else { None };
        if let Shape::Tower { .. } = c.shape {
            return self.place_tower(c, parent, doomed_roof, level);
        }
        let mut stilts = Vec::new();
        let mut landed = Vec::new();
        for &corner in &c.corners {
            match self.support(corner, parent, doomed_roof, max_stilt) {
                Support::Rests => {}
                Support::Stilt(hit) => {
                    stilts.push((corner, hit.point));
                    if self.pieces[hit.piece].kind == Kind::Roof
                        && let Some(owner) = self.owner[hit.piece]
                    {
                        landed.push(owner);
                    }
                }
                Support::None => return false,
            }
        }
        // Commit.
        let id = self.mods.len();
        if let (Some(p), Some(roof)) = (parent, doomed_roof) {
            self.pieces[roof].tris.clear();
            let host = &mut self.mods[p];
            host.roof = None;
            host.obb = host.body_obb;
        }
        self.add(c.body, Some(id));
        let roof = self.add(c.roof, Some(id));
        self.lines.extend(c.lines);
        for &(top, foot) in &stilts {
            self.add(Piece::new(prims::beam(foot, top, 0.13), Mat::Timber, Kind::Stilt), None);
        }
        // Cross braces between neighbouring stilts.
        for pair in stilts.windows(2) {
            let ((a1, _), (a2, b2)) = (pair[0], pair[1]);
            if self.rng.chance(0.55) && a1.distance(a2) < 4.0 {
                let low = a2.lerp(b2, 0.55);
                self.add(Piece::new(prims::beam(low, a1, 0.09), Mat::Timber, Kind::Stilt), None);
            }
        }
        for m in landed {
            self.mods[m].roof_landed = true;
        }
        if let Some(p) = parent {
            self.mods[p].kids += 1;
        }
        self.mods.push(Module {
            shape: c.shape, m: c.m, yaw: c.yaw, level, h: c.h, rise: c.rise, drop: 0.0,
            roof: Some(roof), obb: c.obb, body_obb: c.body_obb,
            kids: 0, roof_landed: false, top_fails: 0,
        });
        true
    }

    /// Is `q` inside a solid piece (rock, a house body or a roof, not `skip`)?
    fn buried(&self, q: DVec3, skip: Option<usize>) -> bool {
        self.pieces.iter().enumerate().any(|(i, p)| Some(i) != skip && matches!(p.kind, Kind::Rock | Kind::Body | Kind::Roof) && collide::inside(q, &p.tris))
    }

    /// Bury tower `c`'s base, or raise a rock pillar under it; on success add it and return true.
    fn place_tower(&mut self, c: Candidate, parent: Option<usize>, doomed_roof: Option<usize>, level: u32) -> bool {
        let Shape::Tower { r, .. } = c.shape else { unreachable!("place_tower takes towers") };
        let solid = move |i: usize, p: &Piece| Some(i) != doomed_roof && matches!(p.kind, Kind::Rock | Kind::Body | Kind::Roof);
        // The bottom circle: its centre and points just inside its rim, in local space.
        let disc: Vec<DVec3> = std::iter::once(DVec3::ZERO).chain((0..12).map(|i| {
            let a = i as f64 / 12.0 * TAU;
            v(a.cos() * r * 0.99, 0.0, a.sin() * r * 0.99)
        })).collect();
        let at = |drop: f64| -> Vec<DVec3> {
            [0.005, BURY_MARGIN].iter().flat_map(|&d| disc.iter().map(move |p| c.m.transform_point3(*p - DVec3::Y * (drop + d)))).collect()
        };
        // Run down until every point of the bottom circle is inside something solid.
        let mut drop = 0.0;
        let mut sunk = false;
        let mut only_rock = true;
        for _ in 0..8 {
            let open: Vec<DVec3> = at(drop).into_iter().filter(|&q| !self.buried(q, doomed_roof)).collect();
            if open.is_empty() {
                sunk = true;
                break;
            }
            let mut need: f64 = 0.0;
            for q in open {
                match collide::nearest(q + DVec3::Y * 0.05, DVec3::NEG_Y, MAX_DROP - drop + 0.05, &self.pieces, solid) {
                    Some(h) => {
                        need = need.max(h.t - 0.05);
                        only_rock &= self.pieces[h.piece].kind == Kind::Rock;
                    }
                    None => need = f64::INFINITY,
                }
            }
            drop += need + EMBED;
            if drop > MAX_DROP {
                break;
            }
        }
        let mut pillar = None;
        if !sunk || (only_rock && drop > ROCK_REACH) {
            match self.pillar(&c, r, parent) {
                Some(p) => {
                    pillar = Some(p);
                    drop = PILLAR_SINK;
                }
                None => {
                    self.stats.no_base += 1;
                    return false;
                }
            }
        }
        // The part below the origin must not run into a module other than the host or those it
        // stands in.
        let bottom = at(drop);
        let stands_in: Vec<usize> = (0..self.pieces.len()).filter(|&i| solid(i, &self.pieces[i]) && bottom.iter().any(|&q| collide::inside(q, &self.pieces[i].tris))).filter_map(|i| self.owner[i]).collect();
        if drop > 0.0 {
            let ext = Obb::new(&c.m, v(0.0, -drop / 2.0, 0.0), v((r - 0.07).max(0.05), (drop / 2.0 - 0.07).max(0.02), (r - 0.07).max(0.05)));
            if self.mods.iter().enumerate().any(|(i, m)| Some(i) != parent && !stands_in.contains(&i) && m.obb.intersects(&ext)) {
                self.stats.collide += 1;
                return false;
            }
        }

        // Commit: the cylinder runs down to its buried base.
        let id = self.mods.len();
        if let (Some(p), Some(roof)) = (parent, doomed_roof) {
            self.pieces[roof].tris.clear();
            let host = &mut self.mods[p];
            host.roof = None;
            host.obb = host.body_obb;
        }
        if let Some((tris, lines)) = pillar {
            self.lines.extend(lines);
            self.add(Piece::new(tris, Mat::Rock, Kind::Rock), None);
            self.stats.pillars += 1;
        }
        let mut body = prims::cylinder(r, c.h + drop, 24);
        transform_tris(&mut body, &(c.m * DMat4::from_translation(v(0.0, -drop, 0.0))));
        // Where it runs into roofs, houses and rock: junction lines. A roof it meets can no
        // longer be replaced by a terrace.
        let mut landed = Vec::new();
        for i in 0..self.pieces.len() {
            if !solid(i, &self.pieces[i]) || self.pieces[i].tris.is_empty() {
                continue;
            }
            let segs = collide::meet(&body, &self.pieces[i].tris);
            if segs.is_empty() {
                continue;
            }
            if self.pieces[i].kind == Kind::Roof && let Some(o) = self.owner[i] {
                landed.push(o);
            }
            self.lines.extend(segs.into_iter().map(|s| Line { cat: Cat::Edge, pts: s.to_vec() }));
        }
        for i in stands_in {
            landed.push(i);
        }
        for m in landed {
            if self.mods[m].roof.is_some() {
                self.mods[m].roof_landed = true;
            }
        }
        self.add(Piece::new(body, Mat::Stone, Kind::Body), Some(id));
        let roof = self.add(c.roof, Some(id));
        self.lines.extend(c.lines);
        if let Some(p) = parent {
            self.mods[p].kids += 1;
        }
        let grow = |o: Obb| Obb { center: o.center - o.axes[1] * (drop / 2.0), half: o.half + DVec3::Y * (drop / 2.0), ..o };
        self.mods.push(Module {
            shape: c.shape, m: c.m, yaw: c.yaw, level, h: c.h, rise: c.rise, drop,
            roof: Some(roof), obb: grow(c.obb), body_obb: grow(c.body_obb),
            kids: 0, roof_landed: false, top_fails: 0,
        });
        true
    }

    /// A jagged rock pillar under tower `c` (radius `r`), from the rock or the ground below up to
    /// the tower's origin, or None if anything but rock is in the way.
    fn pillar(&mut self, c: &Candidate, r: f64, parent: Option<usize>) -> Option<(Vec<Tri>, Vec<Line>)> {
        let top = c.m.transform_point3(DVec3::ZERO);
        let rb_max = r * 1.8;
        // What lies under the pillar's widest footprint: rock, or the ground (y = 0).
        let mut floor = top.y;
        for i in 0..13 {
            let q = if i == 0 { top } else {
                let a = i as f64 / 12.0 * TAU;
                top + v(a.cos() * rb_max, 0.0, a.sin() * rb_max)
            };
            // The host's own wall may stand beside it.
            let owner = &self.owner;
            let hit = collide::nearest(q + DVec3::Y * 0.05, DVec3::NEG_Y, top.y + 1.0, &self.pieces, |i, p| matches!(p.kind, Kind::Rock | Kind::Body | Kind::Roof) && (parent.is_none() || owner[i] != parent));
            match hit {
                Some(h) if self.pieces[h.piece].kind != Kind::Rock => return None,
                Some(h) => floor = floor.min(h.point.y - EMBED),
                None => floor = floor.min(0.0),
            }
        }
        let height = top.y - floor;
        if height < 0.2 {
            return None;
        }
        const N: usize = 9;
        let ang: Vec<f64> = (0..N).map(|i| (i as f64 + self.r(-0.25, 0.25)) / N as f64 * TAU).collect();
        let rt: Vec<f64> = (0..N).map(|_| r * self.r(1.12, 1.25)).collect();
        let flare = (0.06 * height).min(0.6);
        let rb: Vec<f64> = rt.iter().map(|&x| (x * (1.0 + flare) * self.r(0.95, 1.1)).min(rb_max)).collect();
        let mut tris = prims::frustum(&ang, &rb, &rt, height);
        let m = DMat4::from_translation(v(top.x, floor, top.z));
        transform_tris(&mut tris, &m);
        // Clear of every module but the host, and of every stilt.
        let half = rb.iter().copied().fold(0.0, f64::max);
        let obb = Obb::new(&m, v(0.0, height / 2.0, 0.0), v(half - 0.07, height / 2.0 - 0.07, half - 0.07));
        if self.mods.iter().enumerate().any(|(i, md)| Some(i) != parent && md.obb.intersects(&obb)) {
            return None;
        }
        if self.pieces.iter().any(|p| p.kind == Kind::Stilt && !collide::meet(&tris, &p.tris).is_empty()) {
            return None;
        }
        // The tower's bottom circle must sit inside it.
        let bottom: Vec<DVec3> = (0..12).map(|i| {
            let a = i as f64 / 12.0 * TAU;
            c.m.transform_point3(v(a.cos() * r * 0.99, -PILLAR_SINK - BURY_MARGIN, a.sin() * r * 0.99))
        }).collect();
        if !bottom.iter().all(|&q| collide::inside(q, &tris)) {
            return None;
        }
        // Strata rings, as on the main rock, and lines where it meets rock.
        let mut lines = Vec::new();
        let mut y = 0.45;
        while y < height - 0.2 {
            let f = y / height;
            let pts = (0..=N).map(|i| {
                let k = i % N;
                let rr = (rb[k] + (rt[k] - rb[k]) * f) * 1.015;
                m.transform_point3(v(ang[k].cos() * rr, y, ang[k].sin() * rr))
            }).collect();
            lines.push(Line { cat: Cat::Contour, pts });
            y += 0.55;
        }
        for p in self.pieces.iter().filter(|p| p.kind == Kind::Rock) {
            lines.extend(collide::meet(&tris, &p.tris).into_iter().map(|s| Line { cat: Cat::Edge, pts: s.to_vec() }));
        }
        Some((tris, lines))
    }

    /// How one bottom corner is held up: rests on something, a vertical stilt, or a brace toward the host.
    fn support(&mut self, corner: DVec3, parent: Option<usize>, doomed_roof: Option<usize>, max_stilt: f64) -> Support {
        let solid = |i: usize, p: &Piece| Some(i) != doomed_roof && matches!(p.kind, Kind::Rock | Kind::Body | Kind::Roof);
        let start = corner + DVec3::Y * 0.05;
        let mut hit = collide::nearest(start, DVec3::NEG_Y, max_stilt + 0.3, &self.pieces, solid);
        if let Some(h) = hit
            && h.t - 0.05 < REST_GAP
        {
            return Support::Rests;
        }
        let too_far = hit.is_none_or(|h| h.t - 0.05 > max_stilt);
        if too_far && let Some(p) = parent {
            // Brace: aim down and in, toward the host's axis.
            let pc = self.mods[p].m.transform_point3(DVec3::ZERO);
            let inward = v(pc.x - corner.x, 0.0, pc.z - corner.z);
            if inward.length_squared() > 1e-4 {
                let dir = (inward.normalize() + v(0.0, -1.2, 0.0)).normalize();
                hit = collide::nearest(corner, dir, max_stilt * 1.2, &self.pieces, solid).filter(|h| h.t >= 0.1);
            }
        }
        let Some(h) = hit else {
            self.stats.no_support += 1;
            return Support::None;
        };
        if h.t - 0.05 > max_stilt * 1.2 {
            self.stats.too_long += 1;
            return Support::None;
        }
        Support::Stilt(h)
    }

    /// Chimneys on some roofs, balconies on some upper houses.
    fn decorate(&mut self) {
        for i in 0..self.mods.len() {
            let md = self.mods[i].clone();
            let Shape::House { w, d, .. } = md.shape else { continue };
            if md.roof.is_some() && self.rng.chance(0.45) {
                let (cx, cz) = (self.r(-0.25, 0.25) * w, self.r(-0.2, 0.2) * d);
                let ch = md.rise + 0.75;
                let mut t = prims::cuboid(0.21, ch, 0.21);
                transform_tris(&mut t, &(md.m * DMat4::from_translation(v(cx, md.h + 0.05, cz))));
                self.add(Piece::new(t, Mat::Stone, Kind::Chimney), Some(i));
            }
            if md.level >= 1 && self.rng.chance(0.35) {
                self.balcony(&md, w, d);
            }
        }
    }

    fn balcony(&mut self, md: &Module, w: f64, d: f64) {
        let f = self.rng.below(4);
        let (half, off) = face_extent(f, w, d);
        let n = face_normal(f);
        let bw = (half * 1.4).min(1.4);
        let u = self.r(-half + bw / 2.0, half - bw / 2.0);
        let y = (md.h - 0.2).min(1.45);
        let (depth, rail_h) = (0.64, 0.75);
        // Floor slab.
        let ctr = face_point(f, off, u, y) + n * (depth / 2.0);
        let (hx, hz) = if f < 2 { (bw / 2.0, depth / 2.0) } else { (depth / 2.0, bw / 2.0) };
        let mut slab = prims::cuboid(hx, 0.1, hz);
        transform_tris(&mut slab, &(md.m * DMat4::from_translation(ctr - DVec3::Y * 0.1)));
        self.add(Piece::new(slab, Mat::Plank, Kind::Balcony), None);
        // Diagonal brackets from the wall to the outer corners.
        let wall = [face_point(f, off, u - bw / 2.0, y), face_point(f, off, u + bw / 2.0, y)];
        let outer = wall.map(|p| p + n * depth);
        for o in outer {
            let from = md.m.transform_point3(o - n * depth - DVec3::Y * 0.6);
            let to = md.m.transform_point3(o - DVec3::Y * 0.1);
            self.add(Piece::new(prims::beam(from, to, 0.08), Mat::Timber, Kind::Stilt), None);
        }
        let up = DVec3::Y * rail_h;
        let mut rail = vec![wall[0] + up, outer[0] + up, outer[1] + up, wall[1] + up];
        transform_pts(&mut rail, &md.m);
        self.lines.push(Line { cat: Cat::Detail, pts: rail });
        for o in outer {
            let mut post = vec![o, o + up];
            transform_pts(&mut post, &md.m);
            self.lines.push(Line { cat: Cat::Detail, pts: post });
        }
    }

    /// Arched door on the root's front face.
    fn door(&mut self) {
        let Some(root) = self.mods.first() else { return };
        let Shape::House { d, .. } = root.shape else { return };
        let (dw, dh) = (0.7, 1.15);
        let p = |u: f64, y: f64| root.m.transform_point3(face_point(0, d / 2.0 + LIFT, u, y));
        let pts = vec![p(-dw / 2.0, 0.0), p(-dw / 2.0, dh), p(0.0, dh + 0.3), p(dw / 2.0, dh), p(dw / 2.0, 0.0)];
        self.lines.push(Line { cat: Cat::Detail, pts });
    }
}

enum Support {
    Rests,
    Stilt(collide::Hit),
    None,
}

/// Collision box for a module, shrunk slightly so that touching neighbours don't count as hits.
fn module_obb(m: &DMat4, hx: f64, hz: f64, top: f64) -> Obb {
    let shrink = |x: f64| (x - 0.07).max(0.05);
    Obb::new(m, v(0.0, top / 2.0, 0.0), v(shrink(hx), shrink(top / 2.0), shrink(hz)))
}

/// House faces in local space: 0 = +z, 1 = −z, 2 = +x, 3 = −x.
fn face_normal(f: usize) -> DVec3 {
    [DVec3::Z, DVec3::NEG_Z, DVec3::X, DVec3::NEG_X][f]
}

/// (half width along the face, distance of the face from the centre) for a `w` × `d` house.
fn face_extent(f: usize, w: f64, d: f64) -> (f64, f64) {
    if f < 2 { (w / 2.0, d / 2.0) } else { (d / 2.0, w / 2.0) }
}

/// Point at offset `off` along face `f`'s normal, `u` across the face, height `y` (local space).
fn face_point(f: usize, off: f64, u: f64, y: f64) -> DVec3 {
    match f {
        0 => v(u, y, off),
        1 => v(-u, y, -off),
        2 => v(off, y, -u),
        _ => v(-off, y, u),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(t: &Tower) -> (usize, usize, usize, Vec<f64>) {
        let first: Vec<f64> = t.scene.pieces.last().unwrap().tris[0].iter().flat_map(|p| p.to_array()).collect();
        (t.modules.len(), t.scene.pieces.len(), t.scene.lines.len(), first)
    }

    #[test]
    fn deterministic_per_seed() {
        let p = Params::default();
        assert_eq!(summary(&build(&p)), summary(&build(&p)));
        assert_ne!(summary(&build(&p)), summary(&build(&Params { seed: p.seed + 1, ..p.clone() })));
    }

    /// Just under every tower's bottom circle is something solid (a roof, a house or rock), so
    /// its underside never shows. (Towers never ask for stilts: see `place_tower`.)
    #[test]
    fn tower_bases_are_buried() {
        let mut towers = 0;
        for seed in 1..=60 {
            let par = Params { seed, towers: 0.6, wobble: [0.5, 0.0, 1.5][seed as usize % 3], overhang: [0.6, 1.4][seed as usize % 2], ..Params::default() };
            let t = build(&par);
            let solids: Vec<&Piece> = t.scene.pieces.iter().filter(|p| matches!(p.kind, Kind::Rock | Kind::Body | Kind::Roof)).collect();
            for md in t.modules.iter().filter(|m| matches!(m.shape, Shape::Tower { .. })) {
                towers += 1;
                let Shape::Tower { r, .. } = md.shape else { unreachable!() };
                for i in 0..=12 {
                    let a = i as f64 / 12.0 * TAU;
                    let rr = if i == 12 { 0.0 } else { r * 0.99 };
                    let q = md.m.transform_point3(v(a.cos() * rr, -md.drop - 0.02, a.sin() * rr));
                    assert!(solids.iter().any(|p| collide::inside(q, &p.tris)), "seed {seed}: a tower's base shows at {q:?}");
                }
            }
        }
        assert!(towers > 100, "only {towers} towers placed");
    }

    #[test]
    fn places_most_modules() {
        let mut placed = 0;
        for seed in 1..=20 {
            let t = build(&Params { seed, ..Params::default() });
            placed += t.modules.len();
            for pc in &t.scene.pieces {
                assert!(!pc.tris.is_empty());
            }
        }
        let mean = placed as f64 / 20.0;
        assert!(mean > 12.0, "mean modules placed {mean}");
    }
}
