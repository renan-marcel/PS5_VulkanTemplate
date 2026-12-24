// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Polygon triangulation (ear clipping).

use alloc::vec::Vec;

/// Triangulates a simple polygon (convex or concave, either winding) given as
/// interleaved x, y pairs. Appends vertex index triples to out; returns false
/// for degenerate input (fewer than 3 distinct points or self-intersection
/// that leaves no ear), after emitting a fan so something is still drawn.
pub fn triangulate(xy: &[f32], count: i32, out: &mut Vec<u32>) -> bool {
    if count < 3 {
        return false;
    }
    // Signed area decides the winding; work counter-clockwise.
    let mut area: f64 = 0.0;
    {
        let mut i: i32 = 0;
        let mut j = count - 1;
        while i < count {
            area += xy[(2 * j) as usize] as f64 * xy[(2 * i + 1) as usize] as f64
                - xy[(2 * i) as usize] as f64 * xy[(2 * j + 1) as usize] as f64;
            j = {
                let before = i;
                i += 1;
                before
            };
        }
    }
    let mut ring: Vec<u32> = Vec::with_capacity(count as usize);
    for i in 0..count {
        ring.push((if area >= 0.0 { i } else { count - 1 - i }) as u32);
    }
    if area.abs() < 0.000000001 {
        return false;
    }
    let x = |k: u32| -> f64 { xy[k.wrapping_mul(2) as usize] as f64 };
    let y = |k: u32| -> f64 { xy[(k.wrapping_mul(2) + 1) as usize] as f64 };
    let mut guard: usize = 0;
    let mut i: usize = 0;
    while ring.len() > 3 && guard < ring.len() * 2 {
        let n = ring.len();
        let a = ring[(i + n - 1) % n];
        let b = ring[i % n];
        let c = ring[(i + 1) % n];
        let mut ear = cross(x(a), y(a), x(b), y(b), x(c), y(c)) > 0.000000000001;
        {
            let mut k: usize = 0;
            while ear && k < n {
                'next1: {
                    let p = ring[k];
                    if p == a || p == b || p == c {
                        break 'next1;
                    }
                    // Duplicate points of the ear's vertices do not block it.
                    if x(p) == x(a) && y(p) == y(a)
                        || x(p) == x(b) && y(p) == y(b)
                        || x(p) == x(c) && y(p) == y(c)
                    {
                        break 'next1;
                    }
                    if inside(x(p), y(p), x(a), y(a), x(b), y(b), x(c), y(c)) {
                        ear = false;
                    }
                }
                k += 1;
            }
        }
        if ear {
            out.extend([a, b, c]);
            ring.remove(i % n);
            guard = 0;
            if i >= ring.len() {
                i = 0;
            }
        } else {
            i = (i + 1) % n;
            guard += 1;
        }
    }
    if ring.len() == 3 {
        out.extend([ring[0], ring[1], ring[2]]);
        return true;
    }
    // No ear left (self-intersecting input): fan the remainder.
    {
        let mut k: usize = 1;
        while k + 1 < ring.len() {
            out.extend([ring[0], ring[k], ring[k + 1]]);
            k += 1;
        }
    }
    false
}

fn cross(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn inside(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> bool {
    // Strictly inside or on an edge of the counter-clockwise triangle abc.
    cross(ax, ay, bx, by, px, py) >= 0.0
        && cross(bx, by, cx, cy, px, py) >= 0.0
        && cross(cx, cy, ax, ay, px, py) >= 0.0
}
