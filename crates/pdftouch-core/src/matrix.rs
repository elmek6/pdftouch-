//! PDF affine matrices `[a b c d e f]` with the row-vector convention of the PDF spec.

/// An affine transform.
///
/// The PDF convention is `[x y 1] * M`, so composition reads left to right: see
/// [`Matrix::then`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    /// Row 1, column 1.
    pub a: f64,
    /// Row 1, column 2.
    pub b: f64,
    /// Row 2, column 1.
    pub c: f64,
    /// Row 2, column 2.
    pub d: f64,
    /// Horizontal translation.
    pub e: f64,
    /// Vertical translation.
    pub f: f64,
}

/// The transform that changes nothing.
pub const IDENTITY: Matrix = Matrix::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

/// How close two matrices must be for [`Matrix::almost`].
pub const ALMOST_EPS: f64 = 1e-6;

/// Below this, a determinant counts as zero and the matrix has no inverse.
const SINGULAR: f64 = 1e-12;

impl Default for Matrix {
    fn default() -> Self {
        IDENTITY
    }
}

impl Matrix {
    /// The six values in PDF order.
    pub const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    /// Build from the six operands of a `cm` or `Tm` instruction.
    pub const fn from_values(v: [f64; 6]) -> Self {
        Self::new(v[0], v[1], v[2], v[3], v[4], v[5])
    }

    /// `self.then(other)`: apply `self` first, then `other` (PDF: `M' = self x other`).
    #[must_use]
    pub fn then(self, o: Self) -> Self {
        Self::new(
            self.a * o.a + self.b * o.c,
            self.a * o.b + self.b * o.d,
            self.c * o.a + self.d * o.c,
            self.c * o.b + self.d * o.d,
            self.e * o.a + self.f * o.c + o.e,
            self.e * o.b + self.f * o.d + o.f,
        )
    }

    /// The inverse, or `None` for a singular matrix.
    ///
    /// The Python original raises `ZeroDivisionError` here and the interpreter swallows it;
    /// in Rust the absent inverse is part of the type.
    #[must_use]
    pub fn inverse(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < SINGULAR {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Self::new(
            a,
            b,
            c,
            d,
            -(self.e * a + self.f * c),
            -(self.e * b + self.f * d),
        ))
    }

    /// Transform one point.
    pub fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            x * self.a + y * self.c + self.e,
            x * self.b + y * self.d + self.f,
        )
    }

    /// The six values in PDF order.
    pub fn values(self) -> [f64; 6] {
        [self.a, self.b, self.c, self.d, self.e, self.f]
    }

    /// Whether every value is a number that can be written down.
    pub fn is_finite(self) -> bool {
        self.values().iter().all(|value| value.is_finite())
    }

    /// Whether every value is within [`ALMOST_EPS`] of the other matrix.
    pub fn almost(self, o: Self) -> bool {
        self.almost_within(o, ALMOST_EPS)
    }

    /// Whether every value is within `eps` of the other matrix.
    pub fn almost_within(self, o: Self, eps: f64) -> bool {
        self.values()
            .iter()
            .zip(o.values().iter())
            .all(|(p, q)| (p - q).abs() <= eps)
    }

    /// A translation.
    pub const fn translate(tx: f64, ty: f64) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, tx, ty)
    }

    /// A scale about the origin.
    pub const fn scale(sx: f64, sy: f64) -> Self {
        Self::new(sx, 0.0, 0.0, sy, 0.0, 0.0)
    }

    /// A rotation about the origin, in degrees.
    pub fn rotate(deg: f64) -> Self {
        let r = deg.to_radians();
        Self::new(r.cos(), r.sin(), -r.sin(), r.cos(), 0.0, 0.0)
    }

    /// Values shown in a properties panel: position, rotation, shear, scale.
    pub fn decompose(self) -> Decomposed {
        let sx = self.a.hypot(self.b);
        let det = self.a * self.d - self.b * self.c;
        Decomposed {
            x: self.e,
            y: self.f,
            rotate: self.b.atan2(self.a).to_degrees(),
            shear: if det == 0.0 {
                0.0
            } else {
                (self.a * self.c + self.b * self.d).atan2(det).to_degrees()
            },
            scale_x: sx,
            scale_y: if sx == 0.0 { 0.0 } else { det / sx },
        }
    }

    /// Inverse of [`Matrix::decompose`].
    pub fn compose(d: Decomposed) -> Self {
        let r = d.rotate.to_radians();
        let p = d.scale_y * d.shear.to_radians().tan();
        let (cos, sin) = (r.cos(), r.sin());
        Self::new(
            d.scale_x * cos,
            d.scale_x * sin,
            p * cos - d.scale_y * sin,
            p * sin + d.scale_y * cos,
            d.x,
            d.y,
        )
    }
}

