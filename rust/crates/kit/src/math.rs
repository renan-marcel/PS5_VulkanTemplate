// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The mathematics that `core` leaves out, for numbers of both sizes.

/// What C++ finds in `<cmath>`.
pub trait Math: Copy {
    fn sin(self) -> Self;
    fn cos(self) -> Self;
    fn tan(self) -> Self;
    fn asin(self) -> Self;
    fn acos(self) -> Self;
    fn atan(self) -> Self;
    fn atan2(self, x: Self) -> Self;
    fn exp(self) -> Self;
    fn ln(self) -> Self;
    fn log2(self) -> Self;
    fn log10(self) -> Self;
    fn powf(self, power: Self) -> Self;
    fn sqrt(self) -> Self;
    fn hypot(self, other: Self) -> Self;
    fn tanh(self) -> Self;
    fn floor(self) -> Self;
    fn ceil(self) -> Self;
    fn trunc(self) -> Self;
    /// To the nearest whole number, halves away from zero.
    fn round(self) -> Self;
}

macro_rules! math {
    ($number:ty, $($name:ident($($other:ident)?) = $function:ident),+ $(,)?) => {
        impl Math for $number {
            $(fn $name(self $(, $other: Self)?) -> Self {
                libm::$function(self $(, $other)?)
            })+
        }
    };
}

math!(
    f32,
    sin() = sinf,
    cos() = cosf,
    tan() = tanf,
    asin() = asinf,
    acos() = acosf,
    atan() = atanf,
    atan2(x) = atan2f,
    exp() = expf,
    ln() = logf,
    log2() = log2f,
    log10() = log10f,
    powf(power) = powf,
    sqrt() = sqrtf,
    hypot(other) = hypotf,
    tanh() = tanhf,
    floor() = floorf,
    ceil() = ceilf,
    trunc() = truncf,
    round() = roundf,
);
math!(
    f64,
    sin() = sin,
    cos() = cos,
    tan() = tan,
    asin() = asin,
    acos() = acos,
    atan() = atan,
    atan2(x) = atan2,
    exp() = exp,
    ln() = log,
    log2() = log2,
    log10() = log10,
    powf(power) = pow,
    sqrt() = sqrt,
    hypot(other) = hypot,
    tanh() = tanh,
    floor() = floor,
    ceil() = ceil,
    trunc() = trunc,
    round() = round,
);

/// What is left after taking the nearest whole number of `step` out of `value`.
pub fn remainder(value: f32, step: f32) -> f32 {
    libm::remainderf(value, step)
}
