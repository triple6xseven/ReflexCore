use reflexcore::rvf1::{Header, Signal, Wire, MAX_HEIGHT, MAX_WIDTH};
use std::io::{self, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use windows::core::{factory, Error, Interface, Result};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, FILETIME, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, GetWindowThreadProcessId, IsIconic,
};

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const MAX_WINDOW_WIDTH: i32 = 4096;
const MAX_WINDOW_HEIGHT: i32 = MAX_HEIGHT as i32;

struct Source {
    hwnd: HWND,
    pid: u32,
    created: u64,
    fps: u32,
    width: u32,
}

impl Source {
    fn parse() -> Option<Self> {
        let mut args = std::env::args().skip(1);
        let hwnd = args.next()?.parse::<usize>().ok()?;
        let pid = args.next()?.parse().ok()?;
        let created = args.next()?.parse().ok()?;
        let fps = args.next()?.parse().ok()?;
        let width = args.next()?.parse().ok()?;
        if args.next().is_some() || hwnd == 0 || pid == 0 || created == 0
            || !(1..=60).contains(&fps) || !(160..=MAX_WIDTH).contains(&width)
        {
            return None;
        }
        Some(Self { hwnd: HWND(hwnd as _), pid, created, fps, width })
    }

    fn owns_window(&self) -> bool {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd, Some(&mut owner)) != 0 && owner == self.pid }
    }

    fn pin_process(&self) -> Result<OwnedHandle> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.pid)?;
            let handle = OwnedHandle::from_raw_handle(process.0);
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user)?;
            let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            if ticks != self.created || !self.owns_window() {
                return Err(Error::new(E_FAIL, "source identity changed"));
            }
            Ok(handle)
        }
    }

    fn crop(&self, size: SizeInt32) -> Option<Crop> {
        let mut client = RECT::default();
        let mut origin = POINT::default();
        let mut extended = RECT::default();
        let mut raw = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut client).ok()?;
            if !ClientToScreen(self.hwnd, &mut origin).as_bool() {
                return None;
            }
            let _ = DwmGetWindowAttribute(
                self.hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut extended as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            );
            let _ = GetWindowRect(self.hwnd, &mut raw);
        }
        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width < 160 || height < 120 {
            return None;
        }
        for area in [extended, raw] {
            if area.right - area.left != size.Width || area.bottom - area.top != size.Height {
                continue;
            }
            let x = origin.x - area.left;
            let y = origin.y - area.top;
            if x >= 0 && y >= 0 && x + width <= size.Width && y + height <= size.Height {
                return Some(Crop { x: x as u32, y: y as u32, width: width as u32, height: height as u32 });
            }
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Crop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

struct Runtime;

impl Runtime {
    fn start() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

struct Capture {
    item: GraphicsCaptureItem,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    graphics_device: IDirect3DDevice,
    staging: Option<(u32, u32, ID3D11Texture2D)>,
    size: SizeInt32,
    closed: Arc<AtomicBool>,
    closed_token: i64,
    pixels: Vec<u8>,
}

impl Capture {
    fn start(source: &Source) -> Result<Self> {
        if !GraphicsCaptureSession::IsSupported()? {
            return Err(Error::new(E_FAIL, "capture unavailable"));
        }
        unsafe {
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = interop.CreateForWindow(source.hwnd)?;
            let size = item.Size()?;
            check_size(size)?;
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or_else(|| Error::from_hresult(E_FAIL))?;
            let context = context.ok_or_else(|| Error::from_hresult(E_FAIL))?;
            let dxgi: IDXGIDevice = device.cast()?;
            let graphics_device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&graphics_device, FORMAT, 2, size)?;
            let session = pool.CreateCaptureSession(&item)?;
            // Older WGC versions may not support changing cursor capture.
            let _ = session.SetIsCursorCaptureEnabled(false);
            let closed = Arc::new(AtomicBool::new(false));
            let closed_signal = closed.clone();
            let handler = TypedEventHandler::new(move |_, _| {
                closed_signal.store(true, Ordering::Release);
                Ok(())
            });
            let closed_token = item.Closed(&handler)?;
            let capture = Self {
                item, session, pool, device, context, graphics_device, staging: None,
                size, closed, closed_token, pixels: Vec::new(),
            };
            capture.session.StartCapture()?;
            Ok(capture)
        }
    }

    fn resize(&mut self, size: SizeInt32) -> Result<()> {
        check_size(size)?;
        self.pool.Recreate(&self.graphics_device, FORMAT, 2, size)?;
        self.size = size;
        self.staging = None;
        Ok(())
    }

    fn stage_client(&mut self, crop: Crop) -> Result<&ID3D11Texture2D> {
        if self.staging.as_ref().is_none_or(|(w,h,_)| *w != crop.width || *h != crop.height) {
            let mut staging = None;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: crop.width, Height: crop.height, MipLevels: 1, ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut staging))? };
            self.staging = Some((crop.width, crop.height, staging.ok_or_else(|| Error::from_hresult(E_FAIL))?));
        }
        Ok(&self.staging.as_ref().unwrap().2)
    }

    fn copy_client(&mut self, texture: &ID3D11Texture2D, crop: Crop, cap_width: u32) -> Result<(u32,u32)> {
        let staging = self.stage_client(crop)?.clone();
        let width = crop.width.min(cap_width);
        let height = crop.height * width / crop.width;
        self.pixels.resize((width * height * 4) as usize, 0);
        let region = D3D11_BOX {
            left: crop.x, top: crop.y, front: 0,
            right: crop.x + crop.width, bottom: crop.y + crop.height, back: 1,
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context.CopySubresourceRegion(&staging, 0, 0, 0, 0, texture, 0, Some(&region));
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let source = mapped.pData.cast::<u8>();
            if source.is_null() || mapped.RowPitch < 4 * crop.width {
                self.context.Unmap(&staging, 0);
                return Err(Error::from_hresult(E_FAIL));
            }
            let source = std::slice::from_raw_parts(source, (mapped.RowPitch * crop.height) as usize);
            scale_pixels(source, mapped.RowPitch as usize, crop.width as usize, crop.height as usize,
                         &mut self.pixels, width as usize, height as usize);
            self.context.Unmap(&staging, 0);
        }
        Ok((width,height))
    }

    fn latest(&self) -> Option<windows::Graphics::Capture::Direct3D11CaptureFrame> {
        let mut frame = self.pool.TryGetNextFrame().ok()?;
        // Release the previous frame before asking for another capture buffer.
        if let Ok(newer) = self.pool.TryGetNextFrame() {
            let _ = frame.Close();
            frame = newer;
        }
        Some(frame)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.pool.Close();
    }
}