/// A matrix as position (pt), rotation and shear (degrees) and scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decomposed {
    /// Horizontal position in points.
    pub x: f64,
    /// Vertical position in points.
    pub y: f64,
    /// Rotation in degrees.
    pub rotate: f64,
    /// Shear in degrees.
    pub shear: f64,
    /// Horizontal scale.
    pub scale_x: f64,
    /// Vertical scale.
    pub scale_y: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_applies_the_left_matrix_first() {
        let scale_then_move = Matrix::scale(2.0, 2.0).then(Matrix::translate(10.0, 0.0));
        assert_eq!(scale_then_move.apply(1.0, 1.0), (12.0, 2.0));
        let move_then_scale = Matrix::translate(10.0, 0.0).then(Matrix::scale(2.0, 2.0));
        assert_eq!(move_then_scale.apply(1.0, 1.0), (22.0, 2.0));
    }

    #[test]
    fn identity_changes_nothing() {
        let m = Matrix::new(2.0, 0.5, -0.5, 3.0, 7.0, -8.0);
        assert!(m.then(IDENTITY).almost(m));
        assert!(IDENTITY.then(m).almost(m));
        assert_eq!(Matrix::default(), IDENTITY);
    }

    #[test]
    fn inverse_undoes_the_transform() {
        let m = Matrix::rotate(30.0)
            .then(Matrix::scale(2.0, 3.0))
            .then(Matrix::translate(5.0, -7.0));
        let back = m.inverse().expect("not singular");
        assert!(m.then(back).almost(IDENTITY));
        assert!(back.then(m).almost(IDENTITY));
    }

    #[test]
    fn a_singular_matrix_has_no_inverse() {
        assert_eq!(Matrix::scale(0.0, 1.0).inverse(), None);
        assert_eq!(Matrix::new(1.0, 2.0, 2.0, 4.0, 0.0, 0.0).inverse(), None);
    }

    #[test]
    fn decompose_and_compose_round_trip() {
        for m in [
            Matrix::translate(10.0, 20.0),
            Matrix::scale(2.0, 3.0),
            Matrix::rotate(45.0),
            Matrix::rotate(-20.0)
                .then(Matrix::scale(1.5, 0.5))
                .then(Matrix::translate(3.0, 4.0)),
            Matrix::new(1.0, 0.0, 0.5, 1.0, 0.0, 0.0),
        ] {
            assert!(
                Matrix::compose(m.decompose()).almost(m),
                "{m:?} -> {:?}",
                m.decompose()
            );
        }
    }

    #[test]
    fn decompose_reads_the_obvious_values() {
        let d = Matrix::scale(2.0, 3.0)
            .then(Matrix::translate(10.0, 20.0))
            .decompose();
        assert_eq!((d.x, d.y), (10.0, 20.0));
        assert!((d.scale_x - 2.0).abs() < ALMOST_EPS);
        assert!((d.scale_y - 3.0).abs() < ALMOST_EPS);
        assert!(d.rotate.abs() < ALMOST_EPS);
        assert!(d.shear.abs() < ALMOST_EPS);

        let d = Matrix::rotate(90.0).decompose();
        assert!((d.rotate - 90.0).abs() < ALMOST_EPS);
    }

    #[test]
    fn a_degenerate_matrix_decomposes_without_dividing_by_zero() {
        let d = Matrix::scale(0.0, 0.0).decompose();
        assert_eq!((d.scale_x, d.scale_y, d.shear), (0.0, 0.0, 0.0));
    }
}
