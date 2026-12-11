use std::io::Write;
use std::path::Path;

pub fn save_ppm(path: &Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"P6\n")?;
    writeln!(file, "{} {}", width, height)?;
    file.write_all(b"255\n")?;

    let mut pixel_data = vec![0u8; (width * height * 3) as usize];
    for i in 0..(width * height) as usize {
        let idx = i * 4;
        pixel_data[i * 3] = rgba[idx];
        pixel_data[i * 3 + 1] = rgba[idx + 1];
        pixel_data[i * 3 + 2] = rgba[idx + 2];
    }
    file.write_all(&pixel_data)?;
    Ok(())
}
