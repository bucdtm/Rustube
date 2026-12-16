use std::fs;
use std::path::Path;

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let dx = px.abs() - bx;
    let dy = py.abs() - by;
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
}

fn generate_icon_rgba() -> Vec<u8> {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5 - 32.0;
            let fy = y as f32 + 0.5 - 32.0;

            let bg_dist = sd_rounded_box(fx, fy, 18.0, 18.0, 10.0);
            if bg_dist > 0.5 {
                continue;
            }

            let alpha = ((0.5 - bg_dist).clamp(0.0, 1.0) * 255.0) as u8;
            let mut r: u8 = 0x17;
            let mut g: u8 = 0x17;
            let mut b: u8 = 0x1F;

            // Subtle border
            if bg_dist > -1.8 {
                r = 0x3A;
                g = 0x45;
                b = 0x6B;
            }

            // Arrow shaft: centered x in [-4, 4], y in [-16, 2]
            let shaft_dist = sd_rounded_box(fx, fy + 7.0, 3.2, 8.5, 2.0);
            // Arrow head: triangle pointing down from y = -1 to y = 11, half-width 13 at y = -1
            let head_dist = if fy >= -2.0 && fy <= 11.5 {
                let t = ((fy + 2.0) / 13.5).clamp(0.0, 1.0);
                let half_w = 12.5 * (1.0 - t);
                fx.abs() - half_w
            } else {
                10.0
            };

            let arrow_dist = shaft_dist.min(head_dist);
            if arrow_dist <= 0.4 {
                r = 0x7C;
                g = 0x9B;
                b = 0xFF;
            }

            // Bottom tray bar: x in [-14, 14], y in [14, 19]
            let bar_dist = sd_rounded_box(fx, fy - 16.5, 13.0, 2.2, 2.0);
            if bar_dist <= 0.4 {
                r = 0xEC;
                g = 0xEE;
                b = 0xF4;
            }

            let idx = (y * SIZE + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = alpha;
        }
    }

    rgba
}

fn write_ico(path: &Path, rgba: &[u8]) {
    const W: u32 = 64;
    const H: u32 = 64;
    let xor_size = W * H * 4;
    let and_size = (W / 8) * H; // 8 bytes per row * 64 rows = 512 bytes
    let img_size = 40 + xor_size + and_size;

    let mut out = Vec::with_capacity(22 + img_size as usize);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
    out.extend_from_slice(&1u16.to_le_bytes()); // count = 1

    // ICONDIRENTRY
    out.push(W as u8);
    out.push(H as u8);
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&img_size.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // offset

    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(W as i32).to_le_bytes());
    out.extend_from_slice(&((H * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&xor_size.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Pixel data bottom-to-top, BGRA
    for y in (0..H as usize).rev() {
        for x in 0..W as usize {
            let idx = (y * W as usize + x) * 4;
            out.push(rgba[idx + 2]); // B
            out.push(rgba[idx + 1]); // G
            out.push(rgba[idx]);     // R
            out.push(rgba[idx + 3]); // A
        }
    }

    // AND mask (all 0s)
    out.resize(out.len() + and_size as usize, 0);

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, out).expect("failed to write app.ico");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let ico_path = Path::new("assets/app.ico");
        let rgba = generate_icon_rgba();
        write_ico(ico_path, &rgba);

        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        let _ = res.compile();
    }
}
