//! Material's colour space: CAM16 hue and chroma over CIE L* tone.
//!
//! Tone is L*, so the tone numbers the Material guidelines quote are what carry the contrast
//! guarantees. [`solve`] reproduces a requested tone and hue exactly and approaches the chroma
//! from above, stepping down until the colour fits inside sRGB. Material's own solver walks the
//! gamut boundary analytically; stepping lands within a quarter unit of chroma of it.
//!
//! Everything here is pure arithmetic and may run on any thread.

#![expect(
    clippy::many_single_char_names,
    reason = "the letters are the ones CAM16 and CIE L*a*b* are published with"
)]

use std::f64::consts::PI;
use std::sync::LazyLock;

/// An opaque sRGB colour with encoded components from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
}

impl Rgb {
    /// A colour from its `0xRRGGBB` value.
    pub fn from_u32(value: u32) -> Self {
        let channel = |shift: u32| f64::from((value >> shift) & 0xff) / 255.0;
        Self {
            r: channel(16),
            g: channel(8),
            b: channel(0),
        }
    }

    fn linear(self) -> [f64; 3] {
        [linearized(self.r), linearized(self.g), linearized(self.b)]
    }

    /// Relative luminance from 0 to 100.
    fn luminance(self) -> f64 {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

/// A colour measured in HCT. Hue is degrees, tone is CIE L* from 0 to 100, and chroma reaches
/// about 120 inside sRGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hct {
    /// CAM16 hue in degrees, from 0 up to 360.
    pub hue: f64,
    /// CAM16 chroma.
    pub chroma: f64,
    /// CIE L*, from 0 to 100.
    pub tone: f64,
}

/// `degrees` brought into 0 up to 360.
pub(crate) fn turn(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0)
}

fn linearized(v: f64) -> f64 {
    100.0
        * if v <= 0.040_449_936 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
}

