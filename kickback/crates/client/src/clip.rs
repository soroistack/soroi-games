//! Saves what the main camera shows as a video: every app frame is one picture, and the core lets each frame last 1/30 s.

use std::path::PathBuf;

use bevy::prelude::*;

pub struct ClipPlugin;

/// Starts a clip with the next frame. `name` is the first part of the file name.
#[derive(Message)]
pub struct StartClip {
    pub name: String,
}

#[derive(Message)]
pub struct StopClip;

/// After a stop the file is still being written until `saved` or `error` is set.
#[derive(Resource, Default)]
pub struct ClipState {
    pub recording: bool,
    pub frames: u32,
    pub saved: Option<PathBuf>,
    pub error: Option<String>,
}

impl Plugin for ClipPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StartClip>().add_message::<StopClip>().init_resource::<ClipState>();
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<desktop::Recorder>().add_systems(Last, desktop::capture);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Last, refuse);
    }
}

#[cfg(target_arch = "wasm32")]
fn refuse(mut start: MessageReader<StartClip>, mut state: ResMut<ClipState>) {
    if start.read().count() > 0 {
        state.error = Some("Clips can only be saved in the desktop game".into());
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use std::{
        collections::BTreeMap,
        env::var_os,
        fs::File,
        io::{self, BufWriter, Seek, SeekFrom, Write},
        iter,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::{
            Mutex,
            mpsc::{Receiver, Sender, SyncSender, TrySendError, channel, sync_channel},
        },
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    use bevy::{
        camera::RenderTarget,
        prelude::*,
        render::view::screenshot::{Screenshot, ScreenshotCaptured},
    };
    use image::{
        ExtendedColorType,
        codecs::jpeg::JpegEncoder,
        imageops::{self, FilterType},
    };

    use super::{ClipState, StartClip, StopClip};
    use crate::camera::MainCamera;

    const FPS: u32 = 30;
    const MAX_WIDTH: f32 = 1280.0;
    const QUALITY: u8 = 88;
    /// Pictures that wait for the encoder. When it is full the game waits, so no picture is lost.
    const QUEUE: usize = 6;
    /// The longest the game waits for it. A disk this slow ends the clip.
    const PATIENCE: Duration = Duration::from_secs(1);
    /// Pictures can arrive out of order. One that is this many behind is not coming.
    const LATE: usize = 8;
    /// A picture the renderer dropped keeps its sender open, so silence also ends the clip.
    const SILENCE: Duration = Duration::from_secs(5);

    type Picture = (u32, Image);
    type Outcome = Result<PathBuf, String>;

    #[derive(Resource)]
    pub struct Recorder {
        pictures: Option<SyncSender<Picture>>,
        report: Sender<Outcome>,
        reports: Mutex<Receiver<Outcome>>,
    }

    impl Default for Recorder {
        fn default() -> Self {
            let (report, reports) = channel();
            Recorder { pictures: None, report, reports: Mutex::new(reports) }
        }
    }

    pub fn capture(
        mut start: MessageReader<StartClip>,
        mut stop: MessageReader<StopClip>,
        mut state: ResMut<ClipState>,
        mut recorder: ResMut<Recorder>,
        target: Single<&RenderTarget, With<MainCamera>>,
        mut commands: Commands,
    ) {
        if let Ok(outcome) = recorder.reports.get_mut().unwrap().try_recv() {
            match outcome {
                Ok(path) => state.saved = Some(path),
                Err(e) => state.error = Some(e),
            }
        }
        if stop.read().count() > 0 {
            // The encoder finishes when the last picture on its way has arrived and dropped its sender.
            recorder.pictures = None;
            state.recording = false;
        }
        if let Some(pictures) = &recorder.pictures
            && let Some(image) = target.as_image()
        {
            let (pictures, n) = (pictures.clone(), state.frames);
            commands.spawn(Screenshot::image(image.clone())).observe(move |shot: On<ScreenshotCaptured>, mut recorder: ResMut<Recorder>, mut state: ResMut<ClipState>| {
                if recorder.pictures.is_some() && !hand_over(&pictures, (n, shot.image.clone())) {
                    recorder.pictures = None;
                    state.recording = false;
                }
            });
            state.frames += 1;
        }
        // After the capture: the film goes back to its start on the frame that asks for a clip, and the views follow a frame later.
        if let Some(clip) = start.read().last()
            && !state.recording
        {
            let (pictures, queue) = sync_channel(QUEUE);
            let (name, report) = (clip.name.clone(), recorder.report.clone());
            std::thread::spawn(move || {
                let _ = report.send(save(&name, queue).map_err(|e| format!("Could not save the clip: {e}")));
            });
            recorder.pictures = Some(pictures);
            *state = ClipState { recording: true, ..default() };
        }
    }

    /// False when the encoder is stuck or gave up. It reports why.
    fn hand_over(pictures: &SyncSender<Picture>, mut picture: Picture) -> bool {
        let until = Instant::now() + PATIENCE;
        loop {
            match pictures.try_send(picture) {
                Ok(()) => return true,
                Err(TrySendError::Full(back)) if Instant::now() < until => picture = back,
                Err(_) => return false,
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn save(name: &str, queue: Receiver<Picture>) -> io::Result<PathBuf> {
        let dir = videos_dir().ok_or_else(|| io::Error::other("no home folder"))?.join("Kickback");
        std::fs::create_dir_all(&dir)?;
        // Player names can be in it.
        let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let avi = (now..).map(|t| dir.join(format!("{name}-{t}.avi"))).find(|p| !p.exists() && !p.with_extension("mp4").exists()).unwrap();
        if let Err(e) = write_avi(queue, &avi) {
            let _ = std::fs::remove_file(&avi);
            return Err(e);
        }
        let mp4 = avi.with_extension("mp4");
        if to_mp4(&avi, &mp4) {
            std::fs::remove_file(&avi)?;
            return Ok(mp4);
        }
        let _ = std::fs::remove_file(&mp4);
        Ok(avi)
    }

    /// Takes the queue by value: it must close before ffmpeg runs, or a late picture would block the game.
    fn write_avi(queue: Receiver<Picture>, path: &Path) -> io::Result<()> {
        let next_picture = || queue.recv_timeout(SILENCE).ok();
        let first = next_picture().ok_or_else(|| io::Error::other("no pictures"))?;
        let full = first.1.size();
        // Even sizes, because yuv420p needs them.
        let size = (full.as_vec2() * (MAX_WIDTH / full.x as f32).min(1.0)).round().as_uvec2() / 2 * 2;
        let mut avi = Avi::new(BufWriter::new(File::create_new(path)?), size)?;
        let mut waiting = BTreeMap::new();
        let mut next = 0;
        for (n, picture) in iter::once(first).chain(iter::from_fn(next_picture)) {
            waiting.insert(n, jpeg(picture, size)?);
            while waiting.len() > LATE || waiting.contains_key(&next) {
                let (n, jpeg) = waiting.pop_first().unwrap();
                avi.push(&jpeg)?;
                next = n + 1;
            }
        }
        for jpeg in waiting.values() {
            avi.push(jpeg)?;
        }
        avi.finish()?.flush()
    }

    fn jpeg(picture: Image, size: UVec2) -> io::Result<Vec<u8>> {
        // The alpha of an HDR camera holds brightness, so it must go before the scaling.
        let mut rgb = picture.try_into_dynamic().map_err(io::Error::other)?.into_rgb8();
        if rgb.dimensions() != (size.x, size.y) {
            rgb = imageops::resize(&rgb, size.x, size.y, FilterType::Triangle);
        }
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, QUALITY).encode(&rgb, size.x, size.y, ExtendedColorType::Rgb8).map_err(io::Error::other)?;
        Ok(out)
    }

    /// False when ffmpeg is missing or fails.
    fn to_mp4(avi: &Path, mp4: &Path) -> bool {
        let mut ffmpeg = Command::new("ffmpeg");
        // Two threads leave the other cores to the game.
        ffmpeg.args(["-n", "-loglevel", "error", "-i"]).arg(avi);
        ffmpeg.args(["-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", "-threads", "2", "-movflags", "+faststart"]).arg(mp4);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            ffmpeg.creation_flags(CREATE_NO_WINDOW);
        }
        ffmpeg.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    }

    fn videos_dir() -> Option<PathBuf> {
        if cfg!(windows) {
            return Some(PathBuf::from(var_os("USERPROFILE")?).join("Videos"));
        }
        let home = PathBuf::from(var_os("HOME")?);
        if cfg!(target_os = "macos") {
            return Some(home.join("Movies"));
        }
        let config = var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
        let dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        let Some(set) = dirs.lines().find_map(|l| l.strip_prefix("XDG_VIDEOS_DIR=")) else { return Some(home.join("Videos")) };
        let set = set.trim().trim_matches('"');
        Some(set.strip_prefix("$HOME").map_or_else(|| PathBuf::from(set), |rest| home.join(rest.trim_start_matches('/'))))
    }

    /// Where the sizes and counts sit in the header. They are known only at the end.
    const RIFF_SIZE: u64 = 4;
    const TOTAL_FRAMES: u64 = 48;
    const STREAM_LENGTH: u64 = 140;
    const MOVI_SIZE: u64 = 216;
    /// The index counts from the word "movi".
    const MOVI: u64 = 220;

    /// An AVI file of JPEG pictures.
    struct Avi<W> {
        out: W,
        /// Where the next picture goes.
        at: u64,
        /// Offset and length of each picture.
        index: Vec<[u32; 2]>,
    }

    impl<W: Write + Seek> Avi<W> {
        fn new(mut out: W, size: UVec2) -> io::Result<Self> {
            let (w, h) = (size.x, size.y);
            let mut head: Vec<u8> = Vec::new();
            let mut put = |tag: &[u8; 4], words: &[u32]| {
                head.extend(tag);
                head.extend(words.iter().flat_map(|w| w.to_le_bytes()));
            };
            put(b"RIFF", &[0]);
            put(b"AVI ", &[]);
            put(b"LIST", &[192]);
            put(b"hdrl", &[]);
            // 0x10: the file has an index.
            put(b"avih", &[56, 1_000_000 / FPS, 0, 0, 0x10, 0, 0, 1, 0, w, h, 0, 0, 0, 0]);
            put(b"LIST", &[116]);
            put(b"strl", &[]);
            put(b"strh", &[56]);
            put(b"vids", &[]);
            put(b"MJPG", &[0, 0, 0, 1, FPS, 0, 0, 0, u32::MAX, 0, 0, w | h << 16]);
            // One plane, 24 bits a pixel.
            put(b"strf", &[40, 40, w, h, 1 | 24 << 16]);
            put(b"MJPG", &[w * h * 3, 0, 0, 0, 0]);
            put(b"LIST", &[0]);
            put(b"movi", &[]);
            out.write_all(&head)?;
            Ok(Avi { out, at: head.len() as u64, index: Vec::new() })
        }

        fn chunk(&mut self, tag: &[u8; 4], data: &[u8]) -> io::Result<()> {
            self.out.write_all(tag)?;
            self.out.write_all(&(data.len() as u32).to_le_bytes())?;
            self.out.write_all(data)?;
            // Chunks start on even bytes. The padding does not count in the size.
            let pad = data.len() % 2;
            self.out.write_all(&[0][..pad])?;
            self.at += (8 + data.len() + pad) as u64;
            Ok(())
        }

        fn push(&mut self, jpeg: &[u8]) -> io::Result<()> {
            self.index.push([(self.at - MOVI) as u32, jpeg.len() as u32]);
            self.chunk(b"00dc", jpeg)
        }

        fn finish(mut self) -> io::Result<W> {
            let frames = self.index.len() as u32;
            let movi = (self.at - MOVI) as u32;
            // 0x10: every picture stands alone.
            let index: Vec<u8> =
                self.index.iter().flat_map(|&[at, len]| [u32::from_le_bytes(*b"00dc"), 0x10, at, len]).flat_map(u32::to_le_bytes).collect();
            self.chunk(b"idx1", &index)?;
            let riff = (self.at - 8) as u32;
            for (at, value) in [(RIFF_SIZE, riff), (TOTAL_FRAMES, frames), (STREAM_LENGTH, frames), (MOVI_SIZE, movi)] {
                self.out.seek(SeekFrom::Start(at))?;
                self.out.write_all(&value.to_le_bytes())?;
            }
            Ok(self.out)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn avi_sizes_and_index_match_the_pictures() {
            // The odd length checks the padding.
            let pictures: [&[u8]; 3] = [&[1; 10], &[2; 7], &[3; 4]];
            let mut avi = Avi::new(io::Cursor::new(Vec::new()), UVec2::new(64, 36)).unwrap();
            for p in pictures {
                avi.push(p).unwrap();
            }
            let bytes = avi.finish().unwrap().into_inner();
            let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;

            assert_eq!(word(4), bytes.len() - 8);
            assert_eq!(&bytes[32 - 8..32 - 4], b"avih");
            assert_eq!((word(48), word(140)), (3, 3));
            assert_eq!(&bytes[220..224], b"movi");
            let idx1 = 220 + word(216);
            assert_eq!(&bytes[idx1..idx1 + 4], b"idx1");
            assert_eq!(word(idx1 + 4), 3 * 16);
            assert_eq!(idx1 + 8 + 3 * 16, bytes.len());
            for (i, p) in pictures.iter().enumerate() {
                let entry = idx1 + 8 + i * 16;
                let (at, len) = (220 + word(entry + 8), word(entry + 12));
                assert_eq!(&bytes[at..at + 4], b"00dc");
                assert_eq!(word(at + 4), len);
                assert_eq!(&bytes[at + 8..at + 8 + len], *p);
            }
        }
    }
}
