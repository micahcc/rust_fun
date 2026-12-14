use std::ops::Mul;

/// An f64 approximation stored as a rounded f32 and an f32 residual.
/// Values that round to infinity on the first cast cannot be recovered.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FakeF64 {
    hi: f32,
    lo: f32,
}

impl FakeF64 {
    pub fn parts(self) -> (f32, f32) {
        (self.hi, self.lo)
    }

    /// Multiply the stored approximations, returning the result before repacking.
    pub fn mul_wide(self, rhs: Self) -> f64 {
        let (a, b) = (f64::from(self.hi), f64::from(self.lo));
        let (c, d) = (f64::from(rhs.hi), f64::from(rhs.lo));
        // Each finite f32-by-f32 product fits exactly in f64. Sum the smaller
        // terms before adding the leading product, but the sums can still round.
        a * c + (a * d + b * c + b * d)
    }
}

impl From<f64> for FakeF64 {
    fn from(x: f64) -> Self {
        let hi = x as f32;
        let lo = (x - f64::from(hi)) as f32;
        Self { hi, lo }
    }
}

impl From<FakeF64> for f64 {
    fn from(x: FakeF64) -> Self {
        f64::from(x.hi) + f64::from(x.lo)
    }
}

impl Mul for FakeF64 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self::from(self.mul_wide(rhs))
    }
}

const FACTOR: f64 = 1.2345678901234567;
const CYCLES: usize = 4;

fn show(x: f64) {
    let encoded = FakeF64::from(x);
    let (hi, lo) = encoded.parts();
    println!("\nx = {x:.17e}    hi = {hi:.9e}    lo = {lo:.9e}");
    println!("  hi-only error: {:+.6e}", f64::from(hi) - x);
    let mut current = x;
    for cycle in 1..=CYCLES {
        let next = f64::from(FakeF64::from(current));
        println!(
            "  cycle {cycle}: {next:.17e}  error {:+.6e}  change {:+.6e}  matches input bits: {}",
            next - x,
            next - current,
            next.to_bits() == x.to_bits()
        );
        current = next;
    }

    let rhs = FakeF64::from(FACTOR);
    let reference = x * FACTOR;
    let high_only = f64::from(hi) * f64::from(rhs.parts().0);
    let reconstructed = f64::from(encoded) * f64::from(rhs);
    let wide = encoded.mul_wide(rhs);
    let packed = f64::from(encoded * rhs);
    println!("  product reference (f64): {reference:.17e}");
    println!(
        "  product errors: hi-only {:+.6e}  reconstructed inputs {:+.6e}  factored {:+.6e}  repacked {:+.6e}",
        high_only - reference,
        reconstructed - reference,
        wide - reference,
        packed - reference
    );
    println!("  change from repacking product: {:+.6e}", packed - wide);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).peekable();
    println!("Signed errors = computed minus f64 reference; multiplier = {FACTOR:.17e}");
    if args.peek().is_none() {
        for x in [
            -f64::MAX,
            -1e30,
            -std::f64::consts::PI,
            -0.0,
            f64::from_bits(1),
            1e-46,
            1e-44,
            f64::from(f32::MIN_POSITIVE),
            1e-30,
            0.1,
            1.0 - f64::EPSILON / 2.0,
            1.0 + f64::EPSILON,
            1.0 + 2.0_f64.powi(-24) + f64::EPSILON,
            std::f64::consts::PI,
            1e30,
            f64::from(f32::MAX),
            1e39,
            f64::MAX,
        ] {
            show(x);
        }
    } else {
        for arg in args {
            show(arg.parse()?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::FakeF64;

    fn round_trip(x: f64) -> f64 {
        f64::from(FakeF64::from(x))
    }

    #[test]
    fn uses_two_f32s() {
        assert_eq!(std::mem::size_of::<FakeF64>(), 8);
    }

    #[test]
    fn improves_pi_and_stabilizes_on_the_next_pass() {
        let x = std::f64::consts::PI;
        let recovered = round_trip(x);
        let error = (recovered - x).abs();
        assert!(error > 0.0 && error < (f64::from(x as f32) - x).abs());
        assert_eq!(round_trip(recovered).to_bits(), recovered.to_bits());
    }

    #[test]
    fn recovers_a_value_with_a_small_exact_residual() {
        let x = 1.0 + f64::EPSILON;
        assert_eq!(round_trip(x), x);
    }

    #[test]
    fn shows_underflow_and_overflow() {
        assert_eq!(round_trip(1e-46), 0.0);
        assert!(round_trip(1e39).is_nan());
    }

    #[test]
    fn wide_multiplication_keeps_the_low_low_term() {
        let x = 1.0 + 2.0_f64.powi(-26);
        let a = FakeF64::from(x);
        assert_eq!(a.mul_wide(a), 1.0 + 2.0_f64.powi(-25) + f64::EPSILON);
        assert_eq!(f64::from(a * a), round_trip(x * x));
        assert_ne!(f64::from(a * a), a.mul_wide(a));
    }
}
