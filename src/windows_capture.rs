use crate::{desktop_capture::Source, jobs::Cancel, scope::Rect};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use std::{collections::HashMap, sync::Arc};
use windows::{
    Graphics::Capture::GraphicsCaptureItem,
    Win32::{
        Foundation::HWND, Graphics::Gdi::HMONITOR,
        System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop,
    },
    core::factory,
};

#[path = "windows_frames.rs"]
mod frames;
#[path = "windows_pixels.rs"]
mod pixels;
use frames::{Frame, Snapshot};

struct SourceCapture {
    stream: Option<Snapshot>,
    item: GraphicsCaptureItem,
    readback: pixels::Readback,
    dimensions: (u32, u32),
}

impl SourceCapture {
    fn open(source: Source, dimensions: (u32, u32)) -> Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe {
            match source {
                Source::Window { id, .. } => interop.CreateForWindow(HWND(id as usize as _))?,
                Source::Display { id } => interop.CreateForMonitor(HMONITOR(id as usize as _))?,
            }
        };
        Ok(Self {
            stream: None,
            item,
            readback: pixels::Readback::open()?,
            dimensions,
        })
    }

    fn snapshot(&self, token: &Cancel) -> Result<(Snapshot, Arc<Frame>)> {
        token.check()?;
        // Start a new capture after the agent's delay; retain no frames between observations.
        let snapshot = Snapshot::open(self.item.clone(), self.readback.capture_device()?)?;
        let frame = snapshot.capture(token)?;
        Ok((snapshot, frame))
    }

    fn read(&mut self, crop: Rect, streaming: bool, token: &Cancel) -> Result<RgbaImage> {
        let owned;
        let frame = if streaming {
            if self.stream.is_none() {
                self.stream = Some(Snapshot::open(
                    self.item.clone(),
                    self.readback.capture_device()?,
                )?);
            }
            let stream = self.stream.as_mut().context("Capture stream is missing")?;
            stream.latest(token)?
        } else {
            let (snapshot, frame) = self.snapshot(token)?;
            owned = snapshot;
            let _ = &owned;
            frame
        };
        let size = frame.0.ContentSize()?;
        ensure!(
            i64::from(crop.x) + i64::from(crop.width) <= i64::from(size.Width)
                && i64::from(crop.y) + i64::from(crop.height) <= i64::from(size.Height),
            "The capture size changed"
        );
        self.readback.pixels(&frame.0.Surface()?, crop)
    }
}

#[derive(Default)]
pub struct WindowsCapture {
    sources: HashMap<Source, SourceCapture>,
    streaming: bool,
}

impl WindowsCapture {
    pub fn streaming() -> Self {
        Self {
            streaming: true,
            ..Default::default()
        }
    }

    pub fn read(
        &mut self,
        source: Source,
        area: Rect,
        crop: Rect,
        token: &Cancel,
    ) -> Result<RgbaImage> {
        let dimensions = (area.width, area.height);
        if self
            .sources
            .get(&source)
            .is_some_and(|capture| capture.dimensions != dimensions)
        {
            self.sources.remove(&source);
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = self.sources.entry(source) {
            slot.insert(SourceCapture::open(source, dimensions)?);
        }
        self.sources
            .get_mut(&source)
            .context("Missing Windows capture")?
            .read(crop, self.streaming, token)
    }

    pub fn retain(&mut self, sources: &[Source]) {
        self.sources.retain(|source, _| sources.contains(source));
    }
}