fn check_size(size: SizeInt32) -> Result<()> {
    if size.Width <= 0 || size.Width > MAX_WINDOW_WIDTH || size.Height <= 0 || size.Height > MAX_WINDOW_HEIGHT {
        return Err(Error::new(E_FAIL, "unsupported capture dimensions"));
    }
    Ok(())
}

fn scale_pixels(source: &[u8], stride: usize, sw: usize, sh: usize,
                dest: &mut [u8], dw: usize, dh: usize) {
    if dw == sw {
        for (y, row) in dest.chunks_exact_mut(dw * 4).take(dh).enumerate() {
            let row_start = (y * sh / dh) * stride;
            row.copy_from_slice(&source[row_start..row_start + dw * 4]);
        }
        return;
    }
    // Horizontal coordinates depend only on frame geometry, not on the row.
    // The WGC source request caps output width at RVF1 MAX_WIDTH.
    let mut offsets = [0usize; MAX_WIDTH as usize];
    let offsets = &mut offsets[..dw];
    for (x, offset) in offsets.iter_mut().enumerate() {
        *offset = (x * sw / dw) * 4;
    }
    for (y, row) in dest.chunks_exact_mut(dw * 4).take(dh).enumerate() {
        let row_start = (y * sh / dh) * stride;
        for (pixel, &offset) in row.chunks_exact_mut(4).zip(offsets.iter()) {
            let offset = row_start + offset;
            pixel.copy_from_slice(&source[offset..offset+4]);
        }
    }
}