fn delinearized(component: f64) -> f64 {
    let v = (component / 100.0).clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

const LAB_E: f64 = 216.0 / 24389.0;
const LAB_K: f64 = 24389.0 / 27.0;

fn lab_f(t: f64) -> f64 {
    if t > LAB_E {
        t.cbrt()
    } else {
        (LAB_K * t + 16.0) / 116.0
    }
}

/// Relative luminance, 0 to 100, of a tone.
pub(crate) fn luminance_of(tone: f64) -> f64 {
    let f = (tone + 16.0) / 116.0;
    let cubed = f * f * f;
    100.0
        * if cubed > LAB_E {
            cubed
        } else {
            (116.0 * f - 16.0) / LAB_K
        }
}

/// The tone of a relative luminance from 0 to 100.
pub(crate) fn tone_from(luminance: f64) -> f64 {
    116.0 * lab_f(luminance / 100.0) - 16.0
}

/// CAM16 viewing conditions, fixed to the ones Material measures under: a D65 white point, an
/// L* 50 background and an average surround.
struct Viewing {
    white: f64,
    nbb: f64,
    c: f64,
    nc: f64,
    n: f64,
    fl: f64,
    z: f64,
    discount: [f64; 3],
}

static VIEWING: LazyLock<Viewing> = LazyLock::new(|| {
    let white = to_cam([95.047, 100.0, 108.883]);
    let (f, c) = (1.0, 0.69);
    let background = luminance_of(50.0);
    let adapting = (200.0 / PI) * background / 100.0;
    let d = (f * (1.0 - (1.0 / 3.6) * ((-adapting - 42.0) / 92.0).exp())).clamp(0.0, 1.0);
    let k = 1.0 / (5.0 * adapting + 1.0);
    let k4 = k.powi(4);
    let fl = k4 * adapting + 0.1 * (1.0 - k4) * (1.0 - k4) * (5.0 * adapting).cbrt();
    let n = background / 100.0;
    let nbb = 0.725 / n.powf(0.2);
    let discount = white.map(|w| d * (100.0 / w) + 1.0 - d);
    // The adapted white, `white * discount`, is what each response is measured against.
    let [r, g, b] = white.map(|w| {
        let factor = (fl * (d * 100.0 + (1.0 - d) * w) / 100.0).powf(0.42);
        400.0 * factor / (factor + 27.13)
    });
    Viewing {
        white: (2.0 * r + g + 0.05 * b) * nbb,
        nbb,
        c,
        nc: f,
        n,
        fl,
        z: 1.48 + n.sqrt(),
        discount,
    }
});

fn to_cam([x, y, z]: [f64; 3]) -> [f64; 3] {
    [
        0.401_288 * x + 0.650_173 * y - 0.051_461 * z,
        -0.250_268 * x + 1.204_414 * y + 0.045_854 * z,
        -0.002_079 * x + 0.048_952 * y + 0.953_127 * z,
    ]
}

fn to_xyz([r, g, b]: [f64; 3]) -> [f64; 3] {
    [
        0.412_338_95 * r + 0.357_620_64 * g + 0.180_510_42 * b,
        0.2126 * r + 0.7152 * g + 0.0722 * b,
        0.019_321_41 * r + 0.119_163_82 * g + 0.950_344_78 * b,
    ]
}

fn unadapt(adapted: f64) -> f64 {
    let magnitude = adapted.abs();
    let base = (27.13 * magnitude / (400.0 - magnitude)).max(0.0);
    base.powf(1.0 / 0.42).copysign(adapted)
}

/// The colour with this CAM16 hue and chroma whose luminance is `y`, or nothing when sRGB
/// cannot hold it. Newton's method on lightness.
fn at_luminance(hue: f64, chroma: f64, y: f64) -> Option<Rgb> {
    let view = &*VIEWING;
    let mut j = y.sqrt() * 11.0;
    let inner = 1.0 / (1.64 - 0.29_f64.powf(view.n)).powf(0.73);
    let p1 = 0.25 * ((hue + 2.0).cos() + 3.8) * (50000.0 / 13.0) * view.nc * view.nbb;
    let (sin, cos) = hue.sin_cos();
    for round in 0..5 {
        let lightness = j / 100.0;
        let alpha = if chroma == 0.0 || j == 0.0 {
            0.0
        } else {
            chroma / lightness.sqrt()
        };
        let t = (alpha * inner).powf(1.0 / 0.9);
        let p2 = view.white * lightness.powf(1.0 / view.c / view.z) / view.nbb;
        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * cos + 108.0 * t * sin);
        let (a, b) = (gamma * cos, gamma * sin);
        let r = unadapt((460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0);
        let g = unadapt((460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0);
        let bl = unadapt((460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0);
        // The undiscounted response back to linear sRGB in one step.
        let red = 1_373.219_870_959_423 * r - 1_100.425_119_075_482 * g - 7.278_681_089_101 * bl;
        let green = -271.815_969_077_903 * r + 559.658_046_594_073 * g - 32.460_474_827_912 * bl;
        let blue = 1.962_289_959_967 * r - 57.173_814_538_844 * g + 308.723_319_781_239 * bl;
        if red < 0.0 || green < 0.0 || blue < 0.0 {
            return None;
        }
        let reached = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        if reached <= 0.0 {
            return None;
        }
        if round == 4 || (reached - y).abs() < 0.002 {
            let fits = red <= 100.01 && green <= 100.01 && blue <= 100.01;
            return fits.then(|| Rgb {
                r: delinearized(red),
                g: delinearized(green),
                b: delinearized(blue),
            });
        }
        j -= (reached - y) * j / (2.0 * reached);
    }
    None
}

/// The CIE L* of a colour, on the same scale as tone.
pub fn tone_of(color: Rgb) -> f64 {
    tone_from(color.luminance())
}

/// Measures a colour in HCT.
pub fn measure(color: Rgb) -> Hct {
    let view = &*VIEWING;
    let cam = to_cam(to_xyz(color.linear()));
    let [x, y, z] = cam;
    let [dx, dy, dz] = view.discount;
    let [r, g, b] = [x * dx, y * dy, z * dz].map(|component: f64| {
        let af = (view.fl * component.abs() / 100.0).powf(0.42);
        (400.0 * af / (af + 27.13)).copysign(component)
    });
    let a = (11.0 * r - 12.0 * g + b) / 11.0;
    let bb = (r + g - 2.0 * b) / 9.0;
    let u = (20.0 * r + 20.0 * g + 21.0 * b) / 20.0;
    let p2 = (40.0 * r + 20.0 * g + b) / 20.0;
    let hue = turn(bb.atan2(a).to_degrees());
    let j = 100.0 * (p2 * view.nbb / view.white).powf(view.c * view.z);
    let prime = if hue < 20.14 { hue + 360.0 } else { hue };
    let eccentricity = 0.25 * ((prime.to_radians() + 2.0).cos() + 3.8);
    let t = eccentricity * (50000.0 / 13.0) * view.nc * view.nbb * a.hypot(bb) / (u + 0.305);
    let alpha = t.powf(0.9) * (1.64 - 0.29_f64.powf(view.n)).powf(0.73);
    Hct {
        hue,
        chroma: alpha * (j / 100.0).sqrt(),
        tone: tone_of(color),
    }
}

/// The sRGB colour nearest this hue and chroma at exactly this tone.
pub fn solve(hue: f64, chroma: f64, tone: f64) -> Rgb {
    let tone = tone.clamp(0.0, 100.0);
    let y = luminance_of(tone);
    let grey = delinearized(y);
    let grey = Rgb {
        r: grey,
        g: grey,
        b: grey,
    };
    if chroma < 0.0001 || !(0.0001..=99.9999).contains(&tone) {
        return grey;
    }
    let hue = turn(hue).to_radians();
    let mut c = chroma;
    while c > 0.0 {
        if let Some(found) = at_luminance(hue, c, y) {
            return found;
        }
        c -= 0.25;
    }
    grey
}

/// The WCAG contrast between two colours. 4.5 is the floor for body text.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 5.0) / (x.min(y) + 5.0)
}

/// How warm a colour reads, by its Lab hue and chroma. Only differences between two values mean
/// anything (material-color-utilities, `temperature_cache.ts`).
pub(crate) fn warmth(color: Rgb) -> f64 {
    let [x, y, z] = to_xyz(color.linear());
    let a = 500.0 * (lab_f(x / 95.047) - lab_f(y / 100.0));
    let b = 200.0 * (lab_f(y / 100.0) - lab_f(z / 108.883));
    let hue = b.atan2(a).to_degrees();
    0.02 * a.hypot(b).powf(1.07) * (hue - 50.0).to_radians().cos()
}
