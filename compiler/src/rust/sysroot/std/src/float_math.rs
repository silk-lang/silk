//! `f32` and `f64` methods that rustc's `std` provides through the platform math library.

#[cfg(silk_rustc)]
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

// rustc's std takes `cbrt` from compiler_builtins' libm rather than the platform library;
// these are ports of that libm's `cbrtf` (FreeBSD msun) and `cbrt` (CORE-MATH, correctly
// rounded) so results match bit for bit.
#[cfg(silk_rustc)]
fn cbrt_f32(x: f32) -> f32 {
    const B1: u32 = 709958130;
    const B2: u32 = 642849266;
    let mut ui: u32 = x.to_bits();
    let mut hx: u32 = ui & 0x7fffffff;
    if hx >= 0x7f800000 {
        return x + x;
    }
    if hx < 0x00800000 {
        if hx == 0 {
            return x;
        }
        ui = (x * f32::from_bits(0x4b800000)).to_bits();
        hx = ui & 0x7fffffff;
        hx = hx / 3 + B2;
    } else {
        hx = hx / 3 + B1;
    }
    ui &= 0x80000000;
    ui |= hx;
    let xd = x as f64;
    let mut t = f32::from_bits(ui) as f64;
    let mut r = t * t * t;
    t = t * (xd + xd + r) / (xd + r + r);
    r = t * t * t;
    t = t * (xd + xd + r) / (xd + r + r);
    t as f32
}

#[cfg(silk_rustc)]
fn cbrt_f64(x: f64) -> f64 {
    let escale: [f64; 3] = [
        1.0,
        f64::from_bits(0x3ff428a2f98d728b),
        f64::from_bits(0x3ff965fea53d6e3d),
    ];
    let c: [f64; 4] = [
        f64::from_bits(0x3fe1b0babccfef9c),
        f64::from_bits(0x3fe2c9a3e94d1da5),
        f64::from_bits(0xbfc4dc30b1a1ddba),
        f64::from_bits(0x3f97a8d3e4ec9b07),
    ];
    let u0: f64 = f64::from_bits(0x3fd5555555555555);
    let u1: f64 = f64::from_bits(0x3fcc71c71c71c71c);
    let rsc: [f64; 6] = [1.0, -1.0, 0.5, -0.5, 0.25, -0.25];
    let off: f64 = f64::from_bits(0x3ca0000000000000);
    let ulp1: f64 = f64::from_bits(0x3cb0000000000000);
    let sig_mask: u64 = (1u64 << 52) - 1;
    let hx: u64 = x.to_bits();
    let mut mant: u64 = hx & sig_mask;
    let sign: u64 = hx >> 63;
    let mut e: u32 = (hx >> 52) as u32 & 0x7ff;
    if ((e + 1) & 0x7ff) < 2 {
        let ix: u64 = hx & !(1u64 << 63);
        if e == 0x7ff || ix == 0 {
            return x + x;
        }
        let nz = ix.leading_zeros() - 11;
        mant <<= nz;
        mant &= sig_mask;
        e = e.wrapping_sub(nz - 1);
    }
    e = e.wrapping_add(3072);
    let cvt1: u64 = mant | (0x3ffu64 << 52);
    let mut cvt5: u64 = cvt1;
    let et: u32 = e / 3;
    let it: u32 = e % 3;
    cvt5 += (it as u64) << 52;
    cvt5 |= sign << 63;
    let zz: f64 = f64::from_bits(cvt5);
    let isc: u64 = escale[it as usize].to_bits() | (sign << 63);
    let z: f64 = f64::from_bits(cvt1);
    let r: f64 = 1.0 / z;
    let rr: f64 = r * rsc[((it as usize) << 1) | sign as usize];
    let z2: f64 = z * z;
    let c0: f64 = c[0] + z * c[1];
    let c2: f64 = c[2] + z * c[3];
    let mut y: f64 = c0 + z2 * c2;
    let mut y2: f64 = y * y;
    let mut h: f64 = y2 * (y * r) - 1.0;
    y -= (h * y) * (u0 - u1 * h);
    y *= f64::from_bits(isc);
    y2 = y * y;
    let mut y2l: f64 = y.mul_add(y, -y2);
    let mut y3: f64 = y2 * y;
    let mut y3l: f64 = y.mul_add(y2, -y3) + y * y2l;
    h = ((y3 - zz) + y3l) * rr;
    let mut dy: f64 = h * (y * u0);
    let mut y1: f64 = y - dy;
    dy = (y - y1) - dy;
    let mut ady: f64 = dy.abs();
    let mut ady0: f64 = (ady - off).abs();
    let mut ady1: f64 = (ady - (ulp1 + off)).abs();
    let tiny75 = f64::from_bits(0x3b40000000000000);
    if ady0 < tiny75 || ady1 < tiny75 {
        y2 = y1 * y1;
        y2l = y1.mul_add(y1, -y2);
        y3 = y2 * y1;
        y3l = y1.mul_add(y2, -y3) + y1 * y2l;
        h = ((y3 - zz) + y3l) * rr;
        dy = h * (y1 * u0);
        y = y1 - dy;
        dy = (y1 - y) - dy;
        y1 = y;
        ady = dy.abs();
        ady0 = (ady - off).abs();
        ady1 = (ady - (ulp1 + off)).abs();
        let tiny98 = f64::from_bits(0x39d0000000000000);
        if ady0 < tiny98 || ady1 < tiny98 {
            let azz: f64 = zz.abs();
            if azz == f64::from_bits(0x4009b78223aa307c) {
                y1 = f64::from_bits(0x3ff79d15d0e8d59c).copysign(zz);
            }
            if azz == f64::from_bits(0x401a202bfc89ddff) {
                y1 = f64::from_bits(0x3ffde87aa837820f).copysign(zz);
            }
        }
    }
    let mut cvt3: u64 = y1.to_bits();
    cvt3 = cvt3.wrapping_add(((et.wrapping_sub(342).wrapping_sub(1023)) as u64) << 52);
    let m0: u64 = cvt3 << 30;
    let m1 = m0 >> 63;
    if (m0 ^ m1) <= (1u64 << 30) {
        let mut cvt4: u64 = y1.to_bits();
        cvt4 = (cvt4 + (164 << 15)) & 0xffffffffffff0000u64;
        if ((f64::from_bits(cvt4) - y1) - dy).abs() < f64::from_bits(0x3c30000000000000)
            || zz.abs() == 1.0
        {
            cvt3 = (cvt3 + (1u64 << 15)) & 0xffffffffffff0000u64;
        }
    }
    f64::from_bits(cvt3)
}