fn report(out: &mut impl Write, status: Signal, generation: u64, sequence: u64) -> io::Result<()> {
    packet(out, Header { status, generation, sequence, width: 0, height: 0, captured: 0 }, &[])
}

fn packet(out: &mut impl Write, header: Header, data: &[u8]) -> io::Result<()> {
    if header.payload_len()? != data.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    out.write_all(&Wire::from(header))?;
    out.write_all(data)?;
    out.flush()
}

fn error_code(error: &Error) -> Signal {
    if error.code() == E_ACCESSDENIED {
        Signal::AccessDenied
    } else if [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].contains(&error.code()) {
        Signal::DeviceReset
    } else {
        Signal::Unsupported
    }
}

fn qpc_100ns(frequency: i64) -> Option<i64> {
    let mut counter = 0;
    unsafe { QueryPerformanceCounter(&mut counter).ok()? };
    (i128::from(counter) * 10_000_000 / i128::from(frequency)).try_into().ok()
}

// An owned capture delivered compositor timestamps up to 10.52 ms ahead
// of the receiving clock. Keep the original timestamp. Only the producer
// can defer a frame, after unmapping and closing it, for at most one
// requested 60 Hz interval. RVF1 consumers still reject all future times.
fn defer_by(captured: i64, now: i64) -> Option<Duration> {
    if captured <= 0 || now <= 0 { return None; }
    let ticks = captured.saturating_sub(now).max(0);
    (ticks <= 10_000_000 / 60).then(|| Duration::from_nanos(ticks as u64 * 100))
}

