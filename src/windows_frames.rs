use crate::jobs::Cancel;
use anyhow::{Result, ensure};
use parking_lot::{Condvar, Mutex};
use std::{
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
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    core::IInspectable,
};

pub(super) struct Frame(pub(super) Direct3D11CaptureFrame);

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

pub(super) struct Snapshot {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    requested_after: i64,
    frames: Arc<(Mutex<Pending>, Condvar)>,
    arrival: Option<i64>,
    closed: Option<i64>,
}

impl Snapshot {
    pub(super) fn open(item: GraphicsCaptureItem, device: IDirect3DDevice) -> Result<Self> {
        let requested_after = composition_time()?;
        let size = item.Size()?;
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
        let mut snapshot = Self {
            item,
            pool,
            session,
            requested_after,
            frames: Arc::default(),
            arrival: None,
            closed: None,
        };
        let frames = Arc::downgrade(&snapshot.frames);
        snapshot.arrival = Some(snapshot.pool.FrameArrived(&TypedEventHandler::<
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
        let frames = Arc::downgrade(&snapshot.frames);
        snapshot.closed = Some(snapshot.item.Closed(&TypedEventHandler::<
            GraphicsCaptureItem,
            IInspectable,
        >::new(move |_, _| {
            if let Some(frames) = frames.upgrade() {
                frames.0.lock().closed = true;
                frames.1.notify_all();
            }
            Ok(())
        }))?);
        let _ = snapshot.session.SetIsCursorCaptureEnabled(false);
        snapshot.session.StartCapture()?;
        Ok(snapshot)
    }

    pub(super) fn capture(&self, token: &Cancel) -> Result<Arc<Frame>> {
        self.frame(token, false)
    }

    pub(super) fn latest(&self, token: &Cancel) -> Result<Arc<Frame>> {
        self.frame(token, true)
    }

    fn frame(&self, token: &Cancel, retain: bool) -> Result<Arc<Frame>> {
        let started = Instant::now();
        let (pending, available) = &*self.frames;
        let mut pending = pending.lock();
        loop {
            token.check()?;
            ensure!(!pending.closed, "Windows closed the selected capture");
            if let Some(frame) = pending.latest.clone()
                && frame.0.SystemRelativeTime()?.Duration > self.requested_after
            {
                if !retain {
                    pending.latest.take();
                }
                return Ok(frame);
            }
            ensure!(
                started.elapsed() < Duration::from_secs(3),
                "No fresh capture frame arrived"
            );
            available.wait_for(&mut pending, Duration::from_millis(20));
        }
    }
}

impl Drop for Snapshot {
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

pub(super) fn composition_time() -> Result<i64> {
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
