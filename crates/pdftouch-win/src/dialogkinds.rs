pub fn two_column_layout(
    left_width: i32,
    right_width: i32,
    left_count: usize,
    right_count: usize,
    margin: i32,
    gap: i32,
    row_height: i32,
) -> (i32, i32) {
    let left_width = left_width.max(1);
    let right_width = right_width.max(1);
    let left_room = i64::from(margin).saturating_mul(2);
    let width = i64::from(left_width)
        .saturating_add(i64::from(right_width))
        .saturating_add(i64::from(gap))
        .saturating_add(left_room)
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let left_count = i64::try_from(left_count).unwrap_or(i64::MAX);
    let right_count = i64::try_from(right_count).unwrap_or(i64::MAX);
    let left_height = left_count
        .saturating_mul(i64::from(row_height).saturating_add(i64::from(gap)))
        .saturating_add(i64::from(margin));
    let right_height = right_count
        .saturating_mul(i64::from(row_height).saturating_add(i64::from(gap)))
        .saturating_add(i64::from(margin));
    let height = left_height
        .max(right_height)
        .saturating_add(i64::from(row_height).saturating_mul(2))
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    (width, height)
}

pub fn spin_step(current: f64, delta: i32, min: f64, max: f64, step: f64) -> f64 {
    if !current.is_finite() || !step.is_finite() || step <= 0.0 {
        return min.clamp(min, max);
    }
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    (current + f64::from(delta) * step).clamp(low, high)
}

/// The width of one of two fields that stand side by side with `gap` between them.
pub fn half_width(full: i32, gap: i32) -> i32 {
    full.saturating_sub(gap).max(2) / 2
}

/// The width of a box that may be capped (`narrow`) and may carry a unit after it, which takes
/// `unit` and one `gap`.
pub fn box_width(width: i32, narrow: Option<i32>, unit: Option<i32>, gap: i32) -> i32 {
    let mut width = width.max(1);
    if let Some(cap) = narrow {
        width = width.min(cap.max(1));
    }
    if let Some(unit) = unit {
        width = width.saturating_sub(unit.saturating_add(gap)).max(1);
    }
    width
}

pub fn rgb_to_colorref(rgb: [u8; 3]) -> u32 {
    u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16)
}

pub fn colorref_to_rgb(color: u32) -> [u8; 3] {
    [
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_layout_has_two_sized_columns() {
        let (width, height) = two_column_layout(300, 404, 4, 3, 18, 8, 22);
        assert_eq!(width, 748);
        assert!(height >= 100);
    }

    #[test]
    fn spin_steps_and_clamps_both_limits() {
        assert_eq!(spin_step(1.0, 1, 1.0, 999.0, 1.0), 2.0);
        assert_eq!(spin_step(998.0, 2, 1.0, 999.0, 1.0), 999.0);
        assert_eq!(spin_step(2.0, -9, 1.0, 999.0, 1.0), 1.0);
    }

    #[test]
    fn two_fields_side_by_side_share_the_width() {
        assert_eq!(half_width(300, 8), 146);
        assert_eq!(half_width(0, 8), 1);
    }

    #[test]
    fn narrow_and_unit_boxes_shrink_but_never_vanish() {
        assert_eq!(box_width(300, Some(120), None, 8), 120);
        assert_eq!(box_width(300, None, Some(30), 8), 262);
        assert_eq!(box_width(300, Some(120), Some(30), 8), 82);
        assert_eq!(box_width(10, None, Some(30), 8), 1);
    }

    #[test]
    fn colorref_uses_bgr_byte_order() {
        assert_eq!(rgb_to_colorref([12, 34, 56]), 0x0038_220c);
        assert_eq!(colorref_to_rgb(0x0038_220c), [12, 34, 56]);
    }
}