pub(super) fn run() -> io::Result<()> {
    let out = &mut io::stdout().lock();
    let mut generation = 1;
    let Some(source) = Source::parse() else { return report(out, Signal::SourceLost, generation, 0) };
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let Ok(_runtime) = Runtime::start() else { return report(out, Signal::Unsupported, generation, 0) };
    let _identity = match source.pin_process() {
        Ok(identity) => identity,
        Err(error) => {
            let code = if error.code() == E_ACCESSDENIED { Signal::AccessDenied } else { Signal::SourceLost };
            return report(out, code, generation, 0);
        }
    };
    let mut capture = match Capture::start(&source) {
        Ok(capture) => capture,
        Err(error) => return report(out, error_code(&error), generation, 0),
    };
    let interval = Duration::from_secs_f64(1.0 / f64::from(source.fps));
    let mut sequence = 0;
    let mut last_capture = 0;
    let mut last_crop = None;
    let mut last_frame_at = Instant::now();
    let mut last_status = Instant::now() - Duration::from_secs(1);
    let mut paused = false;
    let mut reset_attempted = false;
    let mut resume_time = 0;
    let mut frequency = 0;
    if unsafe { QueryPerformanceFrequency(&mut frequency).is_err() } || frequency <= 0 {
        return report(out, Signal::Unsupported, generation, 0);
    }

    loop {
        let tick = Instant::now();
        if !source.owns_window() || capture.closed.load(Ordering::Acquire) {
            return report(out, Signal::SourceLost, generation + 1, sequence);
        }
        if unsafe { IsIconic(source.hwnd).as_bool() } {
            if !paused || last_status.elapsed() >= Duration::from_millis(250) {
                if !paused { generation += 1; }
                report(out, Signal::Minimized, generation, sequence)?;
                last_status = Instant::now();
            }
            paused = true;
        } else {
            if paused {
                let Some(now) = qpc_100ns(frequency) else {
                    return report(out, Signal::Unsupported, generation + 1, sequence);
                };
                resume_time = now;
                generation += 1;
                paused = false;
                last_frame_at = tick;
            }
            if let Some(frame) = capture.latest() {
                let measured: Result<(i64, SizeInt32)> = (|| {
                    let captured = frame.SystemRelativeTime()?.Duration;
                    let size = frame.ContentSize()?;
                    Ok((captured, size))
                })();
                if let Ok((captured, size)) = measured {
                    if size != capture.size {
                        let _ = frame.Close();
                        if capture.resize(size).is_err() {
                            return report(out, Signal::GeometryUnavailable, generation + 1, sequence);
                        }
                        generation += 1;
                        last_crop = None;
                        report(out, Signal::GeometryUnavailable, generation, sequence)?;
                    } else if captured > last_capture && captured >= resume_time {
                        if let Some(crop) = source.crop(size) {
                            if last_crop != Some(crop) { generation += 1; last_crop = Some(crop); }
                            let copy = (|| {
                                let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                                let texture: ID3D11Texture2D = unsafe { surface.GetInterface()? };
                                capture.copy_client(&texture, crop, source.width)
                            })();
                            let _ = frame.Close();
                            match copy {
                                Ok((width,height)) => {
                                    let delay = qpc_100ns(frequency).and_then(|now| defer_by(captured, now));
                                    let due = match delay {
                                        None => false,
                                        Some(Duration::ZERO) => true,
                                        Some(wait) => {
                                            std::thread::sleep(wait);
                                            qpc_100ns(frequency).is_some_and(|now| now >= captured)
                                                && source.crop(size) == Some(crop)
                                        }
                                    };
                                    if !source.owns_window() || capture.closed.load(Ordering::Acquire) {
                                        return report(out, Signal::SourceLost, generation + 1, sequence);
                                    }
                                    if due && !unsafe { IsIconic(source.hwnd).as_bool() } {
                                        sequence += 1;
                                        let header = Header { status: Signal::Live, width, height, generation, sequence, captured };
                                        packet(out, header, &capture.pixels)?;
                                        last_capture = captured;
                                        last_frame_at = tick;
                                    }
                                }
                                Err(error) => {
                                    let code = error_code(&error);
                                    generation += 1;
                                    report(out, code, generation, sequence)?;
                                    if code != Signal::DeviceReset || reset_attempted { return Ok(()); }
                                    reset_attempted = true;
                                    drop(capture);
                                    capture = match Capture::start(&source) {
                                        Ok(capture) => capture,
                                        Err(error) => return report(out, error_code(&error), generation, sequence),
                                    };
                                }
                            }
                        } else {
                            let _ = frame.Close();
                            if last_crop.take().is_some() { generation += 1; }
                            if last_status.elapsed() >= Duration::from_millis(250) {
                                report(out, Signal::GeometryUnavailable, generation, sequence)?;
                                last_status = tick;
                            }
                        }
                    } else {
                        let _ = frame.Close();
                    }
                } else {
                    let _ = frame.Close();
                }
            }
            if last_frame_at.elapsed() >= Duration::from_millis(500) && last_status.elapsed() >= Duration::from_millis(250) {
                report(out, Signal::Heartbeat, generation, sequence)?;
                last_status = tick;
            }
        }
        std::thread::sleep(interval.saturating_sub(tick.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_frame_can_be_deferred_but_never_retimestamped() {
        assert_eq!(defer_by(0, 5), None);
        assert_eq!(defer_by(1, 0), None);
        assert_eq!(defer_by(200, 201), Some(Duration::ZERO));
        assert_eq!(defer_by(200, 200), Some(Duration::ZERO));
        assert_eq!(defer_by(105_163, 1), Some(Duration::from_nanos(10_516_200)));
        assert_eq!(defer_by(166_668, 1), None);
        assert_eq!(defer_by(i64::MAX, 1), None);
    }

    #[test]
    fn refuses_inconsistent_packets_before_writing_any_header() {
        for (code, size, generation, sequence, stamp, len) in [
            (Signal::Live, 1, 1, 1, 1, 3), (Signal::Live, 1, 1, 1, 1, 5),
            (Signal::Live, 1, 1, 0, 1, 4), (Signal::Live, 1, 1, 1, 0, 4),
            (Signal::Live, 1, 1 << 63, 1, 1, 4), (Signal::Live, 1, 1, 1 << 63, 1, 4),
            (Signal::Live, 1, 0, 1, 1, 4), (Signal::Live, 0, 1, 1, 1, 0),
            (Signal::Heartbeat, 0, 1, 1, 0, 4), (Signal::Minimized, 1, 1, 1, 0, 4),
            (Signal::SourceLost, 0, 1, 1, 1, 0),
        ] {
            let mut output = Vec::new();
            let header = Header { status: code, width: size, height: size, generation, sequence, captured: stamp };
            assert!(packet(&mut output, header, &[0; 5][..len]).is_err());
            assert!(output.is_empty());
        }
    }

    #[test]
    fn header_is_little_endian_and_bounded() {
        let mut bytes = Vec::new();
        use Signal::*;
        for (code, state) in [Heartbeat, Minimized, SourceLost, Unsupported, AccessDenied, GeometryUnavailable, DeviceReset]
            .into_iter().enumerate()
        {
            report(&mut bytes, state, 2, 3).unwrap();
            assert_eq!(bytes.len(), 40);
            assert_eq!(&bytes[4..8], &((code + 1) as u32).to_le_bytes());
            assert_eq!(Header::try_from(Wire::try_from(bytes.as_slice()).unwrap()).unwrap().status, state);
            bytes.clear();
        }
        let header = Header { status: Live, width: 1, height: 1, generation: 2, sequence: 3, captured: 5 };
        packet(&mut bytes, header, &[1,2,3,4]).unwrap();
        assert_eq!(&bytes[4..8], &[0; 4]);
        assert_eq!(&bytes[..4], b"RVF1");
        assert_eq!(u64::from_le_bytes(bytes[16..24].try_into().unwrap()), 2);
        assert_eq!(u64::from_le_bytes(bytes[24..32].try_into().unwrap()), 3);
        assert_eq!(i64::from_le_bytes(bytes[32..40].try_into().unwrap()), 5);
        assert_eq!(&bytes[40..], &[1,2,3,4]);
    }

    // Independent scalar reference: read one source pixel at its mathematical
    // nearest-neighbour coordinate. Include odd sizes and padding sentinels.
    fn reference_scaling(source: &[u8], stride: usize, sw: usize, sh: usize,
                         dw: usize, dh: usize) -> Vec<u8> {
        let mut dest = Vec::with_capacity(dw * dh * 4);
        for y in 0..dh {
            for x in 0..dw {
                let offset = (y * sh / dh) * stride + (x * sw / dw) * 4;
                dest.extend_from_slice(&source[offset..offset+4]);
            }
        }
        dest
    }

    fn assert_scaling_matches(sw: usize, sh: usize, dw: usize, dh: usize, pad: usize) {
        let stride = sw * 4 + pad;
        let mut source = vec![255; stride * sh];
        for y in 0..sh {
            for x in 0..sw * 4 {
                source[y * stride + x] = ((x * 17 + y * 29) % 251) as u8;
            }
        }
        let mut dest = vec![0; dw * dh * 4];
        scale_pixels(&source, stride, sw, sh, &mut dest, dw, dh);
        assert_eq!(dest, reference_scaling(&source, stride, sw, sh, dw, dh),
                   "{sw}x{sh} -> {dw}x{dh}, pad {pad}");
    }

    #[test]
    fn scaling_matches_reference_for_downscaling_and_odd_sizes() {
        for sw in 1..=16 {
            for sh in 1..=12 {
                for dw in 1..=sw {
                    for dh in 1..=sh {
                        assert_scaling_matches(sw, sh, dw, dh, 7);
                    }
                }
            }
        }
    }

    #[test]
    fn scaling_matches_reference_across_frame_geometry_changes() {
        for (sw, sh, dw, dh, pad) in [
            (4096, 2160, 1280, 675, 64), (360, 240, 320, 213, 64),
            (1920, 1080, 960, 540, 32), (1920, 1080, 1280, 720, 32),
            (1280, 720, 1280, 720, 0), (4096, 120, 160, 4, 33),
        ] {
            assert_scaling_matches(sw, sh, dw, dh, pad);
        }
    }

    #[test]
    fn scaling_uses_row_pitch_and_does_not_read_padding() {
        let src: Vec<_> = (0..36).collect();
        let mut dest = [0; 16];
        scale_pixels(&src,12,2,3,&mut dest,2,2);
        assert_eq!(&dest[..8], &src[..8]);
        assert_eq!(&dest[8..], &src[12..20]);
    }
}
