use std::fs;
use std::path::{Path, PathBuf};

// Директории, в которые мы никогда не входим и не репортим как цели.
// Здесь живут системные данные, инструменты и AI-кэши — трогать нельзя.
const SKIP_DIRS: &[&str] = &[
    "AppData",       // Windows: кэши браузеров, Electron-приложений, Claude, Gemini...
    ".cargo",        // Rust toolchain и registry
    ".claude",       // Claude AI
    ".gemini",       // Gemini AI
    ".npm",          // npm глобальный кэш (не node_modules проекта)
    ".git",          // внутренности git-репозитория
    "scoop",         // Scoop package manager
    "site-packages", // pip — установленные Python-пакеты (есть __pycache__ внутри)
];

// (имя_папки, категория, маркеры_проекта)
// маркеры = файлы, которые должны быть РЯДОМ (в родительской директории).
// None — репортить всегда (имя достаточно уникально само по себе).
// Some(&[...]) — репортить только если хотя бы один маркер существует рядом.
const TARGETS: &[(&str, &str, Option<&[&str]>)] = &[
    // безопасные: имя само по себе однозначно указывает на артефакт
    ("node_modules",  "Node",      None),
    ("__pycache__",   "Python",    None),
    (".pytest_cache", "Python",    None),
    (".mypy_cache",   "Python",    None),
    (".ruff_cache",   "Python",    None),
    // требуют маркера: слишком общие имена или встречаются в системных местах
    (".venv",         "Python",    Some(&["pyproject.toml", "setup.py", "requirements.txt", "setup.cfg", "uv.lock"])),
    ("venv",          "Python",    Some(&["pyproject.toml", "setup.py", "requirements.txt", "setup.cfg", "uv.lock"])),
    ("target",        "Rust/Java", Some(&["Cargo.toml", "pom.xml", "build.gradle", "settings.gradle"])),
    (".next",         "Build",     Some(&["package.json", "next.config.js", "next.config.ts", "next.config.mjs"])),
    (".nuxt",         "Build",     Some(&["package.json", "nuxt.config.js", "nuxt.config.ts"])),
    (".turbo",        "Build",     Some(&["turbo.json", "package.json"])),
    (".parcel-cache", "Build",     Some(&["package.json"])),
    (".gradle",       "Build",     Some(&["build.gradle", "settings.gradle", "gradlew"])),
    ("dist",          "Build",     Some(&["package.json", "vite.config.ts", "vite.config.js", "vite.config.mjs", "webpack.config.js"])),
    ("build",         "Build",     Some(&["CMakeLists.txt", "Makefile", "package.json"])),
];

fn match_target(name: &str, parent: &Path) -> Option<&'static str> {
    for (target, category, markers) in TARGETS {
        if *target != name {
            continue;
        }
        match markers {
            None => return Some(category),
            Some(files) => {
                if files.iter().any(|f| parent.join(f).exists()) {
                    return Some(category);
                }
            }
        }
    }
    None
}

/// Найденная мусорная папка.
pub struct Hit {
    pub path: PathBuf,
    pub category: &'static str,
    pub size: u64,
}

/// Обходит дерево от `root` и возвращает список найденных мусорных папок.
pub fn scan(root: &Path) -> Vec<Hit> {
    let mut hits = Vec::new();
    scan_stream(root, &mut |h| hits.push(h));
    hits
}

/// Потоковый вариант: вызывает `emit` для каждой найденной папки сразу по ходу
/// обхода (используется TUI для живого отображения).
pub fn scan_stream(root: &Path, emit: &mut dyn FnMut(Hit)) {
    walk(root, emit);
}

fn walk(dir: &Path, emit: &mut dyn FnMut(Hit)) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        // symlink_metadata: не ходим по символьным ссылкам (циклы / двойной счёт)
        let meta = match path.symlink_metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_dir() {
            continue;
        }

        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n,
            None => continue,
        };

        // системные/инструментальные директории — не входим совсем
        if SKIP_DIRS.contains(&name) {
            continue;
        }

        if let Some(category) = match_target(name, dir) {
            let size = dir_size(&path);
            emit(Hit { path, category, size });
            // внутрь цели не спускаемся
        } else {
            walk(&path, emit);
        }
    }
}

/// Рекурсивно суммирует размер всех файлов внутри `dir`.
fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return 0,
    };
    for entry in entries.flatten() {
        let meta = match entry.path().symlink_metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            total += dir_size(&entry.path());
        } else {
            total += meta.len();
        }
    }
    total
}

/// Человекочитаемый размер.
pub fn human_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{:.1} {}", size, UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::Write;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path).unwrap();
    }
    fn write_file(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = File::create(path).unwrap();
        f.write_all(&vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn finds_targets_and_skips_nested() {
        let tmp = std::env::temp_dir().join(format!("projclean_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        // node_modules (1000) + вложенный — не должен считаться отдельно
        write_file(&tmp.join("proj/node_modules/pkg/index.js"), 1000);
        write_file(&tmp.join("proj/node_modules/pkg/node_modules/dep/x.js"), 500);
        write_file(&tmp.join("proj/src/main.js"), 42);
        write_file(&tmp.join("proj/__pycache__/mod.pyc"), 200);

        let hits = scan(&tmp);
        assert_eq!(hits.len(), 2, "ожидалось 2 цели, найдено {}", hits.len());

        let nm = hits.iter().find(|h| h.path.ends_with("node_modules")).unwrap();
        assert_eq!(nm.category, "Node");
        assert_eq!(nm.size, 1500);

        let pc = hits.iter().find(|h| h.path.ends_with("__pycache__")).unwrap();
        assert_eq!(pc.size, 200);

        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn target_requires_cargo_toml() {
        let tmp = std::env::temp_dir().join(format!("projclean_marker_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        // target без Cargo.toml — не должна попасть
        write_file(&tmp.join("notrust/target/debug/bin"), 1000);
        // target с Cargo.toml — должна попасть
        write_file(&tmp.join("rustapp/target/debug/bin"), 2000);
        touch(&tmp.join("rustapp/Cargo.toml"));

        let hits = scan(&tmp);
        assert_eq!(hits.len(), 1, "ожидалась 1 цель, найдено {}", hits.len());
        assert!(hits[0].path.to_str().unwrap().contains("rustapp"));

        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn skips_system_dirs() {
        let tmp = std::env::temp_dir().join(format!("projclean_skip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        // node_modules внутри AppData — не должна попасть
        write_file(&tmp.join("AppData/Roaming/app/node_modules/x/y"), 5000);
        // node_modules в обычном проекте — должна попасть
        write_file(&tmp.join("projects/web/node_modules/pkg/z"), 3000);

        let hits = scan(&tmp);
        assert_eq!(hits.len(), 1, "ожидалась 1 цель, найдено {}", hits.len());
        assert!(hits[0].path.to_str().unwrap().contains("projects"));

        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn human_size_formats() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(1048576), "1.0 MB");
    }
}
