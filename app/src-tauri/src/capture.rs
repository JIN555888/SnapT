//! 화면 찍기와 좌표 변환. 단위는 세 가지이고, 바꾸는 계산은 모두 이 파일에 둔다.
//! - 화면 좌표: 모니터·창·선택 영역의 자리(가상 화면 기준). Windows·Linux 는 물리 픽셀, macOS 는 포인트
//! - 그림 픽셀: 찍은 그림 안의 자리. macOS 의 2배(Retina) 화면에서는 화면 좌표의 2배
//! - 창 API 픽셀: Tauri 창·모니터 API 가 주는 Physical 값. macOS 에서는 포인트에 그 창·모니터의 배율을 곱한 값이라,
//!   배율이 다른 모니터끼리는 서로 견줄 수 없다. 받는 즉시 화면 좌표로 바꾼다

use image::RgbaImage;
use serde::Serialize;
use tauri::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize, Position, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }
    pub fn intersect(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        Rect { x, y, width: (r - x).max(0), height: (b - y).max(0) }
    }
    pub fn area(&self) -> i64 {
        self.width as i64 * self.height as i64
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// "x,y,w,h" 글로 바꾼다(설정의 LastRegion)
    pub fn to_text(&self) -> String {
        format!("{},{},{},{}", self.x, self.y, self.width, self.height)
    }

    pub fn parse(text: &str) -> Option<Rect> {
        let v: Vec<i32> = text.split(',').map(|p| p.trim().parse().ok()).collect::<Option<Vec<_>>>()?;
        if v.len() != 4 || v[2] <= 0 || v[3] <= 0 {
            return None;
        }
        Some(Rect { x: v[0], y: v[1], width: v[2], height: v[3] })
    }

    /// 창 API 픽셀 → 화면 좌표. per_unit 은 physical_per_unit 의 값
    pub fn from_physical(position: PhysicalPosition<i32>, size: PhysicalSize<u32>, per_unit: f64) -> Rect {
        Rect {
            x: physical_to_screen(position.x as f64, per_unit),
            y: physical_to_screen(position.y as f64, per_unit),
            width: physical_to_screen(size.width as f64, per_unit),
            height: physical_to_screen(size.height as f64, per_unit),
        }
    }
}

/// 화면 좌표 1 이 창 API 픽셀 몇 개인지. scale 은 그 값을 준 창·모니터의 배율
pub fn physical_per_unit(scale: f64) -> f64 {
    if cfg!(target_os = "macos") && scale > 0.0 { scale } else { 1.0 }
}

/// 창 API 픽셀 → 화면 좌표
pub fn physical_to_screen(value: f64, per_unit: f64) -> i32 {
    (value / per_unit).round() as i32
}

/// 화면 좌표 → 창 API 픽셀
pub fn screen_to_physical(value: i32, per_unit: f64) -> i32 {
    (value as f64 * per_unit).round() as i32
}

/// 화면 좌표를 창 위치로
pub fn window_position(x: i32, y: i32) -> Position {
    if cfg!(target_os = "macos") { LogicalPosition::new(x, y).into() } else { PhysicalPosition::new(x, y).into() }
}

/// 화면 좌표 크기를 창 크기로
pub fn window_size(width: i32, height: i32) -> Size {
    if cfg!(target_os = "macos") { LogicalSize::new(width, height).into() } else { PhysicalSize::new(width as u32, height as u32).into() }
}

/// 모니터 그림 안의 영역(그림 픽셀) → 화면 좌표. 나누어떨어지지 않으면 고른 영역이 잘리지 않게 바깥쪽으로 맞춘다
pub fn image_to_screen(bounds: &Rect, image_size: (u32, u32), area: &Rect) -> Rect {
    let floor = |v: i32, screen: i32, image: u32| (v as i64 * screen as i64).div_euclid(image.max(1) as i64) as i32;
    let ceil = |v: i32, screen: i32, image: u32| -floor(-v, screen, image);
    let (w, h) = image_size;
    let x = floor(area.x, bounds.width, w);
    let y = floor(area.y, bounds.height, h);
    let right = ceil(area.right(), bounds.width, w);
    let bottom = ceil(area.bottom(), bounds.height, h);
    Rect { x: bounds.x + x, y: bounds.y + y, width: right - x, height: bottom - y }
}

