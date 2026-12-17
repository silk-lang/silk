//! `f32` and `f64` methods that rustc's `std` provides through the platform math library.

#[cfg(vel_rustc)]
extern "C" {
    fn expf(x: f32) -> f32;
    fn exp2f(x: f32) -> f32;
    fn logf(x: f32) -> f32;
    fn log2f(x: f32) -> f32;
    fn log10f(x: f32) -> f32;
    fn sinf(x: f32) -> f32;
    fn cosf(x: f32) -> f32;
    fn tanf(x: f32) -> f32;
    fn asinf(x: f32) -> f32;
    fn acosf(x: f32) -> f32;
    fn atanf(x: f32) -> f32;
    fn sinhf(x: f32) -> f32;
    fn coshf(x: f32) -> f32;
    fn tanhf(x: f32) -> f32;
    fn expm1f(x: f32) -> f32;
    fn log1pf(x: f32) -> f32;
    fn powf(x: f32, y: f32) -> f32;
    fn hypotf(x: f32, y: f32) -> f32;
    fn atan2f(x: f32, y: f32) -> f32;
    fn asinhf(x: f32) -> f32;
    fn acoshf(x: f32) -> f32;
    fn fmaf(x: f32, y: f32, z: f32) -> f32;
    fn exp(x: f64) -> f64;
    fn exp2(x: f64) -> f64;
    fn log(x: f64) -> f64;
    fn log2(x: f64) -> f64;
    fn log10(x: f64) -> f64;
    fn sin(x: f64) -> f64;
    fn cos(x: f64) -> f64;
    fn tan(x: f64) -> f64;
    fn asin(x: f64) -> f64;
    fn acos(x: f64) -> f64;
    fn atan(x: f64) -> f64;
    fn sinh(x: f64) -> f64;
    fn cosh(x: f64) -> f64;
    fn tanh(x: f64) -> f64;
    fn expm1(x: f64) -> f64;
    fn log1p(x: f64) -> f64;
    fn pow(x: f64, y: f64) -> f64;
    fn hypot(x: f64, y: f64) -> f64;
    fn atan2(x: f64, y: f64) -> f64;
    fn asinh(x: f64) -> f64;
    fn acosh(x: f64) -> f64;
    fn fma(x: f64, y: f64, z: f64) -> f64;
}

#[cfg(vel_rustc)]
impl f32 {
    #[inline]
    pub fn exp(self) -> f32 {
        unsafe { expf(self) }
    }

    #[inline]
    pub fn exp2(self) -> f32 {
        unsafe { exp2f(self) }
    }

    #[inline]
    pub fn ln(self) -> f32 {
        unsafe { logf(self) }
    }

    #[inline]
    pub fn log2(self) -> f32 {
        unsafe { log2f(self) }
    }

    #[inline]
    pub fn log10(self) -> f32 {
        unsafe { log10f(self) }
    }

    #[inline]
    pub fn sin(self) -> f32 {
        unsafe { sinf(self) }
    }

    #[inline]
    pub fn cos(self) -> f32 {
        unsafe { cosf(self) }
    }

    #[inline]
    pub fn tan(self) -> f32 {
        unsafe { tanf(self) }
    }

    #[inline]
    pub fn asin(self) -> f32 {
        unsafe { asinf(self) }
    }

    #[inline]
    pub fn acos(self) -> f32 {
        unsafe { acosf(self) }
    }

    #[inline]
    pub fn atan(self) -> f32 {
        unsafe { atanf(self) }
    }

    #[inline]
    pub fn sinh(self) -> f32 {
        unsafe { sinhf(self) }
    }

    #[inline]
    pub fn cosh(self) -> f32 {
        unsafe { coshf(self) }
    }

    #[inline]
    pub fn tanh(self) -> f32 {
        unsafe { tanhf(self) }
    }

    #[inline]
    pub fn exp_m1(self) -> f32 {
        unsafe { expm1f(self) }
    }

    #[inline]
    pub fn ln_1p(self) -> f32 {
        unsafe { log1pf(self) }
    }

    #[inline]
    pub fn powf(self, n: f32) -> f32 {
        unsafe { powf(self, n) }
    }

    #[inline]
    pub fn hypot(self, other: f32) -> f32 {
        unsafe { hypotf(self, other) }
    }

    #[inline]
    pub fn atan2(self, other: f32) -> f32 {
        unsafe { atan2f(self, other) }
    }

