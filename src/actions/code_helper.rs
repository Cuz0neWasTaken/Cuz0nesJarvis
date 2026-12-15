//! 1:1 port of `actions/code_helper.py` (auto, write, edit, explain, run, build, optimize, screen_debug).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use serde_json::Value;

use crate::actions::screen_processor::capture_screen_png_with_size;
use crate::core::gemini_rest::{self, MODEL_FLASH};
use crate::core::paths::{configure_hidden_tokio, desktop_dir, find_python};
use crate::ui::UiBridge;

fn ext_for_lang(lang: &str) -> &'static str {
    match lang.trim().to_lowercase().as_str() {
        "python" | "py" => ".py",
        "javascript" | "js" => ".js",
        "typescript" | "ts" => ".ts",
        "html" => ".html",
        "css" => ".css",
        "java" => ".java",
        "cpp" | "c++" => ".cpp",
        "c" => ".c",
        "bash" | "shell" => ".sh",
        "powershell" => ".ps1",
        "sql" => ".sql",
        "json" => ".json",
        "rust" | "rs" => ".rs",
        "go" => ".go",
        _ => ".py",
    }
}

fn resolve_save_path(output_path: &str, lang: &str) -> PathBuf {
    let raw = output_path.trim();
    if raw.is_empty() {
        desktop_dir().join(format!("jarvis_code{}", ext_for_lang(lang)))
    } else {
        let p = PathBuf::from(raw);
        if p.is_absolute() {
            p
        } else {
            desktop_dir().join(p)
        }
    }
}

fn preview(code: &str) -> String {
    let lines: Vec<&str> = code.lines().collect();
    let head = lines.iter().take(10).copied().collect::<Vec<_>>().join("\n");
    if lines.len() > 10 {
        format!("{head}\n... ({} more lines)", lines.len() - 10)
    } else {
        head
    }
}

fn has_error(output: &str) -> bool {
    let lo = output.to_lowercase();
    [
        "error",
        "exception",
        "traceback",
        "syntaxerror",
        "nameerror",
        "typeerror",
        "stderr",
        "failed",
        "crash",
    ]
    .iter()
    .any(|k| lo.contains(k))
}

async fn run_file(path: &Path, args: &[String]) -> String {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let (prog, prefix_args): (String, Vec<&str>) = match ext.as_str() {
        "py" => match find_python() {
            Some(py) => (py, vec![]),
            None => return "Python is not installed on this PC, so I can't run that script.".into(),
        },
        "js" => ("node".into(), vec![]),
        "ts" => ("ts-node".into(), vec![]),
        "sh" => ("bash".into(), vec![]),
        "ps1" => ("powershell".into(), vec!["-ExecutionPolicy", "Bypass", "-File"]),
        "rb" => ("ruby".into(), vec![]),
        "php" => ("php".into(), vec![]),
        _ => return format!("No interpreter for .{ext}."),
    };
    let mut cmd = tokio::process::Command::new(&prog);
    configure_hidden_tokio(&mut cmd);
    cmd.kill_on_drop(true);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    for a in prefix_args {
        cmd.arg(a);
    }
    cmd.arg(path);
    for a in args {
        cmd.arg(a);
    }
    match tokio::time::timeout(Duration::from_secs(20), cmd.output()).await {
        Ok(Ok(o)) => {
            let so = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let se = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let mut parts = Vec::new();
            if !so.is_empty() {
                parts.push(format!("Output:\n{so}"));
            }
            if !se.is_empty() {
                parts.push(format!("Stderr:\n{se}"));
            }
            if parts.is_empty() {
                "Executed with no output.".to_string()
            } else {
                parts.join("\n\n")
            }
        }
        Ok(Err(_)) => format!("Interpreter not found: {prog}."),
        Err(_) => format!("Execution timed out after 20s ({}).", path.display()),
    }
}

