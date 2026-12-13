use crate::{jobs::Cancel, scope::Rect, state::Shared, transfer::Transfer, workflow_ocr::Text};
use anyhow::Result;
use image::RgbImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use std::path::Path;

const MODELS: [(&str, &str); 2] = [
    (
        "text-detection",
        "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
    ),
    (
        "text-recognition",
        "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
    ),
];

pub fn install(state: &Shared, token: &Cancel) -> Result<()> {
    let root = state.root.join("workflows/ocr");
    std::fs::create_dir_all(&root)?;
    for (name, hash) in MODELS {
        let path = root.join(format!("{name}.onnx"));
        if path.is_file() {
            continue;
        }
        let temp = tempfile::tempdir_in(&root)?;
        let part = temp.path().join("model.onnx");
        let url = format!("https://ocrs-models.s3-accelerate.amazonaws.com/{name}.onnx");
        Transfer {
            token,
            jobs: &state.jobs,
        }
        .file(&url, &part, Some(hash), 0, (0, 0), name)?;
        std::fs::rename(part, path)?;
    }
    state.jobs.status.lock().download = None;
    Ok(())
}

pub fn engine(root: &Path) -> Result<OcrEngine> {
    let params = OcrEngineParams {
        detection_model: Some(rten::Model::load_file(root.join("text-detection.onnx"))?),
        recognition_model: Some(rten::Model::load_file(root.join("text-recognition.onnx"))?),
        ..Default::default()
    };
    Ok(OcrEngine::new(params)?)
}

pub fn recognize(engine: &OcrEngine, image: &RgbImage) -> Result<Vec<Text>> {
    let input =
        engine.prepare_input(ImageSource::from_bytes(image.as_raw(), image.dimensions())?)?;
    let words = engine.detect_words(&input)?;
    let lines = engine.find_text_lines(&input, &words);
    let recognized = engine.recognize_text(&input, &lines)?;
    let mut result = vec![];
    for line in recognized.into_iter().flatten() {
        result.push(item(&line, line.to_string()));
        for word in line.words() {
            result.push(item(&word, word.to_string()));
        }
    }
    Ok(result)
}

fn item(value: &impl TextItem, text: String) -> Text {
    let bounds = value.bounding_rect();
    Text {
        value: text,
        rect: Rect {
            x: bounds.left(),
            y: bounds.top(),
            width: bounds.width() as u32,
            height: bounds.height() as u32,
        },
    }
}