    #[inline]
    pub fn mul_add(self, a: f32, b: f32) -> f32 {
        unsafe { fmaf(self, a, b) }
    }

    #[inline]
    pub fn log(self, base: f32) -> f32 {
        self.ln() / base.ln()
    }

    #[inline]
    pub fn sin_cos(self) -> (f32, f32) {
        (self.sin(), self.cos())
    }

    #[inline]
    pub fn asinh(self) -> f32 {
        unsafe { asinhf(self) }
    }

    #[inline]
    pub fn acosh(self) -> f32 {
        unsafe { acoshf(self) }
    }

    #[inline]
    pub fn atanh(self) -> f32 {
        0.5 * ((2.0 * self) / (1.0 - self)).ln_1p()
    }

    #[inline]
    pub fn div_euclid(self, rhs: f32) -> f32 {
        let q = (self / rhs).trunc();
        if self % rhs < 0.0 {
            return if rhs > 0.0 { q - 1.0 } else { q + 1.0 };
        }
        q
    }

    #[inline]
    pub fn rem_euclid(self, rhs: f32) -> f32 {
        let r = self % rhs;
        if r < 0.0 { r + rhs.abs() } else { r }
    }
}

#[cfg(vel_rustc)]
impl f64 {
    #[inline]
    pub fn exp(self) -> f64 {
        unsafe { exp(self) }
    }

    #[inline]
    pub fn exp2(self) -> f64 {
        unsafe { exp2(self) }
    }

    #[inline]
    pub fn ln(self) -> f64 {
        unsafe { log(self) }
    }

    #[inline]
    pub fn log2(self) -> f64 {
        unsafe { log2(self) }
    }

    #[inline]
    pub fn log10(self) -> f64 {
        unsafe { log10(self) }
    }

    #[inline]
    pub fn sin(self) -> f64 {
        unsafe { sin(self) }
    }

    #[inline]
    pub fn cos(self) -> f64 {
        unsafe { cos(self) }
    }

    #[inline]
    pub fn tan(self) -> f64 {
        unsafe { tan(self) }
    }

    #[inline]
    pub fn asin(self) -> f64 {
        unsafe { asin(self) }
    }

    #[inline]
    pub fn acos(self) -> f64 {
        unsafe { acos(self) }
    }

    #[inline]
    pub fn atan(self) -> f64 {
        unsafe { atan(self) }
    }

    #[inline]
    pub fn sinh(self) -> f64 {
        unsafe { sinh(self) }
    }

    #[inline]
    pub fn cosh(self) -> f64 {
        unsafe { cosh(self) }
    }

    #[inline]
    pub fn tanh(self) -> f64 {
        unsafe { tanh(self) }
    }

    #[inline]
    pub fn exp_m1(self) -> f64 {
        unsafe { expm1(self) }
    }

    #[inline]
    pub fn ln_1p(self) -> f64 {
        unsafe { log1p(self) }
    }

    #[inline]
    pub fn powf(self, n: f64) -> f64 {
        unsafe { pow(self, n) }
    }

    #[inline]
    pub fn hypot(self, other: f64) -> f64 {
        unsafe { hypot(self, other) }
    }

    #[inline]
    pub fn atan2(self, other: f64) -> f64 {
        unsafe { atan2(self, other) }
    }

    #[inline]
    pub fn mul_add(self, a: f64, b: f64) -> f64 {
        unsafe { fma(self, a, b) }
    }

    #[inline]
    pub fn log(self, base: f64) -> f64 {
        self.ln() / base.ln()
    }

    #[inline]
    pub fn sin_cos(self) -> (f64, f64) {
        (self.sin(), self.cos())
    }

    #[inline]
    pub fn asinh(self) -> f64 {
        unsafe { asinh(self) }
    }

    #[inline]
    pub fn acosh(self) -> f64 {
        unsafe { acosh(self) }
    }

    #[inline]
    pub fn atanh(self) -> f64 {
        0.5 * ((2.0 * self) / (1.0 - self)).ln_1p()
    }

    #[inline]
    pub fn div_euclid(self, rhs: f64) -> f64 {
        let q = (self / rhs).trunc();
        if self % rhs < 0.0 {
            return if rhs > 0.0 { q - 1.0 } else { q + 1.0 };
        }
        q
    }

    #[inline]
    pub fn rem_euclid(self, rhs: f64) -> f64 {
        let r = self % rhs;
        if r < 0.0 { r + rhs.abs() } else { r }
    }
}
