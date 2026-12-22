//! Columns of text on a page, from the geometry alone (no PDF). [`regions`] cuts the pieces of
//! a page into groups to be read one after the other: what is above, the left column, the right
//! column, what is below. It is meant to be careful: without clear evidence of columns there is
//! one group, everything in the order given.
//!
//! A column boundary is a vertical gutter left of an edge where many pieces start, empty over a
//! run of consecutive rows, with long lines of running text on both sides. Rows of tables and
//! forms have short cells on at least one side and so stay whole.

/// The narrowest gutter, in ems (of the median text size).
const GUTTER_EM: f64 = 0.8;
/// A column needs this many rows on each side.
const MIN_ROWS: usize = 5;
/// Of which this many must lie beside the other side's rows.
const MIN_BESIDE: usize = 3;
/// The median line of a column is at least this wide, in ems.
const MIN_WIDTH_EM: f64 = 10.0;
/// And at least this many characters long.
const MIN_CHARS: usize = 20;
/// Half the lines of a column reach this part of its widest line.
const FILL: f64 = 0.7;
/// A vertical gap of more ems than this ends a run of rows.
const BREAK_EM: f64 = 4.0;
/// How far a start may be from the edge it belongs to, in points.
const EDGE: f64 = 2.0;
/// The most edges tried as a boundary (the most used ones).
const MAX_EDGES: usize = 12;
/// How deep a part is cut again (three or four columns, sections with other boundaries).
const MAX_DEPTH: usize = 4;

/// One piece of text, as far as its place matters.
#[derive(Debug, Clone, Copy)]
pub(super) struct Span {
    pub x: f64,
    /// Where it ends; `None` when unknown.
    pub right: Option<f64>,
    pub baseline: f64,
    pub size: f64,
    pub chars: usize,
    /// Written left to right, not turned.
    pub upright: bool,
}

/// Pieces that run on without a gap of a gutter's width.
struct Segment {
    x: f64,
    right: Option<f64>,
    chars: usize,
    pieces: Vec<usize>,
}

/// The segments on one baseline.
struct Row {
    baseline: f64,
    segments: Vec<Segment>,
}

/// A part of the rows: kept together, or one of the two sides of a boundary.
enum Part {
    Stretch(Vec<Row>),
    Columns(Vec<Row>, Vec<Row>),
}

/// The pieces (by position in `spans`) in groups, in reading order; inside a group they are
/// in the order given. Turned pieces and pieces at no finite place take no part in the search
/// and go with the piece before them.
pub(super) fn regions(spans: &[Span]) -> Vec<Vec<usize>> {
    let all = || vec![(0..spans.len()).collect::<Vec<usize>>()];
    let usable = |span: &Span| {
        span.upright && span.x.is_finite() && span.baseline.is_finite() && span.size.is_finite()
    };
    let mut sizes: Vec<f64> = spans.iter().filter(|s| usable(s)).map(|s| s.size).collect();
    sizes.sort_by(f64::total_cmp);
    let Some(em) = sizes.get(sizes.len() / 2).map(|size| size.max(1.0)) else {
        return all();
    };
    let mut found = Vec::new();
    cut(rows(spans, &usable, em), em, 0, &mut found);
    if found.len() < 2 {
        return all();
    }
    let mut group: Vec<Option<usize>> = vec![None; spans.len()];
    for (number, pieces) in found.iter().enumerate() {
        for &piece in pieces {
            if let Some(slot) = group.get_mut(piece) {
                *slot = Some(number);
            }
        }
    }
    let mut result: Vec<Vec<usize>> = vec![Vec::new(); found.len()];
    let mut last = group.iter().copied().flatten().next().unwrap_or(0);
    for (piece, number) in group.into_iter().enumerate() {
        last = number.unwrap_or(last);
        if let Some(members) = result.get_mut(last) {
            members.push(piece);
        }
    }
    result
}

/// The usable pieces as rows from the top down, each row as segments from the left.
fn rows(spans: &[Span], usable: &dyn Fn(&Span) -> bool, em: f64) -> Vec<Row> {
    let mut sorted: Vec<(usize, Span)> = spans
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, span)| usable(span))
        .collect();
    sorted.sort_by(|a, b| b.1.baseline.total_cmp(&a.1.baseline));
    let mut grouped: Vec<Vec<(usize, Span)>> = Vec::new();
    for (at, span) in sorted {
        let joins = grouped
            .last()
            .and_then(|row| row.first())
            .is_some_and(|(_, first)| {
                let size = first.size.min(span.size).max(1.0);
                first.baseline - span.baseline <= size * 0.5
            });
        match grouped.last_mut() {
            Some(row) if joins => row.push((at, span)),
            _ => grouped.push(vec![(at, span)]),
        }
    }
    grouped
        .into_iter()
        .map(|mut pieces| {
            let baseline = pieces.first().map_or(0.0, |(_, span)| span.baseline);
            pieces.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
            let mut segments: Vec<Segment> = Vec::new();
            for (at, span) in pieces {
                let right = span.right.filter(|r| r.is_finite() && *r >= span.x);
                match segments.last_mut() {
                    Some(segment)
                        if segment
                            .right
                            .is_some_and(|end| span.x < end + em * GUTTER_EM) =>
                    {
                        segment.right = right.zip(segment.right).map(|(a, b)| a.max(b));
                        segment.chars = segment.chars.saturating_add(span.chars);
                        segment.pieces.push(at);
                    }
                    _ => segments.push(Segment {
                        x: span.x,
                        right,
                        chars: span.chars,
                        pieces: vec![at],
                    }),
                }
            }
            Row { baseline, segments }
        })
        .collect()
}

