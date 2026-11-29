//! (Measurements) the graphics card's own time for each part of a frame, where the driver
//! can tell it (`GL_ARB_timer_query`, OpenGL 3.3 and up). macroquad gathers what is drawn
//! and sends it to the card later, so at every part's end its batch is sent there and then:
//! a little slower than a normal frame, and only while profiling.
//!
//! The card answers a few frames late; the answers go to the profiler under "gpu: …" in the
//! frame they arrive in (the same numbers, a frame or two later).
#![allow(unsafe_code)] // raw OpenGL calls: miniquad has no safe timer queries

use macroquad::miniquad::gl;
use std::cell::RefCell;
use std::collections::VecDeque;
use toon_shared::prof;

thread_local! {
    /// None until `start` (and for good where the driver has no timers).
    static TIMERS: RefCell<Option<GpuTimers>> = const { RefCell::new(None) };
}

/// Starts timing (once a frame has been shown: the driver's description is ready then).
pub fn start() {
    TIMERS.with(|t| {
        let mut t = t.borrow_mut();
        if t.is_none() {
            *t = GpuTimers::new();
        }
    });
}

/// The graphics card's time from here to the next `begin` (or the frame's end) counts as
/// `name`. Nothing while not timing.
pub fn begin(name: &'static str) {
    TIMERS.with(|t| {
        if let Some(t) = t.borrow_mut().as_mut() {
            t.begin(name);
        }
    });
}

/// Whether the graphics card's own times are being taken.
pub fn active() -> bool {
    TIMERS.with(|t| t.borrow().is_some())
}

/// Once a frame, before the profiler closes it.
pub fn frame_end() {
    TIMERS.with(|t| {
        if let Some(t) = t.borrow_mut().as_mut() {
            t.frame_end();
        }
    });
}

pub struct GpuTimers {
    /// Spare query objects.
    pool: Vec<u32>,
    /// This frame's parts so far.
    frame: Vec<(&'static str, u32)>,
    /// The part being measured now.
    open: Option<(&'static str, u32)>,
    /// Frames sent and not read yet.
    waiting: VecDeque<Vec<(&'static str, u32)>>,
}

impl GpuTimers {
    /// Timers, if the driver has them (it is asked once a frame has been shown).
    pub fn new() -> Option<GpuTimers> {
        supported().then(|| GpuTimers {
            pool: Vec::new(),
            frame: Vec::new(),
            open: None,
            waiting: VecDeque::new(),
        })
    }

    /// Ends the part being measured (if any) and starts `name`.
    pub fn begin(&mut self, name: &'static str) {
        self.end();
        crate::mesh::flush_draws();
        let q = self.pool.pop().unwrap_or_else(|| {
            let mut q = 0;
            // SAFETY: the driver has timer queries (`supported`), on the main thread
            unsafe { gl::glGenQueries(1, &mut q) };
            q
        });
        // SAFETY: as above; one query of this kind at a time (`end` closes the last)
        unsafe { gl::glBeginQuery(gl::GL_TIME_ELAPSED, q) };
        self.open = Some((name, q));
    }

    /// Ends the part being measured, its drawing sent to the card first.
    pub fn end(&mut self) {
        if let Some(part) = self.open.take() {
            crate::mesh::flush_draws();
            // SAFETY: a query is open (`begin`)
            unsafe { gl::glEndQuery(gl::GL_TIME_ELAPSED) };
            self.frame.push(part);
        }
    }

    /// Once a frame: hands the frame's parts over and reads the answers that are in.
    pub fn frame_end(&mut self) {
        self.end();
        self.waiting.push_back(std::mem::take(&mut self.frame));
        while let Some(first) = self.waiting.front() {
            // SAFETY: the queries were ended; asking whether a result is in is always fine
            let ready = first.iter().all(|(_, q)| {
                let mut a = 0;
                unsafe { gl::glGetQueryObjectiv(*q, gl::GL_QUERY_RESULT_AVAILABLE, &mut a) };
                a != 0
            });
            // (a card that never answers must not let the queue grow for ever)
            if !ready && self.waiting.len() < 8 {
                break;
            }
            for (name, q) in self.waiting.pop_front().unwrap_or_default() {
                if ready {
                    let mut ns: gl::GLuint64 = 0;
                    // SAFETY: the result is in (checked above)
                    unsafe { gl::glGetQueryObjectui64v(q, gl::GL_QUERY_RESULT, &mut ns) };
                    prof::time(name, ns as f64 / 1e6);
                }
                self.pool.push(q);
            }
        }
    }
}

/// OpenGL 3.3 or newer, or the extension.
fn supported() -> bool {
    // SAFETY: plain queries of the context's description, on the main thread
    let text = |name: u32| unsafe {
        let p = gl::glGetString(name);
        if p.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(p as _)
                .to_string_lossy()
                .into_owned()
        }
    };
    let version = text(gl::GL_VERSION);
    let gles = version.starts_with("OpenGL ES");
    let mut nums = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u32>().unwrap_or(0));
    let (major, minor) = (nums.next().unwrap_or(0), nums.next().unwrap_or(0));
    !gles && (major, minor) >= (3, 3) || text(gl::GL_EXTENSIONS).contains("GL_ARB_timer_query")
}
