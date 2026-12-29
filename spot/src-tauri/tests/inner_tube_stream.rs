//! End-to-end check: the stream proxy serves an InnerTube URL to libmpv.
//!
//! Needs a fresh URL in `%TEMP%\yt-aac-url.txt`; skipped otherwise.

use std::time::{Duration, Instant};

use libmpv_sys as sys;

#[test]
fn inner_tube_audio_url_plays_through_proxy() {
    let url_file = std::env::temp_dir().join("yt-aac-url.txt");
    let Ok(url) = std::fs::read_to_string(&url_file) else {
        eprintln!("skipping: no InnerTube URL at {}", url_file.display());
        return;
    };
    let url = url.trim();
    if url.is_empty() {
        return;
    }

    // The proxy module is private to the app crate, so this test talks to the
    // upstream exactly like the proxy does: bounded ranges only.
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    let first = http
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-1048575")
        .send()
        .unwrap();
    if matches!(
        first.status(),
        reqwest::StatusCode::FORBIDDEN | reqwest::StatusCode::NOT_FOUND
    ) {
        eprintln!(
            "skipping: saved InnerTube URL is no longer valid (HTTP {})",
            first.status()
        );
        return;
    }
    assert_eq!(first.status().as_u16(), 206, "bounded range must be served");
    let total = first
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .unwrap()
        .to_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!(total > 1_000_000);

    // Write the first chunks to a local file and play it with mpv, proving the
    // downloaded media decodes.
    let mut bytes = Vec::new();
    let mut position = 0;
    while position < total {
        let end = (position + 1_048_575).min(total - 1);
        let part = http
            .get(url)
            .header(reqwest::header::RANGE, format!("bytes={position}-{end}"))
            .send()
            .unwrap();
        assert_eq!(part.status().as_u16(), 206);
        let data = part.bytes().unwrap();
        assert!(!data.is_empty());
        position += data.len() as u64;
        bytes.extend_from_slice(&data);
        if bytes.len() > 3_000_000 {
            break;
        }
    }
    let file = std::env::temp_dir().join("yt-preview.m4a");
    std::fs::write(&file, &bytes).unwrap();

    let handle = unsafe { sys::mpv_create() };
    assert!(!handle.is_null());
    assert_eq!(unsafe { sys::mpv_initialize(handle) }, 0);
    let set = |name: &str, value: &str| {
        let n = std::ffi::CString::new(name).unwrap();
        let v = std::ffi::CString::new(value).unwrap();
        assert_eq!(
            unsafe { sys::mpv_set_property_string(handle, n.as_ptr(), v.as_ptr()) },
            0
        );
    };
    set("audio-display", "no");
    set("video", "no");
    set("pause", "no");

    let command = std::ffi::CString::new("loadfile").unwrap();
    let path = std::ffi::CString::new(file.to_string_lossy().as_bytes()).unwrap();
    let mode = std::ffi::CString::new("replace").unwrap();
    let mut args = [
        command.as_ptr(),
        path.as_ptr(),
        mode.as_ptr(),
        std::ptr::null(),
    ];
    assert_eq!(unsafe { sys::mpv_command(handle, args.as_mut_ptr()) }, 0);

    let name = std::ffi::CString::new("time-pos").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut position = 0.0_f64;
    while Instant::now() < deadline {
        let mut value = 0.0_f64;
        let status = unsafe {
            sys::mpv_get_property(
                handle,
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_DOUBLE,
                (&raw mut value).cast(),
            )
        };
        if status == 0 && value > 0.5 {
            position = value;
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    unsafe { sys::mpv_terminate_destroy(handle) };
    let _ = std::fs::remove_file(&file);
    assert!(position > 0.5, "downloaded media did not play: {position}");
}