/// Append the groups of these rows to `found`.
fn cut(rows: Vec<Row>, em: f64, depth: usize, found: &mut Vec<Vec<usize>>) {
    let edge = (depth < MAX_DEPTH).then(|| best_edge(&rows, em)).flatten();
    let Some(edge) = edge else {
        let pieces: Vec<usize> = rows
            .into_iter()
            .flat_map(|row| row.segments)
            .flat_map(|segment| segment.pieces)
            .collect();
        if !pieces.is_empty() {
            found.push(pieces);
        }
        return;
    };
    for part in split(rows, edge, em) {
        match part {
            Part::Stretch(rows) => cut(rows, em, depth + 1, found),
            Part::Columns(left, right) => {
                cut(left, em, depth + 1, found);
                cut(right, em, depth + 1, found);
            }
        }
    }
}

/// The edge that puts the most segments into columns, if any does.
fn best_edge(rows: &[Row], em: f64) -> Option<f64> {
    if rows.len() < MIN_ROWS {
        return None;
    }
    let mut starts: Vec<f64> = rows
        .iter()
        .flat_map(|row| row.segments.iter().map(|segment| segment.x))
        .collect();
    starts.sort_by(f64::total_cmp);
    // (edge, how many start there)
    let mut edges: Vec<(f64, usize)> = Vec::new();
    for x in starts {
        match edges.last_mut() {
            Some((edge, count)) if x - *edge <= EDGE => *count += 1,
            _ => edges.push((x, 1)),
        }
    }
    edges.retain(|(_, count)| *count >= MIN_ROWS);
    edges.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.total_cmp(&b.0)));
    let mut best: Option<(usize, f64)> = None;
    for &(edge, _) in edges.iter().take(MAX_EDGES) {
        let score: usize = runs(rows, edge, em)
            .filter(|run| is_columns(run, edge, em))
            .map(|run| run.iter().map(|row| row.segments.len()).sum::<usize>())
            .sum();
        if score > 0 && best.is_none_or(|(most, _)| score > most) {
            best = Some((score, edge));
        }
    }
    best.map(|(_, edge)| edge)
}

/// Whether something of this row lies in the gutter left of `edge` (or may: unknown end).
fn crosses(row: &Row, edge: f64, em: f64) -> bool {
    row.segments.iter().any(|segment| {
        segment.x < edge - EDGE
            && segment
                .right
                .is_none_or(|right| right > edge - em * GUTTER_EM)
    })
}

/// Whether a run of rows may go on from `above` to `row`.
fn follows(above: &Row, row: &Row, edge: f64, em: f64) -> bool {
    !crosses(above, edge, em)
        && !crosses(row, edge, em)
        && above.baseline - row.baseline <= em * BREAK_EM
}

/// The longest stretches of rows that leave the gutter empty (a crossing row is one alone).
fn runs(rows: &[Row], edge: f64, em: f64) -> impl Iterator<Item = &[Row]> {
    rows.chunk_by(move |above, row| follows(above, row, edge, em))
}

/// Whether a run is two columns of running text with the boundary at `edge`.
fn is_columns(run: &[Row], edge: f64, em: f64) -> bool {
    if run.len() < MIN_ROWS || run.first().is_none_or(|row| crosses(row, edge, em)) {
        return false;
    }
    let side = |right_side: bool| {
        let mut baselines = Vec::new();
        let mut widths = Vec::new();
        let mut chars = Vec::new();
        for row in run {
            let mut any = false;
            for segment in &row.segments {
                if (segment.x >= edge - EDGE) == right_side {
                    any = true;
                    widths.push(segment.right.map_or(0.0, |right| right - segment.x));
                    chars.push(segment.chars);
                }
            }
            if any {
                baselines.push(row.baseline);
            }
        }
        widths.sort_by(f64::total_cmp);
        chars.sort_unstable();
        (baselines, widths, chars)
    };
    let text = |widths: &[f64], chars: &[usize]| {
        let median = widths.get(widths.len() / 2).copied().unwrap_or(0.0);
        let widest = widths.last().copied().unwrap_or(0.0);
        median >= em * MIN_WIDTH_EM
            && median >= widest * FILL
            && chars.get(chars.len() / 2).copied().unwrap_or(0) >= MIN_CHARS
    };
    // baselines come from the top down
    let beside = |these: &[f64], others: &[f64]| {
        let (Some(&top), Some(&bottom)) = (others.first(), others.last()) else {
            return false;
        };
        these
            .iter()
            .filter(|&&y| y <= top + em && y >= bottom - em)
            .count()
            >= MIN_BESIDE
    };
    let (left, left_widths, left_chars) = side(false);
    let (right, right_widths, right_chars) = side(true);
    left.len() >= MIN_ROWS
        && right.len() >= MIN_ROWS
        && text(&left_widths, &left_chars)
        && text(&right_widths, &right_chars)
        && beside(&left, &right)
        && beside(&right, &left)
}

