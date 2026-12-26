//! Tests of `ffx-gui/src/sphere_map.rs`.

use super::*;
use ffx_core::sphere::Grid;

#[test]
fn maps_are_the_games_own_layouts() {
    // (grid, layout rows, links incl. arcs, used nodes)
    for (g, rows, links, used) in [(Grid::Original, 828, 848, 828), (Grid::Standard, 860, 881, 860), (Grid::Expert, 828, 834, 805)] {
        let m = Map::parse(sphere::map_text(g));
        assert_eq!(m.nodes.len(), rows, "{g:?}");
        assert_eq!(m.links.len(), links, "{g:?}");
        assert!(m.links.iter().all(|l| m.line(l, 0.0, 1.0).is_some()));
        assert_eq!(m.links.iter().map(|l| l.ends).collect::<Vec<_>>(), sphere::links(g), "in the save's order");
        let pts: Vec<Pos2> = m.nodes.iter().copied().flatten().collect();
        assert_eq!(pts.len(), used, "{g:?}");
        assert!(pts.iter().all(|p| p.x > 0.0 && p.y > 0.0 && p.x < m.size.x && p.y < m.size.y));
        // Icons never touch: at least 4 map units (4 px at zoom 1) between any two.
        for (a, pa) in pts.iter().enumerate() {
            for pb in &pts[a + 1..] {
                assert!(pa.distance(*pb) >= 2.0 * NODE_R + 4.0, "{g:?}: nodes too close");
            }
        }
    }
    // The Standard grid has as many links as the save has link bytes.
    assert_eq!(881, sphere::LINK_COUNT);
}