pub async fn run(params: &Value, ui: &UiBridge, speak: Arc<dyn Fn(String) + Send + Sync>) -> String {
    let _ = speak; // Gemini Live already speaks the tool response.
    let mut action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .trim()
        .to_lowercase();
    let desc = params
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let instruction = params
        .get("instruction")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let lang = params
        .get("language")
        .and_then(|v| v.as_str())
        .unwrap_or("python")
        .trim()
        .to_string();
    let output_path = params
        .get("output_path")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let file_path = params
        .get("file_path")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let inline_code = params
        .get("code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let cli_args: Vec<String> = params
        .get("args")
        .map(|v| {
            if let Some(a) = v.as_array() {
                a.iter().filter_map(|x| x.as_str().map(String::from)).collect()
            } else if let Some(s) = v.as_str() {
                s.split_whitespace().map(String::from).collect()
            } else {
                vec![]
            }
        })
        .unwrap_or_default();

    if action == "auto" {
        if !file_path.is_empty() && Path::new(&file_path).exists() {
            action = if !desc.is_empty() || !instruction.is_empty() {
                "edit".into()
            } else {
                "explain".into()
            };
        } else if !inline_code.is_empty() {
            action = "explain".into();
        } else {
            action = "write".into();
        }
    }

    ui.write_log(&format!("[Code] action={action} lang={lang}"));

    match action.as_str() {
        "write" => {
            if desc.is_empty() {
                return "Please describe what code to write.".to_string();
            }
            let prompt = format!(
                "Write clean, complete, runnable {lang} code for: {desc}\nOutput ONLY raw code, no explanation."
            );
            let raw = match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                Ok(t) => gemini_rest::strip_code_fences(&t),
                Err(e) => return format!("Code generation failed: {e}"),
            };
            let dest = resolve_save_path(output_path, &lang);
            let _ = fs::write(&dest, &raw);
            format!(
                "Code written. Saved to: {}\n\nPreview:\n{}",
                dest.display(),
                preview(&raw)
            )
        }
        "edit" => {
            let instr = if !desc.is_empty() { &desc } else { &instruction };
            if file_path.is_empty() || instr.is_empty() {
                return "Need file_path and edit instruction.".to_string();
            }
            let orig = match fs::read_to_string(&file_path) {
                Ok(s) => s,
                Err(e) => return format!("Could not read {file_path}: {e}"),
            };
            let prompt = format!(
                "Edit this code according to: {instr}\nReturn ONLY the complete updated code.\n\n{orig}"
            );
            let updated = match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                Ok(t) => gemini_rest::strip_code_fences(&t),
                Err(e) => return format!("Code edit failed: {e}"),
            };
            let _ = fs::write(&file_path, &updated);
            format!(
                "File edited. Saved to: {file_path}\n\nPreview:\n{}",
                preview(&updated)
            )
        }
        "explain" => {
            let code = if !inline_code.is_empty() {
                inline_code
            } else if !file_path.is_empty() {
                fs::read_to_string(&file_path).unwrap_or_default()
            } else {
                return "Please provide code or a file_path to explain.".to_string();
            };
            let cut: String = code.chars().take(4000).collect();
            let prompt = format!(
                "Explain what this code does concisely in 3-6 sentences:\n\n{cut}"
            );
            gemini_rest::generate_text(MODEL_FLASH, &prompt, None)
                .await
                .unwrap_or_else(|e| format!("Explain failed: {e}"))
        }
        "run" => {
            if file_path.is_empty() || !Path::new(&file_path).is_file() {
                return format!("File not found: {file_path}");
            }
            run_file(Path::new(&file_path), &cli_args).await
        }
        "build" => {
            if desc.is_empty() {
                return "Please describe what to build.".to_string();
            }
            let prompt = format!(
                "Write clean, complete, runnable {lang} code for: {desc}\nOutput ONLY raw code."
            );
            let mut code = match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                Ok(t) => gemini_rest::strip_code_fences(&t),
                Err(e) => return format!("Code generation failed: {e}"),
            };
            let dest = resolve_save_path(output_path, &lang);
            let _ = fs::write(&dest, &code);
            let mut last_out = String::new();
            for attempt in 1..=3 {
                last_out = run_file(&dest, &cli_args).await;
                if !has_error(&last_out) {
                    return format!(
                        "Build complete, sir. The code is working after {attempt} attempt{}. Saved to {}.\n\nOutput:\n{last_out}",
                        if attempt > 1 { "s" } else { "" },
                        dest.display()
                    );
                }
                let err_slice: String = last_out.chars().take(2000).collect();
                let fix_prompt = format!(
                    "Fix the error in this {lang} code and return ONLY complete fixed code:\n\nError:\n{err_slice}\n\nCode:\n{code}"
                );
                if let Ok(fixed) = gemini_rest::generate_text(MODEL_FLASH, &fix_prompt, None).await {
                    code = gemini_rest::strip_code_fences(&fixed);
                    let _ = fs::write(&dest, &code);
                }
            }
            let short_err: String = last_out.chars().take(200).collect();
            format!(
                "I was unable to build a working version after 3 attempts, sir. The last error was: {short_err}\n\nLast code saved to: {}",
                dest.display()
            )
        }
        "optimize" => {
            let code = if !inline_code.is_empty() {
                inline_code
            } else if !file_path.is_empty() {
                fs::read_to_string(&file_path).unwrap_or_default()
            } else {
                return "Please provide code or a file_path to optimize.".to_string();
            };
            let orig_lines = code.lines().count() as isize;
            let cut: String = code.chars().take(6000).collect();
            let prompt = format!("Optimize this {lang} code for clarity and speed. Output ONLY raw code:\n\n{cut}");
            let opt = match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                Ok(t) => gemini_rest::strip_code_fences(&t),
                Err(e) => return format!("Optimize failed: {e}"),
            };
            let dest = if !file_path.is_empty() {
                PathBuf::from(&file_path)
            } else {
                resolve_save_path(output_path, &lang)
            };
            let _ = fs::write(&dest, &opt);
            let new_lines = opt.lines().count() as isize;
            let diff = new_lines - orig_lines;
            format!(
                "Code optimized. Saved to: {}\nLines: {orig_lines} → {new_lines} ({diff:+})\n\nPreview:\n{}",
                dest.display(),
                preview(&opt)
            )
        }
        "screen_debug" => {
            let png = match tokio::task::spawn_blocking(capture_screen_png_with_size).await {
                Ok(Ok((b, _, _))) => b,
                _ => return "Could not capture screenshot for debugging.".to_string(),
            };
            let ts = Local::now().timestamp();
            let tmp = desktop_dir().join(format!("jarvis_debug_{ts}.png"));
            let _ = fs::write(&tmp, &png);
            let mut q = if !desc.is_empty() {
                desc
            } else {
                "What error or problem do you see on the screen? How can it be fixed?".into()
            };
            let file_content = if !file_path.is_empty() {
                fs::read_to_string(&file_path).ok()
            } else {
                None
            };
            if let Some(ref fc) = file_content {
                let cut: String = fc.chars().take(4000).collect();
                q.push_str(&format!("\n\nRelated file:\n{cut}"));
            }
            let reply = gemini_rest::generate_multimodal(MODEL_FLASH, &q, "image/png", &png).await;
            let _ = fs::remove_file(&tmp);
            match reply {
                Ok(r) => r,
                Err(e) => format!("Screen debug failed: {e}"),
            }
        }
        _ => format!("Unknown action: '{action}'. Use write, edit, explain, run, build, optimize, or screen_debug."),
    }
}
