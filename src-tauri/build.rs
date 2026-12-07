use std::fs;
use std::path::Path;

fn sanitize_tauri_gradle_script() {
    let script_path = Path::new("gen/android/app/tauri.build.gradle.kts");
    let Ok(contents) = fs::read_to_string(script_path) else {
        return;
    };
    if !contents.contains("val implementation by configurations") {
        return;
    }

    // Rewrite upstream tauri-build Kotlin DSL delegate syntax so Gradle 9.6+/10
    // emits zero `val name by container` / `val name by provider` deprecations.
    let mut sanitized = String::with_capacity(contents.len() + 64);
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed == "val implementation by configurations" {
            sanitized.push_str(
                "val implementationConfig = configurations.getByName(\"implementation\")\n",
            );
            continue;
        }
        if let Some(inner) = trimmed
            .strip_prefix("implementation(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            sanitized.push_str("  add(implementationConfig.name, ");
            sanitized.push_str(inner);
            sanitized.push_str(")\n");
            continue;
        }
        sanitized.push_str(line);
        sanitized.push('\n');
    }

    let _ = fs::write(script_path, sanitized);
}

fn main() {
    tauri_build::build();
    sanitize_tauri_gradle_script();
}
