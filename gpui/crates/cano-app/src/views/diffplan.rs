//! Split/compare row planning — a faithful port of `src/renderer/src/utils/diffPlan.ts`
//! (segments + prefix sums resolved per visible row instead of materializing row wrappers),
//! with the parity fuzz from `tests/unit/diffPlan.test.ts` mirrored in the tests below.

use cano_core::git::diff::DiffLine;

/// `buildPrefix` (virtual.ts): cumulative sums with a leading 0.
fn build_prefix(counts: &[usize]) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(counts.len() + 1);
    prefix.push(0.0);
    for &count in counts {
        let next = prefix.last().copied().unwrap_or(0.0) + count as f64;
        prefix.push(next);
    }
    prefix
}

/// `indexAtOffset` (virtual.ts): the largest index whose prefix is `<= y` (rightmost wins, so
/// zero-span segments are skipped); `0` when nothing qualifies, `segments` when past the end.
fn index_at_offset(prefix: &[f64], y: f64) -> usize {
    let count = prefix.partition_point(|&p| p <= y);
    count.saturating_sub(1)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    /// Source index of the single hunk/meta line this segment renders as one row.
    Hunk { index: usize },
    /// `len` context lines starting at source index `start`.
    Ctx { start: usize, len: usize },
    /// A del-run followed by an add-run; `change` carries the region number on its first row only.
    Change {
        change: Option<usize>,
        del_start: usize,
        del_len: usize,
        add_start: usize,
        add_len: usize,
    },
}

