//! Видео через GStreamer: аппаратный Vulkan-декодер (RTX), NV12 в appsink, бесшовный цикл.

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;

pub struct Video {
    pub pipeline: gst::Pipeline,
}

/// Кадр: сам gst::Sample (без лишнего копирования), разбор — в потоке рендера.
pub type Frame = gst::Sample;

impl Video {
    pub fn new(path: &str, on_frame: impl Fn(Frame) + Send + Sync + 'static) -> Result<Self, String> {
        // Аппаратные декодеры Vulkan — с наивысшим приоритетом.
        for name in ["vulkanh264dec", "vulkanh265dec", "vulkanvp9dec", "vulkanav1dec"] {
            if let Some(f) = gst::ElementFactory::find(name) {
                f.set_rank(gst::Rank::PRIMARY + 100);
            }
        }
        let pipeline = gst::Pipeline::new();
        let src = gst::ElementFactory::make("filesrc").property("location", path).build().map_err(|e| e.to_string())?;
        let dec = gst::ElementFactory::make("decodebin3").build().map_err(|e| e.to_string())?;
        let sink = gst_app::AppSink::builder()
            .caps(&gst::Caps::builder("video/x-raw").field("format", "NV12").build())
            .max_buffers(2)
            .drop(true)
            .sync(true)
            .build();
        pipeline.add_many([&src, &dec, sink.upcast_ref()]).map_err(|e| e.to_string())?;
        src.link(&dec).map_err(|e| e.to_string())?;

        // decodebin3 отдаёт пады динамически: из Vulkan-памяти — через vulkandownload,
        // из обычной (программный декодер) — через videoconvert.
        let pipe_weak = pipeline.downgrade();
        let sink_el: gst::Element = sink.clone().upcast();
        dec.connect_pad_added(move |_, pad| {
            let Some(pipe) = pipe_weak.upgrade() else { return };
            let caps = pad.current_caps().or_else(|| Some(pad.query_caps(None)));
            let Some(caps) = caps else { return };
            let Some(s) = caps.structure(0) else { return };
            if !s.name().starts_with("video/") {
                return; // звук игнорируем
            }
            let vulkan = caps.features(0).is_some_and(|f| f.contains("memory:VulkanImage"));
            let mut chain: Vec<gst::Element> = vec![];
            if vulkan {
                if let Ok(e) = gst::ElementFactory::make("vulkandownload").build() {
                    chain.push(e);
                }
            }
            chain.push(gst::ElementFactory::make("videoconvert").build().unwrap());
            for e in &chain {
                let _ = pipe.add(e);
                let _ = e.sync_state_with_parent();
            }
            let mut prev: Option<&gst::Element> = None;
            for e in &chain {
                if let Some(p) = prev {
                    let _ = p.link(e);
                }
                prev = Some(e);
            }
            let _ = chain.last().unwrap().link(&sink_el);
            let _ = pad.link(&chain[0].static_pad("sink").unwrap());
        });

        sink.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |s| {
                    if let Ok(sample) = s.pull_sample() {
                        on_frame(sample);
                    }
                    Ok(gst::FlowSuccess::Ok)
                })
                .new_preroll(|s| {
                    let _ = s.pull_preroll();
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );

        // Бесшовный цикл: SEGMENT-seek, на segment-done — снова в начало без сброса.
        let bus = pipeline.bus().unwrap();
        let pw = pipeline.downgrade();
        std::thread::spawn(move || {
            let mut looped = false;
            for msg in bus.iter_timed(gst::ClockTime::NONE) {
                let Some(p) = pw.upgrade() else { break };
                use gst::MessageView;
                match msg.view() {
                    MessageView::AsyncDone(_) if !looped => {
                        looped = true;
                        let _ = p.seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::SEGMENT, gst::ClockTime::ZERO);
                    }
                    MessageView::SegmentDone(_) => {
                        let _ = p.seek_simple(gst::SeekFlags::SEGMENT, gst::ClockTime::ZERO);
                    }
                    MessageView::Eos(_) => {
                        let _ = p.seek_simple(gst::SeekFlags::FLUSH, gst::ClockTime::ZERO);
                    }
                    MessageView::Error(e) => {
                        eprintln!("amber-wall: ошибка видео: {} ({:?})", e.error(), e.debug());
                    }
                    _ => {}
                }
            }
        });
        Ok(Video { pipeline })
    }

    pub fn play(&self) {
        let _ = self.pipeline.set_state(gst::State::Playing);
    }
    pub fn pause(&self) {
        let _ = self.pipeline.set_state(gst::State::Paused);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}
