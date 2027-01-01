use crate::{i18n::t, Result};

pub(crate) fn capture(
    app: &tauri::AppHandle,
    point: (i32, i32),
    position: (i32, i32),
    size: (u32, u32),
) -> Result<image::RgbaImage> {
    #[cfg(target_os = "macos")]
    {
        let _ = (app, point, size);
        macos::capture(position)
            .map_err(|detail| t!("Could not capture the screen: {detail}", detail = detail))
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (app, point);
        std::thread::sleep(std::time::Duration::from_millis(150));
        x11::capture(position, size)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (position, size);
        // The main-thread barrier applies hide requests before the compositor flush.
        let (send, receive) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let status = unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
            let _ = send.send(status);
        })?;
        let status = receive.recv()?;
        if status < 0 {
            log::warn!("Compositor flush failed ({status:#x}); using capture delay");
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        xcap::Monitor::from_point(point.0, point.1)
            .and_then(|monitor| monitor.capture_image())
            .map_err(|e| t!("Could not capture the screen: {detail}", detail = e))
    }
}

#[cfg(any(target_os = "linux", test))]
mod x11 {
    use super::*;
    use crate::windows::geometry::Rect;

    #[cfg(target_os = "linux")]
    pub(super) fn capture(position: (i32, i32), size: (u32, u32)) -> Result<image::RgbaImage> {
        let monitors = xcap::Monitor::all()?;
        let geometry = monitors
            .iter()
            .map(|monitor| {
                Ok((
                    Rect {
                        x: monitor.x()?.into(),
                        y: monitor.y()?.into(),
                        width: monitor.width()?.into(),
                        height: monitor.height()?.into(),
                    },
                    f64::from(monitor.scale_factor()?),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let physical = Rect {
            x: position.0.into(),
            y: position.1.into(),
            width: size.0.into(),
            height: size.1.into(),
        };
        let index = resolve_monitor(physical, geometry.into_iter())?;
        monitors[index]
            .capture_image()
            .map_err(|error| t!("Could not capture the screen: {detail}", detail = error))
    }

    fn resolve_monitor(
        physical: Rect,
        monitors: impl Iterator<Item = (Rect, f64)>,
    ) -> Result<usize> {
        let mut matching = monitors
            .enumerate()
            .filter_map(|(index, (logical, scale))| {
                if !scale.is_finite() || scale <= 0.0 {
                    return None;
                }
                // XCap truncates each logical origin and extent independently.
                let matches = [
                    (physical.x, logical.x),
                    (physical.y, logical.y),
                    (physical.width, logical.width),
                    (physical.height, logical.height),
                ]
                .into_iter()
                .all(|(physical, logical)| (physical - logical * scale).abs() < scale);
                matches.then_some(index)
            });
        let index = matching
            .next()
            .ok_or_else(|| t!("The capture display is unavailable"))?;
        if matching.next().is_some() {
            return Err(t!(
                "The capture display is ambiguous. Try capturing on another display."
            ));
        }
        Ok(index)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
            Rect {
                x,
                y,
                width,
                height,
            }
        }

        #[test]
        fn resolves_scaled_bounds_without_reinterpreting_a_physical_cursor_as_logical() {
            let displays = vec![
                (rect(0.0, 0.0, 960.0, 540.0), 2.0),
                (rect(960.0, 0.0, 1280.0, 720.0), 2.0),
            ];
            assert_eq!(
                resolve_monitor(rect(1920.0, 0.0, 2560.0, 1440.0), displays.into_iter()).unwrap(),
                1
            );
        }

        #[test]
        fn permits_fractional_scale_truncation_at_negative_origins() {
            for (physical, logical) in [
                (
                    rect(-2048.0, -77.0, 2048.0, 1152.0),
                    rect(-1365.0, -51.0, 1365.0, 768.0),
                ),
                (
                    rect(2050.0, 77.0, 2050.0, 1152.0),
                    rect(1366.0, 51.0, 1366.0, 768.0),
                ),
            ] {
                assert_eq!(
                    resolve_monitor(physical, [(logical, 1.5)].into_iter()).unwrap(),
                    0
                );
            }
        }

        #[test]
        fn refuses_missing_ambiguous_and_invalid_monitor_geometry() {
            let physical = rect(0.0, 0.0, 1920.0, 1080.0);
            assert!(resolve_monitor(physical, std::iter::empty())
                .unwrap_err()
                .to_string()
                .contains("unavailable"));
            let duplicate = (rect(0.0, 0.0, 960.0, 540.0), 2.0);
            assert!(
                resolve_monitor(physical, [duplicate, duplicate].into_iter())
                    .unwrap_err()
                    .to_string()
                    .contains("ambiguous")
            );
            for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
                assert!(resolve_monitor(physical, [(physical, scale)].into_iter()).is_err());
            }
            assert!(
                resolve_monitor(physical, [(rect(0.0, 0.0, 900.0, 540.0), 2.0)].into_iter())
                    .is_err()
            );
        }
    }
}

// Exclusion applies only to this screenshot; annotations remain visible in
// other apps' screen sharing.
#[cfg(target_os = "macos")]
mod macos {
    type Result<T> = std::result::Result<T, String>;
    use block2::RcBlock;
    use objc2::{rc::Retained, AnyThread};
    use objc2_core_graphics::{CGDataProvider, CGImage};
    use objc2_foundation::{NSArray, NSError};
    use objc2_screen_capture_kit::{
        SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
    };
    use std::{ffi::c_void, sync::mpsc, time::Duration};

    const TIMEOUT: Duration = Duration::from_secs(5);

    // ABI from Accelerate/vImage_Types.h (macOS arm64 and x86_64).
    #[repr(C)]
    struct ImageBuffer {
        data: *mut c_void,
        height: usize,
        width: usize,
        row_bytes: usize,
    }
    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vImagePermuteChannels_ARGB8888(
            source: *const ImageBuffer,
            destination: *const ImageBuffer,
            permutation: *const u8,
            flags: u32,
        ) -> isize;
    }

    fn failure(error: *mut NSError) -> String {
        unsafe { error.as_ref() }.map_or_else(
            || "ScreenCaptureKit returned nothing".into(),
            |error| error.localizedDescription().to_string(),
        )
    }

    fn shareable_content() -> Result<Retained<SCShareableContent>> {
        let (send, receive) = mpsc::channel();
        let handler = RcBlock::new(
            move |content: *mut SCShareableContent, error: *mut NSError| {
                let content = unsafe { Retained::retain(content) };
                let _ = send.send(content.ok_or_else(|| failure(error)));
            },
        );
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&handler) };
        receive
            .recv_timeout(TIMEOUT)
            .map_err(|error| error.to_string())?
    }

    pub(super) fn capture(position: (i32, i32)) -> Result<image::RgbaImage> {
        let content = shareable_content()?;
        let display = unsafe { content.displays() }
            .iter()
            .find(|display| {
                let origin = unsafe { display.frame() }.origin;
                (origin.x as i32, origin.y as i32) == position
            })
            .ok_or("The display is not available to ScreenCaptureKit")?;
        let own: Vec<_> = unsafe { content.applications() }
            .iter()
            .filter(|app| unsafe { app.processID() } as u32 == std::process::id())
            .collect();
        let (send, receive) = mpsc::channel();
        let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
            let image = unsafe { image.as_ref() };
            let _ = send.send(image.ok_or_else(|| failure(error)).and_then(rgba_image));
        });
        unsafe {
            let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(&own),
                &NSArray::new(),
            );
            let size = filter.contentRect().size;
            let scale = f64::from(filter.pointPixelScale());
            let configuration = SCStreamConfiguration::new();
            configuration.setWidth((size.width * scale) as usize);
            configuration.setHeight((size.height * scale) as usize);
            configuration.setShowsCursor(false);
            // On by default, and despite its name it strips window shadows from
            // display captures too.
            configuration.setIgnoreShadowsSingleWindow(false);
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
                &filter,
                &configuration,
                Some(&handler),
            );
        }
        receive
            .recv_timeout(TIMEOUT)
            .map_err(|error| error.to_string())?
    }

    fn rgba_image(image: &CGImage) -> Result<image::RgbaImage> {
        let width = CGImage::width(Some(image));
        let height = CGImage::height(Some(image));
        if CGImage::bits_per_pixel(Some(image)) != 32
            || CGImage::bits_per_component(Some(image)) != 8
        {
            return Err("The screen returned an unsupported pixel format".into());
        }
        let provider = CGImage::data_provider(Some(image)).ok_or("The screenshot has no pixels")?;
        let data =
            CGDataProvider::data(Some(&provider)).ok_or("Could not read the screenshot pixels")?;
        // This copied CFData is immutable and stays retained through conversion.
        let bytes = unsafe { data.as_bytes_unchecked() };
        bgra_image(bytes, width, height, CGImage::bytes_per_row(Some(image)))
    }

    fn bgra_image(
        bytes: &[u8],
        width: usize,
        height: usize,
        stride: usize,
    ) -> Result<image::RgbaImage> {
        let row = width.checked_mul(4).ok_or("The screenshot is too large")?;
        let length = row
            .checked_mul(height)
            .ok_or("The screenshot is too large")?;
        if width == 0
            || height == 0
            || length > 256 * 1024 * 1024
            || stride < row
            || stride
                .checked_mul(height)
                .is_none_or(|needed| needed > bytes.len())
        {
            return Err("The screenshot has invalid pixel dimensions".into());
        }
        let mut pixels = vec![0; length];
        let source = ImageBuffer {
            data: bytes.as_ptr().cast_mut().cast(),
            height,
            width,
            row_bytes: stride,
        };
        let destination = ImageBuffer {
            data: pixels.as_mut_ptr().cast(),
            height,
            width,
            row_bytes: row,
        };
        // vImage reads the immutable source and writes a separate, fully sized
        // destination. It strips row padding and swaps B/R in one native pass,
        // keeping debug builds fast without a Rust loop over every pixel.
        let status = unsafe {
            vImagePermuteChannels_ARGB8888(&source, &destination, [2, 1, 0, 3].as_ptr(), 0)
        };
        if status != 0 {
            return Err(format!("Could not convert screenshot pixels: {status}"));
        }
        image::RgbaImage::from_raw(width as u32, height as u32, pixels)
            .ok_or("Could not prepare the screenshot pixels".into())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn converts_bgra_rows_without_copying_padding() {
            let bytes = [
                30, 20, 10, 255, 60, 50, 40, 128, 99, 99, 99, 99, 90, 80, 70, 255, 120, 110, 100,
                128, 99, 99, 99, 99,
            ];
            let image = bgra_image(&bytes, 2, 2, 12).unwrap();
            assert_eq!(
                image.as_raw(),
                &[10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255, 100, 110, 120, 128]
            );
            for (width, height, stride) in [
                (0, 2, 12),
                (2, 0, 12),
                (4, 2, 12),
                (2, 3, 12),
                (usize::MAX, 2, 12),
            ] {
                assert!(bgra_image(&bytes, width, height, stride).is_err());
            }
        }
    }
}
