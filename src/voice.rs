use crate::{jobs::Cancel, state::Shared, transfer::Transfer};
use anyhow::{Result, ensure};
use base64::Engine;
use std::{fs, sync::Arc};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const MODEL: &str = "ggml-tiny-q5_1.bin";
const SHA: &str = "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7";
const SOURCE: &str = concat!(
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/",
    "5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin"
);

fn transcribe(state: &Shared, pcm: &str, token: &Arc<Cancel>) -> Result<String> {
    ensure!(pcm.len() <= 3_000_000, "Voice prompt exceeds one minute");
    let bytes = base64::engine::general_purpose::STANDARD.decode(pcm)?;
    ensure!(
        bytes.len() % 2 == 0 && (3200..=1_920_000).contains(&bytes.len()),
        "Invalid voice recording"
    );
    let samples: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| f32::from(i16::from_le_bytes(*p)) / 32768.0)
        .collect();
    let dir = state
        .settings
        .lock()
        .model_dir(&state.root)
        .join("ClickCue-voice");
    fs::create_dir_all(&dir)?;
    let path = dir.join(MODEL);
    if !path.is_file() {
        let tmp = tempfile::tempdir_in(&dir)?;
        let part = tmp.path().join(MODEL);
        state.jobs.status.lock().download = Some(("Downloading Whisper".into(), 0.0));
        Transfer {
            token,
            jobs: &state.jobs,
        }
        .file(SOURCE, &part, Some(SHA), 32152673, (0, 0), "Whisper tiny")?;
        token.check()?;
        fs::rename(part, &path)?;
        state.jobs.status.lock().download = None;
    }
    token.check()?;
    let ctx = WhisperContext::new_with_params(path, WhisperContextParameters::default())?;
    let mut inference = ctx.create_state()?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(4);
    params.set_translate(false);
    params.set_language(None);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    unsafe extern "C" fn aborted(data: *mut std::ffi::c_void) -> bool {
        // The owning Arc stays alive until the synchronous full() call has joined its workers.
        unsafe { &*data.cast::<Cancel>() }.check().is_err()
    }
    unsafe {
        params.set_abort_callback(Some(aborted));
        params.set_abort_callback_user_data(Arc::as_ptr(token).cast_mut().cast());
    }
    inference.full(params, &samples)?;
    token.check()?;
    let mut text = String::new();
    for segment in inference.as_iter() {
        text.push_str(&segment.to_str_lossy()?);
    }
    Ok(text.trim().to_owned())
}
pub fn dictate(state: &Shared, data: &str) -> Result<String> {
    let token = state.jobs.begin("dictation")?;
    let result = transcribe(state, data, &token);
    state.jobs.finish(
        result
            .as_ref()
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("{e}")),
    );
    result
}
