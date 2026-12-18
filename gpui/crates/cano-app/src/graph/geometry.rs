//! Per-row lane geometry for the commit graph.
//!
//! `lanes.ts`/`assign_lanes` (in `cano-core`) assigns each commit a lane; the Vue graph then draws one SVG
//! path per child→parent edge across the whole column (`edgePath` in GraphView.vue). GPUI renders rows
//! virtualized, so edges are decomposed here into per-row segments that join seamlessly at row boundaries:
//! vertical through-lines, curves into/out of the node, and the merge edge's horizontal-then-bend stub.
//! Colours are carried as lane indexes; the view resolves them through the active palette.

use std::collections::HashMap;

use cano_core::git::log::CommitNode;

pub const LANE_W: f32 = 32.0;
pub const ROW_H: f32 = 28.0;
/// Breathing room between the graph panel's left edge and the first lane (`GRAPH_PAD`).
pub const GRAPH_PAD: f32 = 4.0;
pub const GRAPH_MIN_W: f32 = 80.0;

pub fn node_x(lane: usize) -> f32 {
    GRAPH_PAD + lane as f32 * LANE_W + LANE_W / 2.0
}

/// Total lane column width for a commit list (`graphW` in GraphView.vue).
pub fn graph_width(commits: &[CommitNode]) -> f32 {
    let max_lane = commits.iter().map(|c| c.lane).max().unwrap_or(0);
    ((max_lane + 1) as f32 * LANE_W + 4.0).max(GRAPH_MIN_W) + GRAPH_PAD
}

/// A child→parent edge in filtered-list indexes. `merge` = the parent is not the child's first parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphEdge {
    pub child: usize,
    pub parent: usize,
    pub merge: bool,
}

/// All edges whose parent is present in `commits` (the unculled `renderEdges` set; row geometry picks its share).
pub fn build_edges(commits: &[CommitNode]) -> Vec<GraphEdge> {
    let row_index: HashMap<&str, usize> = commits.iter().enumerate().map(|(i, c)| (c.hash.as_str(), i)).collect();
    let mut edges = Vec::new();
    for (child_idx, commit) in commits.iter().enumerate() {
        for (pi, parent) in commit.parents.iter().enumerate() {
            if let Some(&parent_idx) = row_index.get(parent.as_str()) {
                if parent_idx > child_idx {
                    edges.push(GraphEdge { child: child_idx, parent: parent_idx, merge: pi > 0 });
                }
            }
        }
    }
    edges
}

