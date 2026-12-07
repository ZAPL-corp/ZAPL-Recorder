//! Низкочастотный предпросмотр: ffmpeg отдаёт MJPEG, Rust декодирует кадры.

use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;

use image::{ImageFormat, RgbaImage};

use crate::media::ffmpeg;
use crate::media::graph::PreviewPlan;

pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Preview {
    pub source_name: String,
    pub source_id: crate::model::Id,
    child: Child,
    rx: Receiver<PreviewFrame>,
    reader: Option<JoinHandle<()>>,
}

impl Preview {
    pub fn start(plan: &PreviewPlan) -> Result<Self, String> {
        let mut cmd = ffmpeg::command(&plan.ffmpeg);
        cmd.args(&plan.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить предпросмотр: {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg не отдал поток предпросмотра.".to_string())?;

        let (tx, rx) = channel();
        let reader = std::thread::spawn(move || {
            let mut buffer: Vec<u8> = Vec::with_capacity(256 * 1024);
            let mut chunk = [0u8; 64 * 1024];
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => buffer.extend_from_slice(&chunk[..read]),
                    Err(_) => break,
                }
                while let Some(frame) = take_jpeg(&mut buffer) {
                    if let Ok(image) =
                        image::load_from_memory_with_format(&frame, ImageFormat::Jpeg)
                    {
                        let image: RgbaImage = image.to_rgba8();
                        let frame = PreviewFrame {
                            width: image.width(),
                            height: image.height(),
                            rgba: image.into_raw(),
                        };
                        let _ = tx.send(frame);
                    }
                }
                if buffer.len() > 16 * 1024 * 1024 {
                    buffer.clear();
                }
            }
        });

        Ok(Self {
            source_name: plan.source_name.clone(),
            source_id: plan.source_id,
            child,
            rx,
            reader: Some(reader),
        })
    }

    pub fn next_frame(&self) -> Option<PreviewFrame> {
        self.rx.try_recv().ok()
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop();
    }
}

fn take_jpeg(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let start = buffer.windows(2).position(|pair| pair == [0xFF, 0xD8])?;
    let end = buffer[start + 2..]
        .windows(2)
        .position(|pair| pair == [0xFF, 0xD9])?
        + start
        + 2;
    let frame = buffer[start..end + 2].to_vec();
    buffer.drain(..end + 2);
    Some(frame)
}