/// 모니터 하나를 찍은 것
pub struct MonitorShot {
    /// 모니터 자리(화면 좌표). 그림 크기와 다를 수 있다
    pub bounds: Rect,
    pub image: RgbaImage,
}

/// 모니터 자리(화면 좌표). xcap 은 macOS 에서 포인트를 준다
fn monitor_bounds(m: &xcap::Monitor) -> Option<Rect> {
    Some(Rect { x: m.x().ok()?, y: m.y().ok()?, width: m.width().ok()? as i32, height: m.height().ok()? as i32 })
}

/// 모든 모니터를 찍는다
pub fn capture_all() -> Result<Vec<MonitorShot>, String> {
    let monitors = xcap::Monitor::all().map_err(|e| format!("모니터 목록을 읽지 못했습니다: {e}"))?;
    let mut shots = Vec::new();
    for m in monitors {
        let Some(bounds) = monitor_bounds(&m) else { continue };
        let image = m.capture_image().map_err(|e| format!("화면을 찍지 못했습니다: {e}"))?;
        shots.push(MonitorShot { bounds, image });
    }
    if shots.is_empty() {
        return Err("찍을 수 있는 화면이 없습니다.".into());
    }
    Ok(shots)
}

/// 모든 모니터를 합친 가상 화면의 자리(화면 좌표)
pub fn virtual_screen() -> Option<Rect> {
    let monitors = xcap::Monitor::all().ok()?;
    let mut all: Option<Rect> = None;
    for b in monitors.iter().filter_map(monitor_bounds) {
        all = Some(match all {
            None => b,
            Some(a) => {
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                Rect { x, y, width: a.right().max(b.right()) - x, height: a.bottom().max(b.bottom()) - y }
            }
        });
    }
    all
}

/// 화면의 한 영역(화면 좌표)을 찍는다. 돌려주는 그림은 그림 픽셀이다(여러 모니터에 걸치면 이어 붙인다. 모니터가 없는 곳은 검게 둔다)
pub fn capture_rect(rect: Rect) -> Result<RgbaImage, String> {
    let monitors = xcap::Monitor::all().map_err(|e| format!("모니터 목록을 읽지 못했습니다: {e}"))?;
    let mut parts = Vec::new();
    for m in monitors {
        let Some(bounds) = monitor_bounds(&m) else { continue };
        let part = bounds.intersect(&rect);
        if part.area() == 0 {
            continue;
        }
        let image = m
            .capture_region((part.x - bounds.x) as u32, (part.y - bounds.y) as u32, part.width as u32, part.height as u32)
            .map_err(|e| format!("화면을 찍지 못했습니다: {e}"))?;
        parts.push((part, image));
    }
    Ok(stitch(&rect, &parts))
}

/// 모니터별로 찍은 조각(화면 좌표 자리, 그림)을 한 그림으로 붙인다. 배율이 다른 모니터에 걸치면 가장 촘촘한 쪽에 맞춘다
fn stitch(rect: &Rect, parts: &[(Rect, RgbaImage)]) -> RgbaImage {
    let ratio = parts.iter().map(|(part, image)| image.width() as f64 / part.width as f64).fold(1.0, f64::max);
    let px = |v: i32| (v as f64 * ratio).round() as i64;
    let mut out = RgbaImage::from_pixel(px(rect.width).max(1) as u32, px(rect.height).max(1) as u32, image::Rgba([0, 0, 0, 255]));
    for (part, image) in parts {
        let (x, y) = (px(part.x - rect.x), px(part.y - rect.y));
        let (w, h) = ((px(part.right() - rect.x) - x) as u32, (px(part.bottom() - rect.y) - y) as u32);
        if image.dimensions() == (w, h) {
            image::imageops::replace(&mut out, image, x, y);
        } else {
            let resized = image::imageops::resize(image, w, h, image::imageops::FilterType::Triangle);
            image::imageops::replace(&mut out, &resized, x, y);
        }
    }
    out
}

