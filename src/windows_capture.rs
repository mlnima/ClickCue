use crate::{desktop_capture::Source, jobs::Cancel, scope::Rect};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use parking_lot::{Condvar, Mutex};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::DirectXPixelFormat,
    },
    Win32::{
        Foundation::HWND,
        Graphics::Gdi::HMONITOR,
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::Graphics::Capture::IGraphicsCaptureItemInterop,
        },
    },
    core::{IInspectable, factory},
};

#[path = "windows_pixels.rs"]
mod pixels;

struct Frame(Direct3D11CaptureFrame);

impl Drop for Frame {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

#[derive(Default)]
struct Pending {
    latest: Option<Arc<Frame>>,
    closed: bool,
}

struct Stream {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    readback: pixels::Readback,
    dimensions: (u32, u32),
    frames: Arc<(Mutex<Pending>, Condvar)>,
    newer_than: Option<i64>,
    arrival: Option<i64>,
    closed: Option<i64>,
}

impl Stream {
    fn open(source: Source, dimensions: (u32, u32)) -> Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe {
            match source {
                Source::Window { id, .. } => interop.CreateForWindow(HWND(id as usize as _))?,
                Source::Display { id } => interop.CreateForMonitor(HMONITOR(id as usize as _))?,
            }
        };
        let size = item.Size()?;
        let (readback, device) = pixels::Readback::open()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            3,
            size,
        )?;
        let session = match pool.CreateCaptureSession(&item) {
            Ok(session) => session,
            Err(error) => {
                let _ = pool.Close();
                return Err(error.into());
            }
        };
        let mut stream = Self {
            item,
            pool,
            session,
            readback,
            dimensions,
            frames: Arc::default(),
            newer_than: None,
            arrival: None,
            closed: None,
        };
        let frames = Arc::downgrade(&stream.frames);
        stream.arrival = Some(stream.pool.FrameArrived(&TypedEventHandler::<
            Direct3D11CaptureFramePool,
            IInspectable,
        >::new(move |pool, _| {
            if let Some(frames) = frames.upgrade()
                && let Some(pool) = pool.as_ref()
                && let Ok(frame) = pool.TryGetNextFrame()
            {
                let next = Arc::new(Frame(frame));
                let swap = {
                    let mut pending = frames.0.lock();
                    if pending.closed {
                        Some(next)
                    } else {
                        pending.latest.replace(next)
                    }
                };
                frames.1.notify_one();
                drop(swap);
            }
            Ok(())
        }))?);
        let frames = Arc::downgrade(&stream.frames);
        stream.closed = Some(stream.item.Closed(&TypedEventHandler::<
            GraphicsCaptureItem,
            IInspectable,
        >::new(move |_, _| {
            if let Some(frames) = frames.upgrade() {
                frames.0.lock().closed = true;
                frames.1.notify_all();
            }
            Ok(())
        }))?);
        let _ = stream.session.SetIsCursorCaptureEnabled(false);
        stream.session.StartCapture()?;
        Ok(stream)
    }

    fn read(&mut self, crop: Rect, token: &Cancel) -> Result<RgbaImage> {
        let started = Instant::now();
        let frame = {
            let (pending, available) = &*self.frames;
            let mut pending = pending.lock();
            loop {
                token.check()?;
                ensure!(!pending.closed, "Windows closed the selected capture");
                if let Some(frame) = &pending.latest {
                    if let Some(rendered) = self.newer_than {
                        if frame.0.SystemRelativeTime()?.Duration > rendered {
                            break frame.clone();
                        }
                    } else {
                        break frame.clone();
                    }
                }
                ensure!(
                    started.elapsed() < Duration::from_secs(3),
                    "No fresh capture frame arrived"
                );
                available.wait_for(&mut pending, Duration::from_millis(20));
            }
        };
        self.newer_than = None;
        let size = frame.0.ContentSize()?;
        ensure!(
            i64::from(crop.x) + i64::from(crop.width) <= i64::from(size.Width)
                && i64::from(crop.y) + i64::from(crop.height) <= i64::from(size.Height),
            "The capture size changed"
        );
        self.readback.pixels(&frame.0.Surface()?, crop)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(arrival) = self.arrival {
            let _ = self.pool.RemoveFrameArrived(arrival);
        }
        if let Some(closed) = self.closed {
            let _ = self.item.RemoveClosed(closed);
        }
        let frame = {
            let mut pending = self.frames.0.lock();
            pending.closed = true;
            pending.latest.take()
        };
        drop(frame);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[derive(Default)]
pub struct WindowsCapture {
    streams: HashMap<Source, Stream>,
}

impl WindowsCapture {
    pub fn read(
        &mut self,
        source: Source,
        area: Rect,
        crop: Rect,
        token: &Cancel,
    ) -> Result<RgbaImage> {
        let dimensions = (area.width, area.height);
        if self
            .streams
            .get(&source)
            .is_some_and(|stream| stream.dimensions != dimensions)
        {
            self.streams.remove(&source);
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = self.streams.entry(source) {
            slot.insert(Stream::open(source, dimensions)?);
        }
        self.streams
            .get_mut(&source)
            .context("Missing Windows capture")?
            .read(crop, token)
    }

    pub fn retain(&mut self, sources: &[Source]) {
        self.streams.retain(|source, _| sources.contains(source));
    }

    pub fn require_next_frame(&mut self, source: Source, rendered_after: i64) {
        if let Some(stream) = self.streams.get_mut(&source) {
            stream.newer_than = Some(rendered_after);
        }
    }
}

pub fn composition_time() -> Result<i64> {
    let mut counter = 0;
    let mut frequency = 0;
    unsafe {
        QueryPerformanceCounter(&mut counter)?;
        QueryPerformanceFrequency(&mut frequency)?;
    }
    ensure!(frequency > 0, "Invalid capture clock frequency");
    let time = i128::from(counter) * 10_000_000 / i128::from(frequency);
    Ok(i64::try_from(time)?)
}