impl Segment {
    fn row_count(&self) -> usize {
        match self {
            Segment::Hunk { .. } => 1,
            Segment::Ctx { len, .. } => *len,
            Segment::Change { del_len, add_len, .. } => (*del_len).max(*add_len),
        }
    }
    fn side_row_count(&self, left: bool) -> usize {
        match self {
            Segment::Hunk { .. } => 1,
            Segment::Ctx { len, .. } => *len,
            Segment::Change {
                del_len, add_len, ..
            } => {
                if left {
                    *del_len
                } else {
                    *add_len
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitPlan {
    pub segments: Vec<Segment>,
    /// `prefix[i]` = first row of segment i; `prefix[segments.len()]` = total row count.
    pub prefix: Vec<f64>,
    pub total_rows: usize,
    /// First row of each change region (change navigation).
    pub change_rows: Vec<usize>,
    /// Row index per source line (-1 for hunk/meta); search hits resolve their row through this.
    pub line_rows: Vec<i32>,
}

pub fn build_split_plan(source: &[DiffLine]) -> SplitPlan {
    let mut segments: Vec<Segment> = Vec::new();
    let mut line_rows = vec![-1i32; source.len()];
    let mut change = 0usize;
    let mut in_change = false;
    let mut i = 0usize;
    while i < source.len() {
        let first = &source[i];
        if first.kind == "meta" {
            // Meta rows render as full-width separators in split mode and deliberately do NOT
            // reset the change run (a meta between del/add does not split the region).
            segments.push(Segment::Hunk { index: i });
            i += 1;
            continue;
        }
        if first.kind == "hunk" {
            segments.push(Segment::Hunk { index: i });
            in_change = false;
            i += 1;
            continue;
        }
        if first.kind != "del" && first.kind != "add" {
            let line_start = i;
            let mut len = 0usize;
            while i < source.len() {
                let kind = source[i].kind;
                if kind == "del" || kind == "add" || kind == "hunk" || kind == "meta" {
                    break;
                }
                len += 1;
                i += 1;
            }
            segments.push(Segment::Ctx {
                start: line_start,
                len,
            });
            in_change = false;
            continue;
        }
        let del_start = i;
        let mut del_len = 0usize;
        while i < source.len() && source[i].kind == "del" {
            del_len += 1;
            i += 1;
        }
        let add_start = i;
        let mut add_len = 0usize;
        while i < source.len() && source[i].kind == "add" {
            add_len += 1;
            i += 1;
        }
        let change_no = if in_change {
            None
        } else {
            let n = change;
            change += 1;
            Some(n)
        };
        // Uneven blocks pair from the top; the longer side's leftovers sit at the bottom.
        segments.push(Segment::Change {
            change: change_no,
            del_start,
            del_len,
            add_start,
            add_len,
        });
        in_change = true;
    }
    let counts: Vec<usize> = segments.iter().map(|s| s.row_count()).collect();
    let prefix = build_prefix(&counts);
    let mut change_rows = Vec::new();
    for (s, segment) in segments.iter().enumerate() {
        let start = prefix[s] as i32;
        match segment {
            Segment::Change {
                change,
                del_start,
                del_len,
                add_start,
                add_len,
            } => {
                if change.is_some() {
                    change_rows.push(start as usize);
                }
                for k in 0..*del_len {
                    line_rows[del_start + k] = start + k as i32;
                }
                for k in 0..*add_len {
                    line_rows[add_start + k] = start + k as i32;
                }
            }
            Segment::Ctx { start: line_start, len } => {
                for k in 0..*len {
                    line_rows[line_start + k] = start + k as i32;
                }
            }
            Segment::Hunk { .. } => {}
        }
    }
    let total_rows = prefix[segments.len()] as usize;
    SplitPlan {
        segments,
        prefix,
        total_rows,
        change_rows,
        line_rows,
    }
}

/// One resolved split-view row (`SideBySideRow`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideRow<'a> {
    pub left: Option<&'a DiffLine>,
    pub right: Option<&'a DiffLine>,
    pub hunk_header: Option<&'a DiffLine>,
    pub change: Option<usize>,
    pub left_index: Option<usize>,
    pub right_index: Option<usize>,
}

impl<'a> SideRow<'a> {
    const EMPTY: SideRow<'a> = SideRow {
        left: None,
        right: None,
        hunk_header: None,
        change: None,
        left_index: None,
        right_index: None,
    };
}

pub fn split_row_at<'a>(plan: &SplitPlan, source: &'a [DiffLine], index: usize) -> SideRow<'a> {
    if plan.segments.is_empty() {
        return SideRow::EMPTY;
    }
    let segment_index = index_at_offset(&plan.prefix, index as f64).min(plan.segments.len() - 1);
    let offset = index - plan.prefix[segment_index] as usize;
    match &plan.segments[segment_index] {
        Segment::Hunk { index } => SideRow {
            hunk_header: source.get(*index),
            ..SideRow::EMPTY
        },
        Segment::Ctx { start, .. } => {
            let Some(line) = source.get(start + offset) else {
                return SideRow::EMPTY;
            };
            SideRow {
                left: Some(line),
                right: Some(line),
                left_index: Some(start + offset),
                right_index: Some(start + offset),
                ..SideRow::EMPTY
            }
        }
        Segment::Change {
            change,
            del_start,
            del_len,
            add_start,
            add_len,
        } => {
            let left = if offset < *del_len {
                source.get(del_start + offset)
            } else {
                None
            };
            let right = if offset < *add_len {
                source.get(add_start + offset)
            } else {
                None
            };
            SideRow {
                left,
                right,
                change: if offset == 0 { *change } else { None },
                left_index: left.map(|_| del_start + offset),
                right_index: right.map(|_| add_start + offset),
                ..SideRow::EMPTY
            }
        }
    }
}

/// Compare view prefixes (`ComparePlan`): per side, `prefix[i]` = first side row of segment i.
#[derive(Debug, Clone, PartialEq)]
pub struct ComparePlan {
    pub left: Vec<f64>,
    pub right: Vec<f64>,
}

pub fn build_compare_plan(plan: &SplitPlan) -> ComparePlan {
    let counts = |left: bool| plan.segments.iter().map(|s| s.side_row_count(left)).collect::<Vec<_>>();
    ComparePlan {
        left: build_prefix(&counts(true)),
        right: build_prefix(&counts(false)),
    }
}

/// Fractional side offset at the shared scroll `row` (interpolated inside the segment), used to
/// keep compare panes in step. Both prefixes must be in the same unit (plan rows or visual rows).
pub fn compare_side_offset(layout_prefix: &[f64], side_prefix: &[f64], row: f64) -> f64 {
    let count = layout_prefix.len() as i64 - 1;
    if count <= 0 || row <= 0.0 {
        return 0.0;
    }
    let count = count as usize;
    if row >= layout_prefix[count] {
        return side_prefix[count];
    }
    let s = index_at_offset(layout_prefix, row).min(count - 1);
    let start = layout_prefix[s];
    let span = layout_prefix[s + 1] - start;
    let side_span = side_prefix[s + 1] - side_prefix[s];
    side_prefix[s] + ((row - start) / span) * side_span
}

/// One resolved compare-view row (`CompareRow`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompareRow<'a> {
    pub line: Option<&'a DiffLine>,
    pub hunk_header: Option<&'a DiffLine>,
    pub index: Option<usize>,
    /// Split segment index, or -1 for an empty plan.
    pub segment: i64,
}