/// 화면 그림을 BMP(32비트, 위에서 아래로)로 바꾼다. 선택 화면 배경용이라 압축하지 않고 빨리 만든다
pub fn to_bmp(image: &RgbaImage) -> Vec<u8> {
    let (w, h) = (image.width(), image.height());
    let pixels = (w * h * 4) as usize;
    let mut out = Vec::with_capacity(54 + pixels);
    // BITMAPFILEHEADER
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + pixels) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER(세로를 음수로 적어 위에서 아래로)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(pixels as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for px in image.as_raw().chunks_exact(4) {
        out.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_text_round_trip() {
        let r = Rect { x: -10, y: 20, width: 300, height: 40 };
        assert_eq!(Rect::parse(&r.to_text()), Some(r));
        assert_eq!(Rect::parse("1,2,0,4"), None);
        assert_eq!(Rect::parse("a,b,c,d"), None);
    }

    #[test]
    fn image_area_to_screen() {
        // 배율 1: 자리만 더한다
        let bounds = Rect { x: -1920, y: 40, width: 1920, height: 1080 };
        let area = Rect { x: 101, y: 203, width: 333, height: 57 };
        assert_eq!(image_to_screen(&bounds, (1920, 1080), &area), Rect { x: -1819, y: 243, width: 333, height: 57 });
        // 배율 2(Retina): 포인트로 줄이고, 홀수 픽셀은 바깥쪽으로 넓힌다
        let bounds = Rect { x: 1920, y: -100, width: 1440, height: 900 };
        let area = Rect { x: 200, y: 100, width: 300, height: 80 };
        assert_eq!(image_to_screen(&bounds, (2880, 1800), &area), Rect { x: 2020, y: -50, width: 150, height: 40 });
        let area = Rect { x: 201, y: 101, width: 300, height: 80 };
        assert_eq!(image_to_screen(&bounds, (2880, 1800), &area), Rect { x: 2020, y: -50, width: 151, height: 41 });
        // 화면 전체는 모니터 자리 그대로
        let all = Rect { x: 0, y: 0, width: 2880, height: 1800 };
        assert_eq!(image_to_screen(&bounds, (2880, 1800), &all), bounds);
    }

    #[test]
    fn physical_and_screen_units() {
        let (p, s) = (PhysicalPosition::new(-2880, 50), PhysicalSize::new(2880, 1800));
        assert_eq!(Rect::from_physical(p, s, 1.0), Rect { x: -2880, y: 50, width: 2880, height: 1800 });
        assert_eq!(Rect::from_physical(p, s, 2.0), Rect { x: -1440, y: 25, width: 1440, height: 900 });
        for v in [-721, 0, 15, 1003] {
            assert_eq!(physical_to_screen(screen_to_physical(v, 2.0) as f64, 2.0), v);
        }
        assert_eq!(physical_per_unit(2.0), if cfg!(target_os = "macos") { 2.0 } else { 1.0 });
    }

    #[test]
    fn stitches_monitors_with_different_scale() {
        let (red, blue) = (image::Rgba([255, 0, 0, 255]), image::Rgba([0, 0, 255, 255]));
        let rect = Rect { x: -10, y: 0, width: 20, height: 10 };
        let left = Rect { x: -10, y: 0, width: 10, height: 10 };
        let right = Rect { x: 0, y: 0, width: 10, height: 5 };
        // 배율이 모두 1 이면 크기가 그대로고 모니터가 없는 곳은 검다
        let out = stitch(&rect, &[(left, RgbaImage::from_pixel(10, 10, red)), (right, RgbaImage::from_pixel(10, 5, blue))]);
        assert_eq!(out.dimensions(), (20, 10));
        assert_eq!((*out.get_pixel(9, 9), *out.get_pixel(10, 4), *out.get_pixel(10, 5)), (red, blue, image::Rgba([0, 0, 0, 255])));
        // 왼쪽 1배, 오른쪽 2배면 2배 그림으로 붙인다
        let out = stitch(&rect, &[(left, RgbaImage::from_pixel(10, 10, red)), (right, RgbaImage::from_pixel(20, 10, blue))]);
        assert_eq!(out.dimensions(), (40, 20));
        assert_eq!((*out.get_pixel(19, 19), *out.get_pixel(20, 9), *out.get_pixel(20, 10)), (red, blue, image::Rgba([0, 0, 0, 255])));
    }

    #[test]
    fn bmp_header() {
        let img = RgbaImage::from_pixel(2, 3, image::Rgba([1, 2, 3, 4]));
        let bmp = to_bmp(&img);
        assert_eq!(bmp.len(), 54 + 24);
        assert_eq!(&bmp[54..58], &[3, 2, 1, 255]);
    }
}
