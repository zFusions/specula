//! Embedded GGUF inference — the model runs inside the Specula process,
//! no Ollama server required. Mirrors how Handy ships ggml models.

use std::io::{Read, Write};

use sha2::Digest;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::sampling::LlamaSampler;

use crate::error::{EngineError, EngineResult};

const MODEL_FILE: &str = "gemma3-1b-it-qat.gguf";
const MODEL_SHA256: &str = "57c9b4a897df8d1ba26a152eb7b98e8dc743e21a5d5492f8183270565b84932b";
const MODEL_URL: &str = "https://registry.ollama.ai/v2/library/gemma3/blobs/sha256:57c9b4a897df8d1ba26a152eb7b98e8dc743e21a5d5492f8183270565b84932b";
const STOP_TOKEN: &str = "<end_of_turn>";
const N_CTX: u32 = 8192;

fn le<E: std::fmt::Display>(e: E) -> EngineError {
    EngineError::Other(format!("local LLM: {e}"))
}

struct Loaded {
    backend: llama_cpp_2::llama_backend::LlamaBackend,
    model: LlamaModel,
}

static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

fn model_path(data_dir: &Path) -> PathBuf {
    data_dir.join("models").join(MODEL_FILE)
}

fn ensure_model(data_dir: &Path) -> EngineResult<PathBuf> {
    let path = model_path(data_dir);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("gguf.part");
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(3600))
        .build()?;
    let mut resp = client.get(MODEL_URL).send()?;
    if !resp.status().is_success() {
        return Err(EngineError::Other(format!(
            "model download HTTP {}",
            resp.status()
        )));
    }
    let mut file = std::fs::File::create(&tmp)?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
    }
    file.sync_all()?;
    drop(file);
    // The model is native code input for llama.cpp: never load a file that
    // is not byte-for-byte the pinned blob (truncated or tampered download).
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != MODEL_SHA256 {
        let _ = std::fs::remove_file(&tmp);
        return Err(EngineError::Other(format!(
            "model checksum mismatch (got {digest})"
        )));
    }
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

fn load(data_dir: &Path) -> EngineResult<()> {
    let mut guard = LOADED.lock().unwrap();
    if guard.is_some() {
        return Ok(());
    }
    let path = ensure_model(data_dir)?;
    let backend = llama_cpp_2::llama_backend::LlamaBackend::init().map_err(le)?;
    let model =
        LlamaModel::load_from_file(&backend, &path, &LlamaModelParams::default()).map_err(le)?;
    *guard = Some(Loaded { backend, model });
    Ok(())
}

/// Chat completion through the embedded model. `num_predict` caps output
/// tokens. Err means callers should fall back to Ollama or extractive output.
pub fn chat(system: &str, user: &str, num_predict: u32, data_dir: &Path) -> EngineResult<String> {
    chat_inner(system, user, num_predict, data_dir)
}

fn chat_inner(system: &str, user: &str, num_predict: u32, data_dir: &Path) -> EngineResult<String> {
    load(data_dir)?;
    let guard = LOADED.lock().unwrap();
    let loaded = guard.as_ref().unwrap();
    let model = &loaded.model;
    let vocab = model.vocab();

    // Ollama's GGUF blobs carry no embedded chat template — build the
    // Gemma3 prompt manually, matching the template used by Ollama:
    // system and user each become a user turn, then the model turn opens.
    let prompt = format!(
        "<start_of_turn>user\n{system}<end_of_turn>\n<start_of_turn>user\n{user}<end_of_turn>\n<start_of_turn>model\n"
    );
    let tokens = vocab.tokenize(prompt.as_bytes(), true, true);
    if tokens.is_empty() {
        return Err(EngineError::Other("empty prompt tokenization".into()));
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(4);
    let mut ctx = model
        .new_context(
            &loaded.backend,
            LlamaContextParams::default()
                .with_n_ctx(NonZeroU32::new(N_CTX))
                .with_n_batch(N_CTX)
                .with_n_threads(threads)
                .with_n_threads_batch(threads),
        )
        .map_err(le)?;

    let samplers = vec![LlamaSampler::temp(0.1), LlamaSampler::dist(7)];
    let mut sampler = LlamaSampler::chain_simple(samplers);

    let cap = tokens.len() + num_predict as usize + 16;
    let mut batch = LlamaBatch::new(cap, 1);
    for (i, &t) in tokens.iter().enumerate() {
        batch
            .add(t, i as i32, &[0], i == tokens.len() - 1)
            .map_err(le)?;
    }
    ctx.decode(&mut batch).map_err(le)?;

    let mut out: Vec<u8> = Vec::new();
    let mut token = sampler.sample(&ctx, (tokens.len() - 1) as i32);
    for pos in (tokens.len() as i32..).take(num_predict as usize) {
        if vocab.is_eog(token) {
            break;
        }
        out.extend_from_slice(&vocab.token_to_piece(token, true, None));
        if String::from_utf8_lossy(&out).contains(STOP_TOKEN) {
            break;
        }
        batch.clear();
        batch.add(token, pos, &[0], true).map_err(le)?;
        ctx.decode(&mut batch).map_err(le)?;
        sampler.accept(token);
        token = sampler.sample(&ctx, 0);
    }

    let text = String::from_utf8_lossy(&out).to_string();
    let cleaned = text
        .split(STOP_TOKEN)
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(cleaned)
}
