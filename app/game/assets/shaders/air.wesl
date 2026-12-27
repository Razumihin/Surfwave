// Sunlight scattered by the air. Lengths in kilometres; `hazy` is how much dust and salt there is.

const PI: f32 = 3.14159265;
const GROUND: f32 = 6360.0;
const SPACE: f32 = 6460.0;
const RAYLEIGH: vec3<f32> = vec3<f32>(0.005802, 0.013558, 0.033100);
const OZONE: vec3<f32> = vec3<f32>(0.000650, 0.001881, 0.000085);
const MIE: f32 = 0.0040;

// After Hillaire 2020, summed up directly

struct Air { rayleigh: f32, mie: f32, ozone: f32 }
fn air_at(h: f32, hazy: f32) -> Air {
    return Air(exp(-h / 8.0), exp(-h / 1.2) * hazy, max(0.0, 1.0 - abs(h - 25.0) / 15.0));
}
fn dimming(a: Air) -> vec3<f32> { return RAYLEIGH * a.rayleigh + MIE * 1.11 * a.mie + OZONE * a.ozone; }
// Distance from radius r to the edge of the air; `mu` is the sine of the elevation there.
fn way_out(r: f32, mu: f32) -> f32 { return -r * mu + sqrt(max(r * r * (mu * mu - 1.0) + SPACE * SPACE, 0.0)); }
fn sunlight(r: f32, mu: f32, hazy: f32) -> vec3<f32> {
    let far = way_out(r, mu);
    var depth = vec3<f32>(0.0);
    var was = 0.0;
    for (var i = 1; i <= 8; i++) {
        let s = far * pow(f32(i) / 8.0, 2.0);
        let m = 0.5 * (s + was);
        depth += dimming(air_at(sqrt(r * r + m * m + 2.0 * r * m * mu) - GROUND, hazy)) * (s - was);
        was = s;
    }
    return exp(-depth);
}
fn lobe(c: f32, g: f32) -> f32 { return (1.0 - g * g) / (4.0 * PI * pow(1.0 + g * g - 2.0 * g * c, 1.5)); }

// Light of the clear sky.
fn clear_sky(dir: vec3<f32>, sun: vec3<f32>, hazy: f32) -> vec3<f32> {
    let r = GROUND + 0.01;
    let far = way_out(r, dir.y);
    let c = dot(dir, sun);
    let pr = 3.0 / (16.0 * PI) * (1.0 + c * c);
    let pm = 0.85 * lobe(c, 0.76) + 0.15 * lobe(c, 0.1);
    var col = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var was = 0.0;
    for (var i = 1; i <= 40; i++) {
        let s = far * pow(f32(i) / 40.0, 2.2);
        let d = s - was;
        let m = 0.5 * (s + was);
        was = s;
        let ry = r + m * dir.y;
        let rm = sqrt(max(r * r + m * m + 2.0 * r * m * dir.y, 1.0));
        let up = vec3<f32>(dir.x * m, ry, dir.z * m) / rm;
        let a = air_at(rm - GROUND, hazy);
        let lit = sunlight(rm, dot(up, sun), hazy);
        // light scattered more than once comes from all round
        let again = sqrt(lit) * vec3<f32>(0.020, 0.032, 0.052);
        let made = RAYLEIGH * a.rayleigh * (lit * pr + again) + MIE * a.mie * (lit * pm + again);
        let dim = max(dimming(a), vec3<f32>(1e-7));
        let t = exp(-dim * d);
        col += through * made * (1.0 - t) / dim;
        through *= t;
    }
    return col;
}
