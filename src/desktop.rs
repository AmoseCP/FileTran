use std::{
    collections::HashMap,
    net::Ipv4Addr,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender as ChannelSender},
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, Context, FontId, Frame, Layout, Margin, Rect,
    RichText, Sense, Stroke, TextEdit, Ui, Vec2, pos2, vec2,
};
use qrcode::{QrCode, types::Color};
use tokio::runtime::Handle;
use uuid::Uuid;

use crate::transfer::{self, Error, Payload, Sender, Shared};

const PAPER: Color32 = Color32::from_rgb(243, 247, 245);
const INK: Color32 = Color32::from_rgb(22, 47, 42);
const MUTED: Color32 = Color32::from_rgb(78, 101, 95);
const WHITE: Color32 = Color32::WHITE;
const LINE: Color32 = Color32::from_rgb(222, 233, 228);
const TEAL: Color32 = Color32::from_rgb(0, 104, 87);
const LIGHT_TEAL: Color32 = Color32::from_rgb(222, 244, 235);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Chinese,
    English,
}

impl Language {
    fn text<'a>(self, chinese: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::Chinese => chinese,
            Self::English => english,
        }
    }

    fn error(self, error: Error) -> &'static str {
        match error {
            Error::Expired => self.text(
                "二维码已过期，请刷新。",
                "The code expired. Refresh it to continue.",
            ),
            Error::Disconnected => self.text("设备已断开。", "The device was disconnected."),
            Error::Invalid => self.text(
                "内容为空或文件名无效。",
                "Enter some text or choose a file with a valid name.",
            ),
            Error::TooLarge => self.text(
                "超出大小限制。文本最多 32 KB，单个文件最多 512 MB。",
                "Text is limited to 32 KB and files to 512 MB each.",
            ),
            Error::Full => self.text(
                "传输空间已满。可断开不用的设备以释放空间。",
                "Transfer storage is full. Disconnect unused devices to free space.",
            ),
            Error::Busy => self.text(
                "正在同时传输多个文件，请稍后重试。",
                "Several files are transferring. Try again in a moment.",
            ),
            Error::Missing => self.text("找不到文件。", "The file could not be found."),
            Error::Io => self.text(
                "文件读写失败，请重试。",
                "Could not read or write the file. Try again.",
            ),
        }
    }
}

struct Pairing {
    url: String,
    qr: QrCode,
    deadline: Instant,
}

#[derive(Clone, Copy)]
enum Notice {
    Copied,
    Saved,
    Error(Error),
}

struct FileJob {
    result: transfer::Result<()>,
    count_as_upload: bool,
}

pub struct Desktop {
    shared: Shared,
    runtime: Handle,
    language: Language,
    addresses: Vec<Ipv4Addr>,
    address: Option<Ipv4Addr>,
    pairing: Option<Pairing>,
    link_copied: bool,
    selected: Option<Uuid>,
    drafts: HashMap<Uuid, String>,
    notice: Option<Notice>,
    jobs: ChannelSender<FileJob>,
    completed: Receiver<FileJob>,
    uploading: usize,
}

