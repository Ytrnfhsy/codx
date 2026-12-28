//! How much there is to hide behind on a map (`toon_shared::cover`): the distance to the
//! nearest cover over the whole land, the worst sectors, and (for the canyon) the routes
//! between neighbouring places and the stretches left open on purpose.
//!
//!   cargo run --release -p toon_server --example map_cover [-- island|canyon [OUT.ppm]]
//!
//! OUT.ppm is a picture of the distances (green: cover within 20 m, yellow 20-40, orange
//! 40-60, red farther, grey: nobody walks there; open zones are drawn blue).
use glam::{vec2, Vec2};
use toon_shared::cover::{cover_grid, CoverRules};
use toon_shared::map::MapId;

fn main() {
    let mut a = std::env::args().skip(1);
    let id = a
        .next()
        .and_then(|s| MapId::parse(&s))
        .unwrap_or(MapId::Canyon);
    let out = a.next();
    let map = toon_shared::maps::build(id);
    let grid = cover_grid(&map, &CoverRules::default(), 20.0);
    let open = |p: Vec2| id == MapId::Canyon && toon_shared::maps_canyon::in_open_zone(p);
    let all = |_: Vec2| true;
    let (land, _) = grid.count(0.0, all);
    println!(
        "{id:?}: {land} walkable cells of 20 m ({:.2} km2)",
        land as f32 * 0.0004
    );
    let mut below = 0;
    for d in [10.0f32, 20.0, 30.0, 40.0, 60.0, 80.0, 120.0] {
        let (_, far) = grid.count(d, all);
        let upto = land - far;
        println!(
            "  nearest cover up to {d:>4.0} m: {:5.1}%",
            100.0 * (upto - below) as f32 / land as f32
        );
        below = upto;
    }
    println!(
        "  farther:                  {:5.1}%",
        100.0 * (land - below) as f32 / land as f32
    );
    let ex = |p: Vec2| !open(p);
    println!(
        "  without the open zones: {:.1}% farther than 20 m, {:.1}% farther than 40 m, worst {:.0} m",
        100.0 * grid.share_beyond(20.0, ex),
        100.0 * grid.share_beyond(40.0, ex),
        grid.worst(ex)
    );
    if id == MapId::Canyon {
        use toon_shared::maps_canyon as c;
        let v = |p: Vec2| {
            let r = c::NORTH_VALLEY;
            p.x > r[0] && p.x < r[2] && p.y > r[1] && p.y < r[3] && !open(p)
        };
        println!(
            "  north valley: {:.1}% farther than 20 m, {:.1}% farther than 40 m, worst {:.0} m",
            100.0 * grid.share_beyond(20.0, v),
            100.0 * grid.share_beyond(40.0, v),
            grid.worst(v)
        );
        println!("  routes between neighbouring places (straight lines):");
        for (name, r) in c::route_stats(&grid) {
            println!(
                "    {name:<44} {:4.0} m, median {:2.0} m, longest open stretch {:3.0} m",
                r.length, r.median, r.longest_open
            );
        }
    }
    // the worst 250 m sectors
    let mut sectors = Vec::new();
    let size = map.max - map.min;
    let (nx, nz) = ((size.x / 250.0) as i32, (size.y / 250.0) as i32);
    for sj in 0..nz {
        for si in 0..nx {
            let (x0, z0) = (map.min.x + si as f32 * 250.0, map.min.y + sj as f32 * 250.0);
            let r = |p: Vec2| {
                p.x >= x0 && p.x < x0 + 250.0 && p.y >= z0 && p.y < z0 + 250.0 && !open(p)
            };
            let (n, far) = grid.count(40.0, r);
            if n > 20 {
                sectors.push((
                    far as f32 / n as f32,
                    vec2(x0 + 125.0, z0 + 125.0),
                    grid.worst(r),
                ));
            }
        }
    }
    sectors.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("  the worst 250 m sectors (the share of land farther than 40 m from cover):");
    for (f, c, w) in sectors.iter().take(8) {
        println!(
            "    {:3.0}% around ({:5.0}, {:5.0}), farthest {:3.0} m",
            f * 100.0,
            c.x,
            c.y,
            w
        );
    }
    if let Some(path) = out {
        let mut img = format!("P6\n{} {}\n255\n", grid.w * 6, grid.h * 6).into_bytes();
        for j in 0..grid.h {
            for _ in 0..6 {
                for i in 0..grid.w {
                    let v = grid.dist[j * grid.w + i];
                    let c = if v < 0.0 {
                        [58, 58, 66]
                    } else if open(grid.centre(i, j)) {
                        [96, 120, 200]
                    } else if v < 20.0 {
                        [96, 170, 96]
                    } else if v < 40.0 {
                        [214, 200, 96]
                    } else if v < 60.0 {
                        [226, 140, 70]
                    } else {
                        [206, 60, 52]
                    };
                    for _ in 0..6 {
                        img.extend_from_slice(&c);
                    }
                }
            }
        }
        std::fs::write(path, img).expect("write the picture");
    }
}