/// One drawable piece inside a single row (y measured from the row top, `ROW_H` tall, node centre at `ROW_H / 2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    /// Straight vertical run (through-line or the straight half of an edge into/out of the node).
    Vertical { x: f32, y0: f32, y1: f32, color_lane: usize },
    /// Curve from the top edge (at a child lane's x) into this row's node.
    TopCurve { from_x: f32, to_x: f32, color_lane: usize },
    /// Curve from this row's node out to the bottom edge (at a parent lane's x).
    BottomCurve { from_x: f32, to_x: f32, color_lane: usize },
    /// Merge edge leaving the node: horizontal at node height, then bending down into the parent lane.
    MergeOut { from_x: f32, to_x: f32, color_lane: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowGeometry {
    pub segments: Vec<Segment>,
    pub node_x: f32,
    pub node_lane: usize,
}

/// Edge colour lane: merge edges take the parent's lane colour, everything else the child's
/// (`edgeColor` in GraphView.vue).
fn edge_color_lane(commits: &[CommitNode], edge: &GraphEdge) -> usize {
    if edge.merge {
        commits[edge.parent].lane
    } else {
        commits[edge.child].lane
    }
}

pub fn row_geometry(commits: &[CommitNode], edges: &[GraphEdge], idx: usize) -> RowGeometry {
    let commit = &commits[idx];
    let nx = node_x(commit.lane);
    let mut segments = Vec::new();
    for edge in edges {
        let color_lane = edge_color_lane(commits, edge);
        if edge.child < idx && edge.parent > idx {
            // Through-line: the edge passes this row on the child's lane.
            segments.push(Segment::Vertical { x: node_x(commits[edge.child].lane), y0: 0.0, y1: ROW_H, color_lane });
        }
        if edge.parent == idx && edge.child < idx {
            let child_x = node_x(commits[edge.child].lane);
            if (child_x - nx).abs() < 0.5 {
                segments.push(Segment::Vertical { x: nx, y0: 0.0, y1: ROW_H / 2.0, color_lane });
            } else {
                segments.push(Segment::TopCurve { from_x: child_x, to_x: nx, color_lane });
            }
        }
        if edge.child == idx && edge.parent > idx {
            let parent_x = node_x(commits[edge.parent].lane);
            if edge.merge {
                if (parent_x - nx).abs() < 0.5 {
                    segments.push(Segment::Vertical { x: nx, y0: ROW_H / 2.0, y1: ROW_H, color_lane });
                } else {
                    segments.push(Segment::MergeOut { from_x: nx, to_x: parent_x, color_lane });
                }
            } else if (parent_x - nx).abs() < 0.5 {
                segments.push(Segment::Vertical { x: nx, y0: ROW_H / 2.0, y1: ROW_H, color_lane });
            } else {
                segments.push(Segment::BottomCurve { from_x: nx, to_x: parent_x, color_lane });
            }
        }
    }
    RowGeometry { segments, node_x: nx, node_lane: commit.lane }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cano_core::git::log::assign_lanes;

    fn commit(hash: &str, parents: &[&str]) -> CommitNode {
        CommitNode {
            hash: hash.into(),
            short_hash: hash[..hash.len().min(7)].into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "A".into(),
            author_email: None,
            date: String::new(),
            subject: hash.into(),
            has_body: None,
            refs: Vec::new(),
            lane: 0,
        }
    }

    fn setup(specs: &[(&str, &[&str])]) -> Vec<CommitNode> {
        let mut commits: Vec<CommitNode> = specs.iter().map(|(h, p)| commit(h, p)).collect();
        assign_lanes(&mut commits);
        commits
    }

    #[test]
    fn linear_chain_is_one_vertical_through_the_nodes() {
        let commits = setup(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        let edges = build_edges(&commits);
        assert_eq!(edges.len(), 2);
        let geo = row_geometry(&commits, &edges, 1);
        assert_eq!(geo.node_lane, 0);
        assert!(geo.segments.iter().all(|s| matches!(s, Segment::Vertical { x, .. } if (*x - geo.node_x).abs() < 0.5)));
        assert_eq!(geo.segments.len(), 2, "top half in, bottom half out");
    }

    #[test]
    fn merge_row_has_merge_out_and_rejoin_row_has_top_curve() {
        // m merges a (first parent, lane 0) and b (lane 1); both rejoin at c.
        let commits = setup(&[("m", &["a", "b"]), ("a", &["c"]), ("b", &["c"]), ("c", &[])]);
        assert_eq!(commits.iter().map(|c| c.lane).collect::<Vec<_>>(), vec![0, 0, 1, 0]);
        let edges = build_edges(&commits);
        assert!(edges.iter().any(|e| e.merge), "m->b is the merge edge");

        let m_geo = row_geometry(&commits, &edges, 0);
        assert!(
            m_geo.segments.iter().any(|s| matches!(s, Segment::MergeOut { from_x, to_x, .. } if *to_x > *from_x)),
            "merge stub leaves m toward lane 1: {:?}",
            m_geo.segments
        );
        assert!(
            m_geo.segments.iter().any(|s| matches!(s, Segment::Vertical { y0, .. } if *y0 == ROW_H / 2.0)),
            "first-parent edge leaves m straight down"
        );

        // b's row: a through-line on lane 0 (a->c passes by) and a bottom curve back toward lane 0.
        let b_geo = row_geometry(&commits, &edges, 2);
        assert!(
            b_geo.segments.iter().any(|s| matches!(s, Segment::Vertical { x, y0, y1, .. } if *x == geo_x(0) && *y0 == 0.0 && *y1 == ROW_H)),
            "lane 0 passes straight through b's row: {:?}",
            b_geo.segments
        );
        assert!(b_geo.segments.iter().any(|s| matches!(s, Segment::BottomCurve { color_lane: 1, .. })), "b->c takes the child's colour");

        // c's row: two curves in (lane 0 straight, lane 1 bending home).
        let c_geo = row_geometry(&commits, &edges, 3);
        assert!(c_geo.segments.iter().any(|s| matches!(s, Segment::TopCurve { from_x, .. } if *from_x == geo_x(1))));
    }

    fn geo_x(lane: usize) -> f32 {
        node_x(lane)
    }

    #[test]
    fn graph_width_grows_with_the_widest_lane() {
        let commits = setup(&[("m", &["a", "b"]), ("a", &["c"]), ("b", &["c"]), ("c", &[])]);
        // (max_lane 1 + 1) * 32 + 4 = 68, clamped to GRAPH_MIN_W 80, plus GRAPH_PAD 4.
        assert_eq!(graph_width(&commits), 84.0);
        let linear = setup(&[("a", &[])]);
        assert!(graph_width(&linear) >= GRAPH_MIN_W);
    }
}
