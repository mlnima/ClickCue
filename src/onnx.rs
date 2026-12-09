use anyhow::{Context, Result, ensure};
use base64::Engine;
use image::imageops::{FilterType, resize};
use ort::{session::Session, value::Tensor};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    path::Path,
};
use tokenizers::Tokenizer;

struct Decision {
    vision: Session,
    embedding: Session,
    head: Session,
    tokenizer: Tokenizer,
    context: usize,
    image_text_length: usize,
}

impl Decision {
    fn load(dir: &Path, library: &Path, context: usize) -> Result<Self> {
        let env = ort::init_from(library)?.build()?;
        let graph = |name: &str| -> Result<Session> {
            let path = dir.join("onnx").join(format!("{name}.onnx"));
            let mut builder = Session::builder(&env)?
                .with_intra_threads(4)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            Ok(builder.commit_from_file(path)?)
        };
        let tokenizer =
            Tokenizer::from_file(dir.join("tokenizer.json")).map_err(anyhow::Error::msg)?;
        let config: Value = crate::storage::load(&dir.join("config.json"))?;
        let length = |field: &str| -> Result<usize> {
            Ok(config[field]
                .as_u64()
                .context("Missing ONNX context limits")?
                .try_into()?)
        };
        Ok(Self {
            vision: graph("vision_encoder")?,
            embedding: graph("embed_tokens_fp16")?,
            head: graph("decision_quantized")?,
            tokenizer,
            context: context.min(length("max_length")?),
            image_text_length: length("image_text_length")?,
        })
    }
    fn image(&mut self, media: &str) -> Result<(usize, Vec<f32>)> {
        let b64 = media.split_once(',').context("Expected a data URL")?.1;
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
        let im = image::load_from_memory(&bytes)?.to_rgb8();
        let ratio = (f64::from(im.width()) / f64::from(im.height())).clamp(1.0 / 32.0, 32.0);
        // Keep a single aspect-correct thumbnail in the publisher's 1024-patch vision budget.
        let w = (16.0 * ratio.sqrt()).floor().clamp(1.0, 32.0) as usize * 2;
        let h = ((16.0 / ratio.sqrt()).floor() as usize).clamp(1, 512 / w) * 2;
        let image = resize(&im, (w * 16) as u32, (h * 16) as u32, FilterType::Triangle);
        let mut pixels = vec![0.0f32; 1024 * 768];
        for (x, y, rgb) in image.enumerate_pixels() {
            let (x, y) = (x as usize, y as usize);
            let base = ((y / 16 * w + x / 16) * 256 + (y % 16) * 16 + x % 16) * 3;
            for k in 0..3 {
                pixels[base + k] = f32::from(rgb[k]) / 127.5 - 1.0;
            }
        }
        let mask: Vec<i64> = (0..1024).map(|i| i64::from(i < w * h)).collect();
        let output = self.vision.run(ort::inputs! {
            "pixel_values"=>Tensor::from_array(([1usize,1024,768],pixels))?,
            "pixel_attention_mask"=>Tensor::from_array(([1usize,1024],mask))?,
            "spatial_shapes"=>Tensor::from_array(([1usize,2],vec![h as i64,w as i64]))?
        })?;
        let (shape, values) = output[0].try_extract_tensor::<f32>()?;
        let hidden = *shape.last().context("Missing vision dimension")? as usize;
        Ok((hidden, values.to_vec()))
    }

