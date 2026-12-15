//! 1:1 port of `actions/dev_agent.py` (multi-file project planner, dependency-ordered writer,
//! pip dependency installer, VS Code launcher, 5-attempt run & error-fixing loop).

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use crate::core::gemini_rest::{self, MODEL_FLASH};
use crate::core::paths::{configure_hidden, configure_hidden_tokio, desktop_dir, find_python};
use crate::ui::UiBridge;

const MAX_FIX_ATTEMPTS: usize = 5;

fn is_safe_relative(rel: &str) -> bool {
    let p = Path::new(rel);
    !rel.is_empty()
        && !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn sanitize_project_name(raw: &str) -> String {
    let re = Regex::new(r"[^\w\-]+").unwrap();
    let s = re.replace_all(raw.trim(), "_").trim_matches('_').to_string();
    if s.is_empty() {
        "jarvis_project".to_string()
    } else {
        s
    }
}

fn has_error(out: &str) -> bool {
    let lo = out.to_lowercase();
    if lo.trim().is_empty() || lo.contains("timed out") {
        return false;
    }
    [
        "traceback",
        "exception",
        "error:",
        "syntaxerror",
        "nameerror",
        "typeerror",
        "attributeerror",
        "valueerror",
        "keyerror",
        "indexerror",
        "zerodivisionerror",
        "filenotfounderror",
        "modulenotfounderror",
        "no module named",
        "importerror",
    ]
    .iter()
    .any(|k| lo.contains(k))
}

async fn run_project(project_dir: &PathBuf, run_cmd: &str) -> String {
    let mut parts: Vec<String> = run_cmd.split_whitespace().map(String::from).collect();
    if parts.is_empty() {
        return "No run command.".to_string();
    }
    if parts[0] == "python" || parts[0] == "python3" {
        if let Some(py) = find_python() {
            parts[0] = py;
        }
    }
    let mut cmd = tokio::process::Command::new(&parts[0]);
    configure_hidden_tokio(&mut cmd);
    cmd.kill_on_drop(true);
    cmd.current_dir(project_dir);
    for a in &parts[1..] {
        cmd.arg(a);
    }
    match tokio::time::timeout(Duration::from_secs(25), cmd.output()).await {
        Ok(Ok(o)) => {
            let so = String::from_utf8_lossy(&o.stdout);
            let se = String::from_utf8_lossy(&o.stderr);
            format!("{so}\n{se}").trim().to_string()
        }
        Ok(Err(e)) => format!("Execution error: {e}"),
        Err(_) => "Execution timed out after 25s.".to_string(),
    }
}

pub async fn run(params: &Value, ui: &UiBridge, speak: Arc<dyn Fn(String) + Send + Sync>) -> String {
    let _ = speak; // Gemini Live already speaks the tool response.
    let desc = params
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if desc.is_empty() {
        return "Please describe the project you want me to build, sir.".to_string();
    }
    let lang = params
        .get("language")
        .and_then(|v| v.as_str())
        .unwrap_or("python")
        .trim()
        .to_string();
    let req_name = params
        .get("project_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    ui.write_log(&format!("[DevAgent] Planning {lang} project..."));

    let plan_prompt = format!(
        "Plan a complete {lang} software project for: {desc}\n\
         Return ONLY strict JSON matching:\n\
         {{\"project_name\": \"snake_case_name\", \"entry_point\": \"main.py\", \
         \"run_command\": \"python main.py\", \"dependencies\": [], \
         \"files\": [{{\"path\": \"main.py\", \"description\": \"...\", \"imports\": []}}]}}"
    );
    let plan_raw = match gemini_rest::generate_text(MODEL_FLASH, &plan_prompt, None).await {
        Ok(t) => gemini_rest::strip_code_fences(&t),
        Err(e) => return format!("Project planning failed: {e}"),
    };
    let plan: Value = match serde_json::from_str(&plan_raw) {
        Ok(v) => v,
        Err(e) => return format!("Failed to parse project plan JSON: {e}"),
    };

    let proj_name = sanitize_project_name(if !req_name.is_empty() {
        &req_name
    } else {
        plan.get("project_name")
            .and_then(|v| v.as_str())
            .unwrap_or("jarvis_project")
    });
    let entry_point = plan
        .get("entry_point")
        .and_then(|v| v.as_str())
        .unwrap_or("main.py")
        .to_string();
    let run_cmd = plan
        .get("run_command")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| format!("python {entry_point}"));

    let project_dir = desktop_dir().join("JarvisProjects").join(&proj_name);
    let _ = fs::create_dir_all(&project_dir);

    let mut files = plan
        .get("files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    files.sort_by_key(|f| {
        f.get("imports")
            .and_then(|i| i.as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    });

    let mut written: HashMap<String, String> = HashMap::new();
    for f in &files {
        let rel = f.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
        let fdesc = f.get("description").and_then(|v| v.as_str()).unwrap_or("");
        if !is_safe_relative(rel) {
            continue;
        }
        ui.write_log(&format!("[DevAgent] Writing {rel}..."));
        let mut ctx = String::new();
        if let Some(imps) = f.get("imports").and_then(|v| v.as_array()) {
            for imp in imps {
                if let Some(name) = imp.as_str() {
                    let cand = format!("{}.py", name.replace('.', "/"));
                    if let Some(prev) = written.get(&cand) {
                        let cut: String = prev.chars().take(2000).collect();
                        ctx.push_str(&format!("\n--- {cand} ---\n{cut}\n"));
                    }
                }
            }
        }
        let wprompt = format!(
            "Write complete {lang} file `{rel}` for project `{proj_name}` ({desc}).\n\
             File role: {fdesc}\n{ctx}\nOutput ONLY raw file code."
        );
        if let Ok(raw) = gemini_rest::generate_text(MODEL_FLASH, &wprompt, None).await {
            let code = gemini_rest::strip_code_fences(&raw);
            let full = project_dir.join(rel);
            if let Some(p) = full.parent() {
                let _ = fs::create_dir_all(p);
            }
            if fs::write(&full, &code).is_ok() {
                written.insert(rel.to_string(), code);
            }
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
    }

    if written.is_empty() {
        return "I could not write any project files, sir.".to_string();
    }

    // Install Python dependencies if listed
    if let Some(deps) = plan.get("dependencies").and_then(|v| v.as_array()) {
        let dep_list: Vec<String> = deps
            .iter()
            .filter_map(|d| d.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from))
            .collect();
        if !dep_list.is_empty() {
            if let Some(py) = find_python() {
                ui.write_log(&format!("[DevAgent] Installing deps: {}", dep_list.join(", ")));
                let mut cmd = tokio::process::Command::new(py);
                configure_hidden_tokio(&mut cmd);
                cmd.kill_on_drop(true);
                cmd.current_dir(&project_dir)
                    .args(["-m", "pip", "install"])
                    .args(&dep_list);
                let _ = tokio::time::timeout(Duration::from_secs(90), cmd.output()).await;
            }
        }
    }

    // Best-effort open VS Code
    {
        let mut cmd = Command::new("cmd");
        configure_hidden(&mut cmd);
        let _ = cmd
            .args(["/C", "code", project_dir.to_str().unwrap_or("")])
            .spawn();
    }

    let mut last_output = String::new();
    let mut auto_installs = 0usize;
    for attempt in 1..=MAX_FIX_ATTEMPTS {
        ui.write_log(&format!("[DevAgent] Run attempt {attempt}/{MAX_FIX_ATTEMPTS}..."));
        last_output = run_project(&project_dir, &run_cmd).await;
        if !has_error(&last_output) {
            return format!(
                "Project '{proj_name}' is working, sir. Built in {attempt} attempt{}. Saved to: {}\n\nOutput:\n{last_output}",
                if attempt > 1 { "s" } else { "" },
                project_dir.display()
            );
        }

        // Auto-install missing Python module up to 3 times
        let re_mod = Regex::new(r#"No module named ['"]([a-zA-Z0-9_\-\.]+)['"]"#).unwrap();
        if auto_installs < 3 {
            if let Some(cap) = re_mod.captures(&last_output) {
                if let Some(py) = find_python() {
                    let pkg = cap[1].split('.').next().unwrap_or(&cap[1]).replace('_', "-");
                    ui.write_log(&format!("[DevAgent] Installing missing module: {pkg}"));
                    let mut cmd = tokio::process::Command::new(py);
                    configure_hidden_tokio(&mut cmd);
                    cmd.kill_on_drop(true);
                    cmd.args(["-m", "pip", "install", &pkg]);
                    if tokio::time::timeout(Duration::from_secs(90), cmd.output())
                        .await
                        .ok()
                        .and_then(|r| r.ok())
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                    {
                        auto_installs += 1;
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                }
            }
        }

        // Fix entry point with Gemini
        let target_rel = entry_point.clone();
        if !is_safe_relative(&target_rel) {
            break;
        }
        let cur_code = written.get(&target_rel).cloned().unwrap_or_default();
        let err_cut: String = last_output.chars().take(2500).collect();
        let fix_prompt = format!(
            "Fix `{target_rel}` in project `{proj_name}` based on this error. Output ONLY complete fixed file code.\n\nError:\n{err_cut}\n\nCode:\n{cur_code}"
        );
        if let Ok(raw) = gemini_rest::generate_text(MODEL_FLASH, &fix_prompt, None).await {
            let fixed = gemini_rest::strip_code_fences(&raw);
            let _ = fs::write(project_dir.join(&target_rel), &fixed);
            written.insert(target_rel, fixed);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    let short: String = last_output.chars().take(600).collect();
    format!(
        "I couldn't fully fix '{proj_name}' after {MAX_FIX_ATTEMPTS} attempts, sir. Project is saved at {} — open it in VSCode and check manually.\n\nLast error:\n{short}",
        project_dir.display()
    )
}