#[cfg(silk_rustc)]
impl f32 {
    #[deprecated(
        since = "1.10.0",
        note = "you probably meant `(self - other).abs()`: this operation is `(self - other).max(0.0)` except that `abs_sub` also propagates NaNs (also known as `fdim` in C). If you truly need the positive difference, consider using that expression or the C function `fdim`, depending on how you wish to handle NaN (please consider filing an issue describing your use-case too)."
    )]
    #[inline]
    pub fn abs_sub(self, other: f32) -> f32 {
        if self <= other { 0.0 } else { self - other }
    }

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
    pub fn cbrt(self) -> f32 {
        cbrt_f32(self)
    }

    #[inline]
    pub fn atan2(self, other: f32) -> f32 {
        unsafe { atan2f(self, other) }
    }

    #[inline]
    pub const fn mul_add(self, a: f32, b: f32) -> f32 {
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

#[cfg(silk_rustc)]
impl f64 {
    #[deprecated(
        since = "1.10.0",
        note = "you probably meant `(self - other).abs()`: this operation is `(self - other).max(0.0)` except that `abs_sub` also propagates NaNs (also known as `fdim` in C). If you truly need the positive difference, consider using that expression or the C function `fdim`, depending on how you wish to handle NaN (please consider filing an issue describing your use-case too)."
    )]
    #[inline]
    pub fn abs_sub(self, other: f64) -> f64 {
        if self <= other { 0.0 } else { self - other }
    }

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
    pub fn cbrt(self) -> f64 {
        cbrt_f64(self)
    }

    #[inline]
    pub fn atan2(self, other: f64) -> f64 {
        unsafe { atan2(self, other) }
    }

    #[inline]
    pub const fn mul_add(self, a: f64, b: f64) -> f64 {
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
