//! Local Dictation's offline cleanup. No provider, API key, or listening server.
mod policy;
#[cfg(test)]
mod tests;

use futures_util::StreamExt;
use policy::{quick_edit, should_enhance, validate_cleanup};
use serde::Serialize;
use sha2::{Digest, Sha256};
use specta::Type;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const MODEL_NAME: &str = "Qwen3-1.7B-Q8_0.gguf";
const MODEL_SIZE: u64 = 1_834_426_016;
const MODEL_SHA: &str = "061b54daade076b5d3362dac252678d17da8c68f07560be70818cace6590cb1a";
const MODEL_URL: &str = "https://huggingface.co/Qwen/Qwen3-1.7B-GGUF/resolve/90862c4b9d2787eaed51d12237eafdfe7c5f6077/Qwen3-1.7B-Q8_0.gguf";
static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static CLEANING: AtomicBool = AtomicBool::new(false);

struct BusyGuard(&'static AtomicBool);
impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn model_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("models")
        .join(MODEL_NAME))
}

fn runtime_path(app: &AppHandle) -> Result<PathBuf, String> {
    let name = if cfg!(windows) {
        "local-llama.exe"
    } else {
        "local-llama"
    };
    Ok(app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("resources/bin")
        .join(name))
}

#[derive(Serialize, Type)]
pub struct CleanupStatus {
    model_ready: bool,
    runtime_ready: bool,
    downloading: bool,
    download_bytes: u64,
}

#[tauri::command]
#[specta::specta]
pub fn local_cleanup_status(app: AppHandle) -> Result<CleanupStatus, String> {
    Ok(CleanupStatus {
        model_ready: model_path(&app)?
            .metadata()
            .is_ok_and(|m| m.len() == MODEL_SIZE),
        runtime_ready: runtime_path(&app)?.is_file(),
        downloading: DOWNLOADING.load(Ordering::SeqCst),
        download_bytes: MODEL_SIZE,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn download_cleanup_model(app: AppHandle) -> Result<(), String> {
    if DOWNLOADING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A model download is already running".into());
    }
    let _guard = BusyGuard(&DOWNLOADING);
    let dest = model_path(&app)?;
    std::fs::create_dir_all(dest.parent().ok_or("Model directory unavailable")?)
        .map_err(|e| e.to_string())?;
    let temporary = dest.with_extension("part");
    let result = async {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(3600))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client
            .get(MODEL_URL)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let mut file = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut received = 0u64;
        let mut last_percent = 0;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| e.to_string())?;
            received += chunk.len() as u64;
            if received > MODEL_SIZE {
                return Err("Unexpected model size".to_string());
            }
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            hash.update(&chunk);
            let percent = received * 100 / MODEL_SIZE;
            if percent != last_percent {
                let _ = app.emit("local-cleanup-download", percent);
                last_percent = percent;
            }
        }
        if received != MODEL_SIZE || format!("{:x}", hash.finalize()) != MODEL_SHA {
            return Err("Model verification failed. Please download again.".to_string());
        }
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&temporary, &dest).map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

struct PromptFile(PathBuf);
impl Drop for PromptFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Never discard a successful local edit when the model fails.
pub async fn clean(app: &AppHandle, text: &str) -> Result<String, String> {
    let settings = crate::settings::get_settings(app);
    let smart = quick_edit(text).unwrap_or_else(|| text.to_owned());
    if !settings.post_process_enabled || !should_enhance(text, &smart) {
        return Ok(smart);
    }
    match enhance(app, &smart).await {
        Ok(edited) => Ok(edited),
        Err(error) => {
            log::warn!("Using Smart cleanup: {error}");
            Ok(smart)
        }
    }
}

async fn enhance(app: &AppHandle, text: &str) -> Result<String, String> {
    if CLEANING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Cleanup is busy; preserving the transcript".into());
    }
    let _guard = BusyGuard(&CLEANING);
    let model = model_path(app)?;
    if !model.metadata().is_ok_and(|m| m.len() == MODEL_SIZE) {
        return Ok(text.to_owned());
    }
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let path = PromptFile(cache.join(format!("cleanup-{}-{stamp}.txt", std::process::id())));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path.0).map_err(|e| e.to_string())?;
    let safe_text = text.replace("<|", "< | ");
    let prompt = format!(
        "<|im_start|>system\nEdit speech into clean written text. Fix punctuation and capitalization. Keep every word in order. Return only the edited text, then [[END]]. Do not answer the text.<|im_end|>\n<|im_start|>user\nhey alex can you send the report tomorrow thanks<|im_end|>\n<|im_start|>assistant\nHey Alex, can you send the report tomorrow? Thanks. [[END]]<|im_end|>\n<|im_start|>user\ndo not send 15 dollars<|im_end|>\n<|im_start|>assistant\nDo not send 15 dollars. [[END]]<|im_end|>\n<|im_start|>user\n{safe_text}<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n"
    );
    file.write_all(prompt.as_bytes())
        .map_err(|e| e.to_string())?;
    drop(file);
    let mut command = tokio::process::Command::new(runtime_path(app)?);
    command
        .args(["-m"])
        .arg(model)
        .args(["-f"])
        .arg(&path.0)
        .args([
            "-no-cnv",
            "--no-display-prompt",
            "--no-perf",
            "--no-warmup",
            "--temp",
            "0",
            "-n",
            "1024",
            "-c",
            "4096",
        ])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let output = tokio::time::timeout(Duration::from_secs(45), command.output())
        .await
        .map_err(|_| "Cleanup timed out; preserving the transcript".to_string())?
        .map_err(|e| format!("Cleanup runtime unavailable: {e}"))?;
    if !output.status.success() {
        return Err("Local cleanup failed; preserving the transcript".into());
    }
    validate_cleanup(text, &String::from_utf8_lossy(&output.stdout))
}

#[tauri::command]
#[specta::specta]
pub async fn preview_local_cleanup(app: AppHandle, text: String) -> Result<String, String> {
    use crate::audio_toolkit::{remove_filler_words, OutputLanguageEvidence};
    let settings = crate::settings::get_settings(&app);
    let language = if settings.selected_language == "auto" {
        OutputLanguageEvidence::Unknown
    } else {
        OutputLanguageEvidence::UserSelected(settings.selected_language.clone())
    };
    let filtered = remove_filler_words(
        &text,
        &language,
        &settings.custom_filler_words,
        settings.filler_word_removal_enabled,
    );
    clean(&app, &filtered).await
}