    fn tokens(
        &self,
        state: &Value,
        instructions: &str,
        criteria: &BTreeMap<String, String>,
        limit: usize,
    ) -> Result<(Vec<i64>, Vec<i64>)> {
        ensure!(
            criteria.len() >= 2 && limit >= 64,
            "Insufficient context or choices"
        );
        let encode = |s: &str| -> Result<Vec<i64>> {
            let data = self
                .tokenizer
                .encode(s.replace("<|", "< |"), false)
                .map_err(anyhow::Error::msg)?;
            Ok(data.get_ids().iter().copied().map(i64::from).collect())
        };
        let id = |s: &str| {
            self.tokenizer
                .token_to_id(s)
                .map(i64::from)
                .context("Incompatible D1 tokenizer")
        };
        let budget = (criteria.len() * 24 + 32).min(limit / 2).max(96);
        let per = budget
            .saturating_sub(3 * criteria.len())
            .checked_div(criteria.len())
            .unwrap_or(0)
            .max(2);
        let mut q = vec![id("<|reserved_8|>")?];
        q.extend(encode(instructions)?);
        q.truncate(budget);
        let mut markers = vec![];
        for (k, v) in criteria {
            q.push(id("<|reserved_9|>")?);
            markers.push(q.len() as i64);
            q.push(id("<|mask|>")?);
            q.extend(encode(&format!(" {k}: {v}"))?.into_iter().take(per));
            q.push(id("<|reserved_10|>")?);
        }
        q.push(id("<|reserved_11|>")?);
        ensure!(
            q.len() + 2 < limit,
            "Too many candidates for the vision context"
        );
        let mut ids = vec![id("<|startoftext|>")?, id("<|reserved_7|>")?];
        ids.extend(
            encode(&state.to_string())?
                .into_iter()
                .take(limit - q.len() - 2),
        );
        for marker in &mut markers {
            *marker += ids.len() as i64;
        }
        ids.extend(q);
        Ok((ids, markers))
    }
    fn decide(&mut self, req: &Value) -> Result<Value> {
        let question = &req["questions"]["action"];
        let criteria: BTreeMap<String, String> =
            serde_json::from_value(question["criteria"].clone())?;
        let (hidden, mut features) =
            self.image(req["images"][0].as_str().context("Missing image")?)?;
        let prefix = features.len() / hidden;
        let limit = self
            .context
            .saturating_sub(prefix)
            .min(self.image_text_length);
        let (ids, markers) = self.tokens(
            &req["state"],
            question["instructions"].as_str().unwrap_or(""),
            &criteria,
            limit,
        )?;
        let seq = prefix + ids.len();
        let embed = self.embedding.run(ort::inputs! {
            "input_ids"=>Tensor::from_array(([1,ids.len()],ids))?
        })?;
        features.extend_from_slice(embed[0].try_extract_tensor::<f32>()?.1);
        let n = markers.len();
        let output = self.head.run(ort::inputs! {
            "inputs_embeds"=>Tensor::from_array(([1,seq,hidden],features))?,
            "attention_mask"=>Tensor::from_array(([1,seq],vec![1i64;seq]))?,
            "prefix_len"=>Tensor::from_array(([1],vec![prefix as i64]))?,
            "marker_pos"=>Tensor::from_array(([1,n],markers))?,
            "marker_mask"=>Tensor::from_array(([1,n],vec![1i64;n]))?,
            "qtype"=>Tensor::from_array(([1],vec![0i64]))?
        })?;
        let logits = output[0].try_extract_tensor::<f32>()?.1;
        let logits = logits.get(..n).context("Incomplete choice scores")?;
        let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let values: Vec<_> = logits.iter().map(|x| f64::from(*x - max).exp()).collect();
        let sum: f64 = values.iter().sum();
        ensure!(sum.is_finite() && sum > 0.0, "Invalid decision scores");
        let probs: BTreeMap<_, _> = criteria
            .keys()
            .zip(values.iter().map(|v| v / sum))
            .collect();
        let choice = probs.iter().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        Ok(json!({"answers":{"action":{"choice":choice,"probabilities":probs}}}))
    }
}

pub fn serve(args: &[String]) -> Result<()> {
    ensure!(args.len() == 3, "Missing ONNX worker arguments");
    let mut model = Decision::load(Path::new(&args[0]), Path::new(&args[1]), args[2].parse()?)?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}", json!({"ready":true}))?;
    out.flush()?;
    for line in std::io::stdin().lock().lines() {
        let response = model
            .decide(&serde_json::from_str(&line?)?)
            .unwrap_or_else(|e| json!({"error":e.to_string()}));
        writeln!(out, "{response}")?;
        out.flush()?;
    }
    Ok(())
}