impl Desktop {
    pub fn new(context: &eframe::CreationContext<'_>, shared: Shared, runtime: Handle) -> Self {
        set_style(&context.egui_ctx);
        let (jobs, completed) = mpsc::channel();
        let mut app = Self {
            shared,
            runtime,
            language: Language::Chinese,
            addresses: Vec::new(),
            address: None,
            pairing: None,
            link_copied: false,
            selected: None,
            drafts: HashMap::new(),
            notice: None,
            jobs,
            completed,
            uploading: 0,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.addresses = transfer::addresses();
        if self.address.is_none_or(|ip| !self.addresses.contains(&ip)) {
            self.address = self.addresses.first().copied();
        }
        self.link_copied = false;
        let (token, deadline) = self.shared.refresh();
        self.pairing = self.address.and_then(|ip| {
            let url = format!("http://{ip}:{}/#{token}", self.shared.port);
            let qr = QrCode::new(url.as_bytes()).ok()?;
            Some(Pairing { url, qr, deadline })
        });
    }

    fn header(&mut self, ui: &mut Ui) {
        let lang = self.language;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(43.0, 43.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 13.0, TEAL);
            let center = rect.center();
            for (offset, direction) in [(-5.0, 1.0), (5.0, -1.0)] {
                let x = center.x + 9.0 * direction;
                let y = center.y + offset;
                let stroke = Stroke::new(2.1_f32, WHITE);
                painter.line_segment([pos2(center.x - 9.0, y), pos2(center.x + 9.0, y)], stroke);
                painter.line_segment([pos2(x - 4.0 * direction, y - 4.0), pos2(x, y)], stroke);
                painter.line_segment([pos2(x - 4.0 * direction, y + 4.0), pos2(x, y)], stroke);
            }
            ui.add_space(5.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("FileTran").size(25.0).strong());
                ui.label(
                    RichText::new(lang.text("局域网文件互传", "Local file transfer"))
                        .color(MUTED)
                        .size(13.0),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ComboBox::from_id_salt("language")
                    .selected_text(lang.text("中文", "English"))
                    .width(85.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.language, Language::Chinese, "简体中文");
                        ui.selectable_value(&mut self.language, Language::English, "English");
                    });
            });
        });
    }

    fn pairing_panel(&mut self, ui: &mut Ui) {
        let lang = self.language;
        heading(ui, lang.text("连接手机", "Connect a phone"));
        ui.label(
            RichText::new(lang.text(
                "手机和电脑连上同一 Wi-Fi 后，用手机相机扫描二维码。",
                "Connect both devices to the same Wi-Fi, then scan with your phone camera.",
            ))
            .color(MUTED),
        );
        ui.add_space(14.0);

        let seconds = self.pairing.as_ref().map_or(0, |pairing| {
            pairing
                .deadline
                .saturating_duration_since(Instant::now())
                .as_millis()
                .div_ceil(1000)
        });
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(216.0, 216.0), Sense::hover());
            ui.painter().rect_filled(rect, 14.0, PAPER);
            if let Some(pairing) = self.pairing.as_ref().filter(|_| seconds > 0) {
                let side = pairing.qr.width();
                let cell = ((rect.width() - 10.0) / (side + 8) as f32).floor();
                let origin = rect.center() - Vec2::splat(side as f32 * cell / 2.0);
                let quiet = Rect::from_min_size(
                    origin - Vec2::splat(4.0 * cell),
                    Vec2::splat((side + 8) as f32 * cell),
                );
                ui.painter().rect_filled(quiet, 0.0, WHITE);
                for row in 0..side {
                    for column in 0..side {
                        if pairing.qr[(column, row)] == Color::Dark {
                            let xy = origin + vec2(column as f32, row as f32) * cell;
                            ui.painter().rect_filled(
                                Rect::from_min_size(xy, Vec2::splat(cell)),
                                0.0,
                                Color32::BLACK,
                            );
                        }
                    }
                }
            } else {
                let message = if self.address.is_some() {
                    lang.text("二维码已过期", "QR code expired")
                } else {
                    lang.text("未找到网络地址", "No network address found")
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    message,
                    FontId::proportional(15.0),
                    MUTED,
                );
            }
            ui.add_space(8.0);
            let countdown = if seconds > 0 {
                format!(
                    "{}{:02}{}",
                    lang.text("剩余 ", "Expires in "),
                    seconds,
                    lang.text(" 秒", "s")
                )
            } else {
                lang.text("扫码前请刷新", "Refresh before scanning")
                    .to_owned()
            };
            ui.label(RichText::new(countdown).strong().color(TEAL));
        });
        ui.add_space(10.0);

        if ui
            .add_sized(
                [ui.available_width(), 34.0],
                accent(lang.text("刷新二维码", "Refresh QR code")),
            )
            .clicked()
        {
            self.refresh();
        }
        let copy_label = if self.link_copied && seconds > 0 {
            lang.text("已复制连接链接", "Pairing link copied")
        } else {
            lang.text("复制连接链接", "Copy pairing link")
        };
        if ui
            .add_enabled(seconds > 0, Button::new(copy_label))
            .clicked()
            && let Some(pairing) = &self.pairing
        {
            ui.ctx().copy_text(pairing.url.clone());
            self.link_copied = true;
        }
        ui.add_space(10.0);
        ui.label(
            RichText::new(lang.text("局域网地址", "LAN address"))
                .size(12.0)
                .color(MUTED),
        );
        let previous = self.address;
        ComboBox::from_id_salt("network")
            .width(ui.available_width() - 20.0)
            .selected_text(self.address.map_or_else(
                || lang.text("无可用地址", "No address available").to_owned(),
                |ip| ip.to_string(),
            ))
            .show_ui(ui, |ui| {
                for ip in &self.addresses {
                    ui.selectable_value(&mut self.address, Some(*ip), ip.to_string());
                }
            });
        if self.address != previous {
            self.refresh();
        }
    }

    fn conversation(&mut self, ui: &mut Ui) {
        let lang = self.language;
        let phones = self.shared.phones();
        if self
            .selected
            .is_none_or(|key| !phones.iter().any(|phone| phone.key == key))
        {
            self.selected = phones.first().map(|phone| phone.key);
        }
        ui.horizontal(|ui| {
            heading(ui, lang.text("传输记录", "Transfers"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let status = if phones.is_empty() {
                    lang.text("等待连接", "Waiting for a phone").to_owned()
                } else {
                    format!(
                        "{} {}",
                        phones.len(),
                        lang.text("台手机已连接", "connected")
                    )
                };
                badge(ui, &status);
            });
        });

        let Some(key) = self.selected else {
            self.empty_state(
                ui,
                lang.text("等待手机扫码", "Scan to get started"),
                lang.text(
                    "连接后，可在这里发送和接收文本与文件。",
                    "Send and receive text and files here after pairing.",
                ),
            );
            return;
        };

        ui.add_space(7.0);
        let number = phones.iter().find(|phone| phone.key == key).unwrap().number;
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("phone")
                .width(115.0)
                .selected_text(format!("{} {number}", lang.text("手机", "Phone")))
                .show_ui(ui, |ui| {
                    for phone in &phones {
                        ui.selectable_value(
                            &mut self.selected,
                            Some(phone.key),
                            format!("{} {}", lang.text("手机", "Phone"), phone.number),
                        );
                    }
                });
            if ui
                .small_button(lang.text("断开连接", "Disconnect"))
                .clicked()
            {
                self.shared.disconnect(key);
                self.drafts.remove(&key);
                self.selected = None;
                self.notice = None;
            }
        });
        if self.selected != Some(key) {
            return;
        }

        ui.add_space(7.0);
        ui.separator();
        if let Some(notice) = self.notice {
            let (text, color) = match notice {
                Notice::Copied => (lang.text("已复制", "Copied"), TEAL),
                Notice::Saved => (lang.text("文件已保存", "File saved"), TEAL),
                Notice::Error(error) => (lang.error(error), Color32::from_rgb(155, 49, 38)),
            };
            ui.label(RichText::new(text).color(color));
        }
        let bottom = egui::TopBottomPanel::bottom("compose")
            .show_separator_line(false)
            .frame(Frame::NONE)
            .resizable(false);
        bottom.show_inside(ui, |ui| self.compose(ui, key));
        let Ok((_, messages)) = self.shared.messages(key, 0) else {
            return;
        };
        if messages.is_empty() {
            #[cfg(target_os = "linux")]
            let hint = lang.text(
                "发送一段文字，或选择要发送的文件。",
                "Send some text or choose files to send.",
            );
            #[cfg(not(target_os = "linux"))]
            let hint = lang.text(
                "发送一段文字，或把文件拖进这个窗口。",
                "Send some text or drop a file into this window.",
            );
            self.empty_state(ui, lang.text("手机已连接", "Phone connected"), hint);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt(key)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.add_space(8.0);
                for message in messages {
                    ui.label(
                        RichText::new(match message.sender {
                            Sender::Computer => lang.text("电脑", "Computer"),
                            Sender::Phone => lang.text("手机", "Phone"),
                        })
                        .color(MUTED)
                        .size(12.0),
                    );
                    let fill = if message.sender == Sender::Computer {
                        LIGHT_TEAL
                    } else {
                        PAPER
                    };
                    Frame::new()
                        .fill(fill)
                        .corner_radius(9)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 19.0).max(0.0));
                            match message.payload {
                                Payload::Text { text } => {
                                    self.message_text(ui, message.id, &text);
                                }
                                Payload::File { name, size, path } => {
                                    ui.label(RichText::new(&name).strong());
                                    ui.label(RichText::new(file_size(size)).color(MUTED));
                                    if ui
                                        .small_button(lang.text("保存文件", "Save file"))
                                        .clicked()
                                    {
                                        self.save(ui.ctx().clone(), name, path);
                                    }
                                }
                            }
                        });
                    ui.add_space(5.0);
                }
            });
    }

    fn message_text(&mut self, ui: &mut Ui, message_id: u64, text: &str) {
        let lang = self.language;
        let id = ui.make_persistent_id(("transfer_text", message_id));
        // egui moves the selection cursor on any mouse press, including a right-click.
        let previous = if ui
            .input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary))
            && ui.memory(|memory| memory.has_focus(id))
        {
            TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range())
        } else {
            None
        };

        let mut read_only = text;
        let mut output = TextEdit::multiline(&mut read_only)
            .id(id)
            .frame(false)
            .margin(Margin::ZERO)
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .show(ui);
        if output.response.hovered()
            && let Some(range) = previous
        {
            output.state.cursor.set_char_range(Some(range));
            TextEdit::store_state(ui.ctx(), id, output.state.clone());
            ui.ctx().request_repaint();
        }
        output.response.context_menu(|ui| {
            let selected = output
                .state
                .cursor
                .char_range()
                .filter(|range| !range.is_empty());
            let copy = Button::new(lang.text("复制所选文字", "Copy selection"));
            if ui.add_enabled(selected.is_some(), copy).clicked()
                && let Some(range) = selected
            {
                ui.ctx().copy_text(range.slice_str(text).to_owned());
                self.notice = Some(Notice::Copied);
                ui.close();
            }
        });
        if ui.small_button(lang.text("复制全文", "Copy all")).clicked() {
            ui.ctx().copy_text(text.to_owned());
            self.notice = Some(Notice::Copied);
        }
    }

    fn empty_state(&self, ui: &mut Ui, title: &str, body: &str) {
        let height = (ui.available_height() - 80.0).max(0.0);
        ui.vertical_centered(|ui| {
            ui.add_space((height * 0.39).min(132.0));
            let (rect, _) = ui.allocate_exact_size(vec2(51.0, 51.0), Sense::hover());
            ui.painter().rect_filled(rect, 15.0, LIGHT_TEAL);
            let center = rect.center();
            let icon = Rect::from_center_size(center, vec2(23.0, 15.0));
            ui.painter().rect_stroke(
                icon,
                3.0,
                Stroke::new(1.7_f32, TEAL),
                egui::StrokeKind::Inside,
            );
            ui.painter().line_segment(
                [icon.left_top(), center + vec2(0.0, 1.0)],
                Stroke::new(1.7_f32, TEAL),
            );
            ui.painter().line_segment(
                [icon.right_top(), center + vec2(0.0, 1.0)],
                Stroke::new(1.7_f32, TEAL),
            );
            ui.add_space(7.0);
            ui.label(RichText::new(title).strong().size(18.0));
            ui.label(RichText::new(body).color(MUTED));
        });
    }

    fn compose(&mut self, ui: &mut Ui, key: Uuid) {
        let lang = self.language;
        ui.separator();
        ui.add_space(5.0);
        if self.uploading > 0 {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(lang.text("正在发送文件…", "Sending files…"));
            });
        }

        let draft = self.drafts.entry(key).or_default();
        ui.add(
            TextEdit::multiline(draft)
                .id_salt(key)
                .hint_text(lang.text("输入或粘贴文字…", "Type or paste text…"))
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .char_limit(32 * 1024),
        );
        let mut pick = false;
        ui.horizontal(|ui| {
            pick = ui.button(lang.text("选择文件…", "Choose files…")).clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !draft.trim().is_empty(),
                        accent(lang.text("发送文本", "Send text")),
                    )
                    .clicked()
                {
                    match self.shared.send_text(key, Sender::Computer, draft) {
                        Ok(()) => {
                            draft.clear();
                            self.notice = None;
                        }
                        Err(error) => self.notice = Some(Notice::Error(error)),
                    }
                }
            });
        });
        let dropped: Vec<_> = ui.ctx().input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if pick || !dropped.is_empty() {
            self.send_files(ui.ctx().clone(), key, dropped, pick);
        }
    }

    fn send_files(&mut self, ctx: Context, key: Uuid, paths: Vec<PathBuf>, pick: bool) {
        let shared = self.shared.clone();
        let jobs = self.jobs.clone();
        let title = self
            .language
            .text("选择要发送的文件", "Choose files to send");
        self.notice = None;
        self.uploading += 1;
        self.runtime.spawn(async move {
            let paths = if pick {
                rfd::AsyncFileDialog::new()
                    .set_title(title)
                    .pick_files()
                    .await
                    .unwrap_or_default()
                    .iter()
                    .map(|file| file.path().to_owned())
                    .collect()
            } else {
                paths
            };
            let mut result = Ok(());
            for path in paths {
                if let Err(error) = shared.send_path(key, path).await {
                    result = Err(error);
                }
                ctx.request_repaint();
            }
            let _ = jobs.send(FileJob {
                result,
                count_as_upload: true,
            });
            ctx.request_repaint();
        });
    }

    fn save(&self, ctx: Context, name: String, path: std::sync::Arc<tempfile::TempPath>) {
        let jobs = self.jobs.clone();
        let title = self.language.text("保存接收的文件", "Save received file");
        self.runtime.spawn(async move {
            if let Some(target) = rfd::AsyncFileDialog::new()
                .set_title(title)
                .set_file_name(name)
                .save_file()
                .await
            {
                let destination = target.path().to_owned();
                let result =
                    tokio::task::spawn_blocking(move || transfer::save_file(&path, &destination))
                        .await
                        .map_err(|_| Error::Io)
                        .and_then(|result| result.map_err(|_| Error::Io));
                let _ = jobs.send(FileJob {
                    result,
                    count_as_upload: false,
                });
                ctx.request_repaint();
            }
        });
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        for job in self.completed.try_iter() {
            if job.count_as_upload {
                self.uploading -= 1;
            }
            match job.result {
                Ok(()) if !job.count_as_upload => self.notice = Some(Notice::Saved),
                Err(error) => self.notice = Some(Notice::Error(error)),
                _ => {}
            }
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(PAPER).inner_margin(Margin::same(23)))
            .show(ctx, |ui| {
                let header = egui::TopBottomPanel::top("header")
                    .show_separator_line(false)
                    .frame(Frame::NONE);
                header.show_inside(ui, |ui| {
                    self.header(ui);
                    ui.add_space(18.0);
                });
                egui::SidePanel::left("pairing")
                    .exact_width(285.0)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(Frame::NONE.inner_margin(Margin {
                        right: 12,
                        ..Margin::ZERO
                    }))
                    .show_inside(ui, |ui| {
                        card().show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            egui::ScrollArea::vertical()
                                .id_salt("pairing_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| self.pairing_panel(ui));
                        });
                    });
                card().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.conversation(ui);
                });
            });
    }
}

