use crate::scanner::{self, human_size, Hit};
use ratatui::{
    crossterm::event::{self, Event, KeyCode, KeyEventKind},
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    DefaultTerminal, Frame,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

const SPINNER: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

struct Item {
    hit: Hit,
    marked: bool,
}

enum Mode {
    Browse,
    Confirm,
}

struct App {
    root: PathBuf,
    min_bytes: u64,
    rx: Receiver<Hit>,
    scanning: bool,
    items: Vec<Item>,
    state: ListState,
    freed: u64,
    tick: usize,
    mode: Mode,
    pending: Vec<usize>,
    status: Option<String>,
}

/// Запускает интерактивный TUI. Сканирование идёт в фоновом потоке, находки
/// поступают в список вживую.
pub fn run(root: &Path, min_bytes: u64) -> std::io::Result<()> {
    let (tx, rx) = mpsc::channel::<Hit>();
    let scan_root = root.to_path_buf();
    thread::spawn(move || {
        scanner::scan_stream(&scan_root, &mut |h| {
            let _ = tx.send(h);
        });
        // tx дропается здесь → канал закрывается → TUI узнаёт, что скан завершён
    });

    let mut terminal = ratatui::init();
    let mut app = App {
        root: root.to_path_buf(),
        min_bytes,
        rx,
        scanning: true,
        items: Vec::new(),
        state: ListState::default(),
        freed: 0,
        tick: 0,
        mode: Mode::Browse,
        pending: Vec::new(),
        status: None,
    };
    let res = app.event_loop(&mut terminal);
    ratatui::restore();
    res
}

impl App {
    fn event_loop(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        loop {
            self.drain();
            terminal.draw(|f| self.draw(f))?;

            if event::poll(Duration::from_millis(120))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press && self.on_key(key.code) {
                        break;
                    }
                }
            }
            self.tick = self.tick.wrapping_add(1);
        }
        Ok(())
    }

    /// Забирает новые находки из канала и держит список отсортированным по размеру.
    fn drain(&mut self) {
        let mut added = false;
        loop {
            match self.rx.try_recv() {
                Ok(h) => {
                    if h.size >= self.min_bytes {
                        self.items.push(Item { hit: h, marked: false });
                        added = true;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.scanning = false;
                    break;
                }
            }
        }
        if added {
            self.items.sort_by(|a, b| b.hit.size.cmp(&a.hit.size));
            if self.state.selected().is_none() {
                self.state.select(Some(0));
            }
        }
    }

    /// Возвращает true, если пора выходить.
    fn on_key(&mut self, code: KeyCode) -> bool {
        match self.mode {
            Mode::Confirm => {
                match code {
                    KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Char('д') => {
                        self.do_delete();
                        self.mode = Mode::Browse;
                    }
                    _ => {
                        self.pending.clear();
                        self.mode = Mode::Browse;
                    }
                }
                false
            }
            Mode::Browse => match code {
                KeyCode::Char('q') | KeyCode::Esc => true,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.move_cursor(1);
                    false
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.move_cursor(-1);
                    false
                }
                KeyCode::Char(' ') => {
                    if let Some(i) = self.state.selected() {
                        if let Some(it) = self.items.get_mut(i) {
                            it.marked = !it.marked;
                        }
                    }
                    false
                }
                KeyCode::Char('a') => {
                    let all_marked = !self.items.is_empty() && self.items.iter().all(|i| i.marked);
                    for it in &mut self.items {
                        it.marked = !all_marked;
                    }
                    false
                }
                KeyCode::Char('d') | KeyCode::Enter => {
                    self.prepare_delete();
                    false
                }
                _ => false,
            },
        }
    }

    fn move_cursor(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let cur = self.state.selected().unwrap_or(0) as isize;
        let last = (self.items.len() - 1) as isize;
        let next = (cur + delta).clamp(0, last);
        self.state.select(Some(next as usize));
    }

    fn prepare_delete(&mut self) {
        let mut targets: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.marked)
            .map(|(i, _)| i)
            .collect();
        if targets.is_empty() {
            if let Some(i) = self.state.selected() {
                targets.push(i);
            }
        }
        if targets.is_empty() {
            return;
        }
        self.pending = targets;
        self.mode = Mode::Confirm;
    }

    fn do_delete(&mut self) {
        let mut deleted: Vec<PathBuf> = Vec::new();
        let mut errors = 0;
        let mut last_error: Option<String> = None;
        for &i in &self.pending {
            let it = &self.items[i];
            match std::fs::remove_dir_all(&it.hit.path) {
                Ok(_) => {
                    self.freed += it.hit.size;
                    deleted.push(it.hit.path.clone());
                }
                Err(e) => {
                    errors += 1;
                    last_error = Some(e.to_string());
                }
            }
        }
        self.items.retain(|it| !deleted.contains(&it.hit.path));
        // курсор в пределах списка
        if self.items.is_empty() {
            self.state.select(None);
        } else if let Some(sel) = self.state.selected() {
            self.state.select(Some(sel.min(self.items.len() - 1)));
        }
        self.status = Some(if errors == 0 {
            format!("Удалено: {}, освобождено {}", deleted.len(), human_size(self.freed))
        } else {
            format!(
                "Удалено: {}, ошибок: {} — {}",
                deleted.len(),
                errors,
                last_error.unwrap_or_default()
            )
        });
        self.pending.clear();
    }

    fn draw(&mut self, f: &mut Frame) {
        let chunks = Layout::vertical([
            Constraint::Length(1), // заголовок
            Constraint::Min(0),    // список
            Constraint::Length(3), // подвал
        ])
        .split(f.area());

        self.draw_header(f, chunks[0]);
        self.draw_list(f, chunks[1]);
        self.draw_footer(f, chunks[2]);

        if let Mode::Confirm = self.mode {
            self.draw_confirm(f, f.area());
        }
    }

    fn draw_header(&self, f: &mut Frame, area: Rect) {
        let indicator = if self.scanning {
            format!("{} сканирую", SPINNER[self.tick % SPINNER.len()])
        } else {
            "✓ готово".to_string()
        };
        let line = Line::from(vec![
            Span::styled(" projclean ", Style::default().fg(Color::Black).bg(Color::Cyan)),
            Span::raw(format!("  {}  ", self.root.display())),
            Span::styled(indicator, Style::default().fg(Color::Yellow)),
        ]);
        f.render_widget(Paragraph::new(line), area);
    }

    fn draw_list(&mut self, f: &mut Frame, area: Rect) {
        if self.items.is_empty() {
            let msg = if self.scanning {
                "Ищу мусорные папки..."
            } else {
                "Мусорных папок не найдено. Чисто! ✨"
            };
            let p = Paragraph::new(msg)
                .alignment(Alignment::Center)
                .block(Block::default().borders(Borders::ALL));
            f.render_widget(p, area);
            return;
        }

        let items: Vec<ListItem> = self
            .items
            .iter()
            .map(|it| {
                let mark = if it.marked { "[x]" } else { "[ ]" };
                let rel = it.hit.path.strip_prefix(&self.root).unwrap_or(&it.hit.path);
                let text = format!(
                    "{} {:>10}  {:<10}  {}",
                    mark,
                    human_size(it.hit.size),
                    it.hit.category,
                    rel.display()
                );
                let style = if it.marked {
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(text).style(style)
            })
            .collect();

        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(" Найдено "))
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
            .highlight_symbol("▶ ");

        f.render_stateful_widget(list, area, &mut self.state);
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let total: u64 = self.items.iter().map(|i| i.hit.size).sum();
        let marked_count = self.items.iter().filter(|i| i.marked).count();
        let marked_size: u64 = self.items.iter().filter(|i| i.marked).map(|i| i.hit.size).sum();

        let stats = format!(
            "Папок: {}   Всего: {}   Отмечено: {} ({})   Освобождено: {}",
            self.items.len(),
            human_size(total),
            marked_count,
            human_size(marked_size),
            human_size(self.freed),
        );
        let help = "↑↓/jk выбор · Space отметить · a всё · d удалить · q выход";

        let lines = vec![
            Line::from(Span::styled(stats, Style::default().fg(Color::Green))),
            Line::from(Span::styled(
                self.status.clone().unwrap_or_else(|| help.to_string()),
                Style::default().fg(Color::DarkGray),
            )),
        ];
        f.render_widget(
            Paragraph::new(lines).block(Block::default().borders(Borders::TOP)),
            area,
        );
    }

    fn draw_confirm(&self, f: &mut Frame, area: Rect) {
        let count = self.pending.len();
        let size: u64 = self.pending.iter().filter_map(|&i| self.items.get(i)).map(|i| i.hit.size).sum();
        let popup = centered_rect(50, 7, area);

        let text = vec![
            Line::from(""),
            Line::from(format!("Удалить {} папок ({}) безвозвратно?", count, human_size(size))),
            Line::from(""),
            Line::from(Span::styled(
                "  y — да      n / Esc — отмена",
                Style::default().fg(Color::Yellow),
            )),
        ];

        f.render_widget(Clear, popup);
        f.render_widget(
            Paragraph::new(text)
                .alignment(Alignment::Center)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" Подтверждение ")
                        .border_style(Style::default().fg(Color::Red)),
                ),
            popup,
        );
    }
}

/// Прямоугольник заданного размера по центру `area`.
fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}
