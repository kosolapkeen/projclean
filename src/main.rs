mod scanner;
mod tui;

use clap::Parser;
use scanner::{human_size, scan, Hit};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// CLI-утилита для поиска и очистки мусорных папок проектов.
#[derive(Parser)]
#[command(name = "projclean", version, about)]
struct Cli {
    /// Путь для сканирования (по умолчанию — текущая папка).
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Текстовый режим без интерактивного интерфейса.
    #[arg(long)]
    plain: bool,

    /// Удалить найденные папки (только в режиме --plain).
    #[arg(long)]
    delete: bool,

    /// Не спрашивать подтверждение при удалении (только с --plain --delete).
    #[arg(short = 'y', long)]
    yes: bool,

    /// Показывать только папки не меньше N мегабайт.
    #[arg(long, value_name = "MB", default_value_t = 0)]
    min_size: u64,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    if !cli.path.is_dir() {
        eprintln!("Ошибка: «{}» — не папка или не существует.", cli.path.display());
        return ExitCode::FAILURE;
    }

    let min_bytes = cli.min_size * 1024 * 1024;

    if !cli.plain {
        return match tui::run(&cli.path, min_bytes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Ошибка интерфейса: {}", e);
                ExitCode::FAILURE
            }
        };
    }

    println!("Сканирую {} ...", cli.path.display());
    let mut hits = scan(&cli.path);

    // фильтр по минимальному размеру
    hits.retain(|h| h.size >= min_bytes);

    // сортировка по размеру (по убыванию)
    hits.sort_by(|a, b| b.size.cmp(&a.size));

    if hits.is_empty() {
        println!("Мусорных папок не найдено. Чисто! ✨");
        return ExitCode::SUCCESS;
    }

    print_table(&hits, &cli.path);

    if cli.delete {
        return run_delete(&hits, cli.yes);
    }

    println!(
        "\nЭто предпросмотр (dry-run). Чтобы удалить — добавьте флаг --delete"
    );
    ExitCode::SUCCESS
}

fn print_table(hits: &[Hit], root: &std::path::Path) {
    let total: u64 = hits.iter().map(|h| h.size).sum();

    println!();
    println!("{:>10}  {:<10}  {}", "РАЗМЕР", "ТИП", "ПУТЬ");
    println!("{}", "-".repeat(60));
    for h in hits {
        let shown = h.path.strip_prefix(root).unwrap_or(&h.path);
        println!(
            "{:>10}  {:<10}  {}",
            human_size(h.size),
            h.category,
            shown.display()
        );
    }
    println!("{}", "-".repeat(60));
    println!(
        "Найдено: {} папок, суммарно {}",
        hits.len(),
        human_size(total)
    );
}

fn run_delete(hits: &[Hit], skip_confirm: bool) -> ExitCode {
    if !skip_confirm {
        print!("\nУдалить {} папок безвозвратно? [y/N]: ", hits.len());
        io::stdout().flush().ok();
        let mut answer = String::new();
        if io::stdin().read_line(&mut answer).is_err() {
            eprintln!("Не удалось прочитать ответ. Отмена.");
            return ExitCode::FAILURE;
        }
        let answer = answer.trim().to_lowercase();
        if answer != "y" && answer != "yes" && answer != "д" {
            println!("Отменено. Ничего не удалено.");
            return ExitCode::SUCCESS;
        }
    }

    let mut freed = 0u64;
    let mut errors = 0;
    for h in hits {
        match std::fs::remove_dir_all(&h.path) {
            Ok(_) => {
                freed += h.size;
                println!("Удалено: {}", h.path.display());
            }
            Err(e) => {
                errors += 1;
                eprintln!("Ошибка удаления {}: {}", h.path.display(), e);
            }
        }
    }

    println!("\nОсвобождено: {}", human_size(freed));
    if errors > 0 {
        eprintln!("Не удалось удалить {} папок.", errors);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