pub fn compare_row_at<'a>(
    plan: &SplitPlan,
    source: &'a [DiffLine],
    side_prefix: &[f64],
    left: bool,
    side_row: usize,
) -> CompareRow<'a> {
    if plan.segments.is_empty() {
        return CompareRow {
            line: None,
            hunk_header: None,
            index: None,
            segment: -1,
        };
    }
    let s = index_at_offset(side_prefix, side_row as f64).min(plan.segments.len() - 1);
    let offset = side_row - side_prefix[s] as usize;
    let segment = s as i64;
    match &plan.segments[s] {
        Segment::Hunk { index } => CompareRow {
            line: None,
            hunk_header: source.get(*index),
            index: None,
            segment,
        },
        Segment::Ctx { start, .. } => CompareRow {
            line: source.get(start + offset),
            hunk_header: None,
            index: Some(start + offset),
            segment,
        },
        Segment::Change {
            del_start,
            add_start,
            ..
        } => {
            let (start, len_ok) = if left {
                (*del_start, offset)
            } else {
                (*add_start, offset)
            };
            let _ = len_ok;
            CompareRow {
                line: source.get(start + offset),
                hunk_header: None,
                index: Some(start + offset),
                segment,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference row mapping from diffPlan.test.ts, deliberately a second simple version.
    /// Rows carry source indices (the TS test compares object identity).
    #[derive(Debug, PartialEq)]
    struct RefRow {
        left: Option<usize>,
        right: Option<usize>,
        hunk_header: Option<usize>,
        change: Option<usize>,
    }

    fn reference_rows(lines: &[DiffLine]) -> Vec<RefRow> {
        let mut rows = Vec::new();
        let mut change = 0usize;
        let mut in_change = false;
        let mut i = 0usize;
        while i < lines.len() {
            let kind = lines[i].kind;
            if kind == "meta" {
                rows.push(RefRow {
                    left: None,
                    right: None,
                    hunk_header: Some(i),
                    change: None,
                });
                i += 1;
                continue;
            }
            if kind == "hunk" {
                rows.push(RefRow {
                    left: None,
                    right: None,
                    hunk_header: Some(i),
                    change: None,
                });
                in_change = false;
                i += 1;
                continue;
            }
            if kind != "del" {
                if kind == "add" {
                    rows.push(RefRow {
                        left: None,
                        right: Some(i),
                        hunk_header: None,
                        change: if in_change { None } else { let n = change; change += 1; Some(n) },
                    });
                    in_change = true;
                    i += 1;
                    continue;
                }
                let ctx = if kind == "ctx" { Some(i) } else { None };
                rows.push(RefRow {
                    left: ctx,
                    right: ctx,
                    hunk_header: None,
                    change: None,
                });
                in_change = false;
                i += 1;
                continue;
            }
            let del_start = i;
            while i < lines.len() && lines[i].kind == "del" {
                i += 1;
            }
            let del_len = i - del_start;
            let add_start = i;
            while i < lines.len() && lines[i].kind == "add" {
                i += 1;
            }
            let add_len = i - add_start;
            for p in 0..del_len.max(add_len) {
                let row = RefRow {
                    left: if p < del_len { Some(del_start + p) } else { None },
                    right: if p < add_len { Some(add_start + p) } else { None },
                    hunk_header: None,
                    change: None,
                };
                let row = if !in_change {
                    let n = change;
                    change += 1;
                    in_change = true;
                    RefRow { change: Some(n), ..row }
                } else {
                    row
                };
                rows.push(row);
            }
        }
        rows
    }

    struct Mulberry32(u32);
    impl Mulberry32 {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x6D2B79F5);
            let mut t = self.0;
            t = (t ^ (t >> 15)).wrapping_mul(1 | t);
            t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
            ((t ^ (t >> 14)) as f64) / 4294967296.0
        }
    }

    const TYPES: [&str; 5] = ["ctx", "add", "del", "hunk", "meta"];

    fn random_lines(random: &mut Mulberry32) -> Vec<DiffLine> {
        let length = (random.next() * 40.0) as usize;
        (0..length)
            .map(|k| {
                let kind = TYPES[(random.next() * TYPES.len() as f64) as usize];
                DiffLine {
                    kind: leak_kind(kind),
                    old_no: Some(k as u32),
                    new_no: Some(k as u32),
                    ..line_text(kind, k)
                }
            })
            .collect()
    }

    fn leak_kind(kind: &str) -> &'static str {
        match kind {
            "ctx" => "ctx",
            "add" => "add",
            "del" => "del",
            "hunk" => "hunk",
            _ => "meta",
        }
    }

    fn line_text(kind: &str, k: usize) -> DiffLine {
        DiffLine {
            kind: leak_kind(kind),
            old_no: Some(k as u32),
            new_no: Some(k as u32),
            text: format!("{kind}-{k}"),
        }
    }

    #[test]
    fn split_plan_matches_reference_on_random_diffs() {
        let mut random = Mulberry32(12345);
        for _ in 0..400 {
            let lines = random_lines(&mut random);
            let expected = reference_rows(&lines);
            let plan = build_split_plan(&lines);
            assert_eq!(plan.total_rows, expected.len());
            for (row, want) in expected.iter().enumerate() {
                let got = split_row_at(&plan, &lines, row);
                let got_ref = RefRow {
                    left: got.left_index,
                    right: got.right_index,
                    hunk_header: got.hunk_header.map(|h| source_index(&lines, h)),
                    change: got.change,
                };
                assert_eq!(got_ref, *want, "row {row}");
            }
            for (index, source) in lines.iter().enumerate() {
                if source.kind == "hunk" || source.kind == "meta" {
                    assert_eq!(plan.line_rows[index], -1);
                    continue;
                }
                let first_row = expected
                    .iter()
                    .position(|r| r.left == Some(index) || r.right == Some(index))
                    .unwrap();
                assert_eq!(plan.line_rows[index] as usize, first_row);
            }
            let expected_change_rows: Vec<usize> = expected
                .iter()
                .enumerate()
                .filter(|(_, r)| r.change.is_some())
                .map(|(i, _)| i)
                .collect();
            assert_eq!(plan.change_rows, expected_change_rows);
        }
    }

    fn source_index(lines: &[DiffLine], line: &DiffLine) -> usize {
        lines.iter().position(|l| std::ptr::eq(l, line)).unwrap()
    }

    #[test]
    fn uneven_change_block_pads_the_shorter_side() {
        let lines = vec![
            DiffLine { kind: "del", old_no: Some(1), new_no: None, text: "-a".into() },
            DiffLine { kind: "add", old_no: None, new_no: Some(1), text: "+b".into() },
            DiffLine { kind: "add", old_no: None, new_no: Some(2), text: "+c".into() },
        ];
        let plan = build_split_plan(&lines);
        assert_eq!(plan.total_rows, 2);
        let row0 = split_row_at(&plan, &lines, 0);
        assert_eq!(row0.left_index, Some(0));
        assert_eq!(row0.right_index, Some(1));
        assert_eq!(row0.change, Some(0));
        let row1 = split_row_at(&plan, &lines, 1);
        assert_eq!(row1.left, None);
        assert_eq!(row1.right_index, Some(2));
        assert_eq!(row1.change, None);
        assert_eq!(plan.line_rows, [0, 0, 1]);
    }

    #[test]
    fn compare_lists_each_side_in_order() {
        let mut random = Mulberry32(777);
        for _ in 0..400 {
            let lines = random_lines(&mut random);
            let plan = build_split_plan(&lines);
            let compare = build_compare_plan(&plan);
            let count = plan.segments.len();
            for (left, prefix, hidden) in [(true, &compare.left, "add"), (false, &compare.right, "del")] {
                let expected: Vec<usize> = lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.kind != hidden)
                    .map(|(i, _)| i)
                    .collect();
                assert_eq!(prefix[count] as usize, expected.len());
                for (row, &want_index) in expected.iter().enumerate() {
                    let got = compare_row_at(&plan, &lines, prefix, left, row);
                    let want = &lines[want_index];
                    if want.kind == "hunk" || want.kind == "meta" {
                        assert!(std::ptr::eq(got.hunk_header.unwrap(), want));
                    } else {
                        assert!(std::ptr::eq(got.line.unwrap(), want));
                        assert_eq!(got.index, Some(want_index));
                    }
                }
            }
        }
    }

    #[test]
    fn compare_offset_is_monotonic_and_lands_on_boundaries() {
        let mut random = Mulberry32(4242);
        for _ in 0..200 {
            let lines = random_lines(&mut random);
            let plan = build_split_plan(&lines);
            let compare = build_compare_plan(&plan);
            let count = plan.segments.len();
            for prefix in [&compare.left, &compare.right] {
                assert_eq!(compare_side_offset(&plan.prefix, prefix, 0.0), 0.0);
                assert_eq!(
                    compare_side_offset(&plan.prefix, prefix, plan.total_rows as f64),
                    prefix[count]
                );
                let mut previous = 0.0;
                let mut row = 0.0;
                while row <= plan.total_rows as f64 {
                    let offset = compare_side_offset(&plan.prefix, prefix, row);
                    assert!(offset >= previous);
                    previous = offset;
                    row += 0.25;
                }
                for s in 0..count {
                    assert_eq!(compare_side_offset(&plan.prefix, prefix, plan.prefix[s]), prefix[s]);
                }
            }
        }
    }
}