/// The rows as parts in reading order: the runs that are columns cut at `edge`, what lies
/// between them kept together.
fn split(rows: Vec<Row>, edge: f64, em: f64) -> Vec<Part> {
    let lengths: Vec<(usize, bool)> = runs(&rows, edge, em)
        .map(|run| (run.len(), is_columns(run, edge, em)))
        .collect();
    let mut rows = rows.into_iter();
    let mut parts = Vec::new();
    let mut stretch = Vec::new();
    for (length, columns) in lengths {
        let run = rows.by_ref().take(length);
        if !columns {
            stretch.extend(run);
            continue;
        }
        let mut left = Vec::new();
        let mut right = Vec::new();
        for row in run {
            let baseline = row.baseline;
            let (after, before): (Vec<Segment>, Vec<Segment>) = row
                .segments
                .into_iter()
                .partition(|segment| segment.x >= edge - EDGE);
            for (side, segments) in [(&mut left, before), (&mut right, after)] {
                if !segments.is_empty() {
                    side.push(Row { baseline, segments });
                }
            }
        }
        if !stretch.is_empty() {
            parts.push(Part::Stretch(std::mem::take(&mut stretch)));
        }
        parts.push(Part::Columns(left, right));
    }
    if !stretch.is_empty() {
        parts.push(Part::Stretch(stretch));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(x: f64, baseline: f64, width: f64) -> Span {
        Span {
            x,
            right: Some(x + width),
            baseline,
            size: 10.0,
            chars: (width / 5.0) as usize,
            upright: true,
        }
    }

    /// Two columns drawn row by row: even positions left, odd ones right.
    fn two_columns(rows: usize) -> Vec<Span> {
        (0..rows)
            .flat_map(|row| {
                let y = 700.0 - 12.0 * row as f64;
                [span(50.0, y, 200.0), span(300.0, y - 5.0, 200.0)]
            })
            .collect()
    }

    fn sides(rows: usize) -> Vec<Vec<usize>> {
        vec![
            (0..rows).map(|r| 2 * r).collect(),
            (0..rows).map(|r| 2 * r + 1).collect(),
        ]
    }

    #[test]
    fn two_columns_are_found_from_five_rows_on() {
        assert_eq!(regions(&two_columns(8)), sides(8));
        assert_eq!(regions(&two_columns(5)), sides(5));
        assert_eq!(regions(&two_columns(4)).len(), 1);
    }

    #[test]
    fn headings_and_footers_stay_in_their_place() {
        let mut spans = two_columns(6);
        spans.push(span(50.0, 40.0, 450.0)); // footer, drawn before the heading
        spans.push(span(50.0, 730.0, 450.0));
        let mut expected = vec![vec![13]];
        expected.extend(sides(6));
        expected.push(vec![12]);
        assert_eq!(regions(&spans), expected);
    }

    #[test]
    fn a_footer_far_below_one_column_is_not_part_of_it() {
        let mut spans = two_columns(6);
        spans.push(span(50.0, 40.0, 60.0));
        let mut expected = sides(6);
        expected.push(vec![12]);
        assert_eq!(regions(&spans), expected);
    }

    #[test]
    fn short_cells_and_unknown_ends_are_not_columns() {
        let cells: Vec<Span> = two_columns(8)
            .into_iter()
            .map(|s| {
                if s.x > 100.0 {
                    span(s.x, s.baseline, 40.0)
                } else {
                    s
                }
            })
            .collect();
        assert_eq!(regions(&cells).len(), 1);
        let unknown: Vec<Span> = two_columns(8)
            .into_iter()
            .map(|s| Span { right: None, ..s })
            .collect();
        assert_eq!(regions(&unknown), vec![(0..16).collect::<Vec<_>>()]);
    }

    #[test]
    fn a_turned_or_broken_piece_goes_with_the_piece_before_it() {
        let mut spans = two_columns(6);
        spans.insert(
            2,
            Span {
                upright: false,
                ..span(10.0, 300.0, 300.0)
            },
        );
        spans.push(span(f64::NAN, f64::INFINITY, 1.0));
        let found = regions(&spans);
        assert_eq!(found.len(), 2);
        assert!(found[1].contains(&2) && found[1].contains(&13));
        assert_eq!(found.concat().len(), spans.len());
    }

    #[test]
    fn many_pieces_are_handled_quickly() {
        let mut spans = two_columns(20_000);
        // a full-width line every few rows: many runs
        for row in (0..20_000).step_by(7) {
            spans.push(span(50.0, 700.0 - 12.0 * f64::from(row) - 2.0, 450.0));
        }
        let started = std::time::Instant::now();
        let found = regions(&spans);
        assert_eq!(found.concat().len(), spans.len());
        assert!(started.elapsed().as_secs() < 5);
    }
}