fn card() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(18)
        .inner_margin(Margin::same(17))
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(21.0).strong());
}

fn accent(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).color(WHITE).strong())
        .fill(TEAL)
        .corner_radius(8)
        .min_size(vec2(104.0, 32.0))
}

fn badge(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(LIGHT_TEAL)
        .corner_radius(9)
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(TEAL).strong());
        });
}

fn file_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1048576 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1048576.0),
    }
}

fn set_style(ctx: &Context) {
    let mut visuals = egui::Visuals::light();
    visuals.override_text_color = Some(INK);
    visuals.extreme_bg_color = PAPER;
    visuals.widgets.inactive.bg_fill = PAPER;
    visuals.widgets.inactive.weak_bg_fill = PAPER;
    visuals.widgets.hovered.bg_fill = LIGHT_TEAL;
    visuals.widgets.hovered.weak_bg_fill = LIGHT_TEAL;
    visuals.widgets.active.bg_fill = LINE;
    visuals.selection.bg_fill = Color32::from_rgb(151, 217, 197);
    visuals.selection.stroke = Stroke::new(1.0_f32, TEAL);
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 7.0);
        style.spacing.button_padding = vec2(10.0, 6.0);
        style.spacing.interact_size.y = 25.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
    });

    let mut fonts = egui::FontDefinitions::default();
    let name = "Noto Sans SC".to_owned();
    let data = include_bytes!("../assets/NotoSansSC-Regular.otf");
    fonts
        .font_data
        .insert(name.clone(), egui::FontData::from_static(data).into());
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push(name.clone());
    }
    ctx.set_fonts(fonts);
}
