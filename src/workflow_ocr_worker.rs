use crate::{
    jobs::Cancel,
    scope::Rect,
    workflow_ocr::{self, Text},
};
use anyhow::{Result, bail};
use image::RgbImage;
use parking_lot::{Condvar, Mutex};
use std::{collections::HashMap, path::PathBuf, sync::Arc, thread::JoinHandle, time::Instant};

struct Work {
    id: String,
    image: Arc<RgbImage>,
}
struct Output {
    image: Arc<RgbImage>,
    text: Vec<Text>,
    elapsed_ms: f64,
}
#[derive(Default)]
struct Shared {
    pending: Vec<Work>,
    results: HashMap<String, Output>,
    error: Option<String>,
}

pub struct Worker {
    shared: Arc<Mutex<Shared>>,
    available: Arc<Condvar>,
    stop: Arc<Cancel>,
    thread: Option<JoinHandle<()>>,
    submitted: HashMap<String, (Arc<RgbImage>, Instant)>,
    interval_ms: u64,
}

impl Worker {
    pub fn start(root: PathBuf, interval_ms: u64) -> Result<Self> {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(Cancel::default());
        let available = Arc::new(Condvar::new());
        let wake = available.clone();
        let state = shared.clone();
        let cancel = stop.clone();
        let thread = std::thread::Builder::new()
            .name("workflow-ocr".into())
            .spawn(move || {
                let run = || -> Result<()> {
                    let engine = workflow_ocr::engine(&root)?;
                    while cancel.check().is_ok() {
                        let work = {
                            let mut queue = state.lock();
                            wake.wait_while(&mut queue, |q| {
                                q.pending.is_empty() && cancel.check().is_ok()
                            });
                            if cancel.check().is_err() {
                                break;
                            }
                            queue.pending.remove(0)
                        };
                        let start = Instant::now();
                        let text = workflow_ocr::recognize(&engine, &work.image)?;
                        state.lock().results.insert(
                            work.id,
                            Output {
                                image: work.image,
                                text,
                                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                            },
                        );
                    }
                    Ok(())
                };
                if let Err(error) = run() {
                    state.lock().error = Some(format!("{error:#}"));
                }
            })?;
        Ok(Self {
            shared,
            available,
            stop,
            thread: Some(thread),
            submitted: HashMap::new(),
            interval_ms,
        })
    }

    pub fn retain(&mut self, needed: &std::collections::HashSet<String>) {
        self.submitted.retain(|id, _| needed.contains(id));
        let mut state = self.shared.lock();
        state.results.retain(|id, _| needed.contains(id));
        state.pending.retain(|work| needed.contains(&work.id));
    }

    pub fn read(
        &mut self,
        id: &str,
        image: RgbImage,
        text: &str,
        exact: bool,
        sensitive: bool,
    ) -> Result<Option<(Option<Rect>, f64)>> {
        let image = Arc::new(image);
        let mut shared = self.shared.lock();
        if let Some(error) = &shared.error {
            bail!("OCR: {error}");
        }
        if let Some(output) = shared.results.get(id) {
            let rect = workflow_ocr::find(&output.text, text, exact, sensitive);
            // A present word is reusable only while its pixels remain identical. An absence
            // needs the entire search image to be unchanged; pending OCR never means absent.
            if *output.image == *image
                || (!exact && rect.is_some_and(|r| unchanged(&output.image, &image, r)))
            {
                return Ok(Some((rect, output.elapsed_ms)));
            }
        }
        let submit = self.submitted.get(id).is_none_or(|(last, when)| {
            **last != *image && when.elapsed().as_millis() >= u128::from(self.interval_ms)
        });
        if submit {
            self.submitted
                .insert(id.into(), (image.clone(), Instant::now()));
            if let Some(work) = shared.pending.iter_mut().find(|work| work.id == id) {
                work.image = image;
            } else {
                shared.pending.push(Work {
                    id: id.into(),
                    image,
                });
            }
            self.available.notify_one();
        }
        Ok(None)
    }
}

fn unchanged(before: &RgbImage, after: &RgbImage, rect: Rect) -> bool {
    if before.dimensions() != after.dimensions()
        || rect.x < 0
        || rect.y < 0
        || rect.width == 0
        || rect.height == 0
    {
        return false;
    }
    let right = i64::from(rect.x) + i64::from(rect.width);
    let bottom = i64::from(rect.y) + i64::from(rect.height);
    if right > i64::from(after.width()) || bottom > i64::from(after.height()) {
        return false;
    }
    (rect.y as u32..bottom as u32).all(|y| {
        (rect.x as u32..right as u32).all(|x| before.get_pixel(x, y) == after.get_pixel(x, y))
    })
}

impl Drop for Worker {
    fn drop(&mut self) {
        {
            let _guard = self.shared.lock();
            self.stop.stop();
            self.available.notify_all();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
