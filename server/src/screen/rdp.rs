//! RDP, which Windows and some screen sharing on Linux use. IronRDP does the
//! hard part.

use std::{
    collections::{HashMap, VecDeque},
    net::{Ipv4Addr, SocketAddr},
    sync::Once,
};

use ironrdp::{
    cliprdr::{Client, Cliprdr, CliprdrClient, CliprdrSvcMessages, pdu::ClipboardFormatId},
    connector::{
        BitmapConfig, ClientConnector, ClientConnectorState, Config, ConnectionResult,
        ConnectorError, ConnectorErrorKind, ConnectorResult, Credentials, DesktopSize,
        connection_activation::{ConnectionActivationSequence, ConnectionActivationState},
        sspi::generator::NetworkRequest,
    },
    core::WriteBuf,
    dvc::DrdynvcClient,
    graphics::image_processing::PixelFormat,
    input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations},
    pdu::{
        Action, PduResult,
        gcc::{ConnectionType, KeyboardType, RdpVersion},
        geometry::InclusiveRectangle,
        nego::SecurityProtocol,
        rdp::{
            capability_sets::{MajorPlatformType, RailSupportLevel, client_codecs_capabilities},
            client_info::{CompressionType, PerformanceFlags, TimezoneInfo},
        },
    },
    session::{
        ActiveStage, ActiveStageBuilder, ActiveStageOutput, SessionError, image::DecodedImage,
    },
};
use ironrdp_egfx::client::{GraphicsPipelineClient, GraphicsPipelineHandler};
use ironrdp_tokio::{
    FramedWrite, MovableTokioFramed, NetworkClient, connect_begin, connect_finalize,
    mark_as_upgraded, single_sequence_step_read,
};
use tokio::{
    sync::mpsc,
    task::yield_now,
    time::{Duration, Instant, sleep_until, timeout},
};
use tokio_rustls::rustls;

use super::{
    Line, SIGN_IN_TIMEOUT, Said, ScreenError, SignIn,
    clipboard::{Clipboard, Event, answer, offer},
    keys::{begins_shortcut, character, scancode},
    picture::{Area, Cursor, View, is_possible},
    strange,
};

/// What Windows can show, within what is useful.
const WIDTHS: std::ops::RangeInclusive<u16> = 640..=3840;
const HEIGHTS: std::ops::RangeInclusive<u16> = 480..=2160;
/// What one step of a wheel is worth.
const STEP: i16 = 120;
/// Some programs lose letters that arrive faster than anyone can type.
const LETTERS_AT_ONCE: usize = 20;
const PAUSE: Duration = Duration::from_millis(15);
/// Nobody holds more keys than this.
const MOST_KEYS: usize = 32;
/// Large pictures come in pieces, which are kept until the last one is there.
/// This is the most of them, and what each one counts at least.
const MAX_UNFINISHED: usize = 64 * 1024 * 1024;
const PIECE: usize = 16 * 1024;
/// The largest message on the channel that carries all the others, which come
/// in small pieces.
const MAX_CARRIED: usize = 1024 * 1024;

type Result<T> = std::result::Result<T, ScreenError>;
type Framed<S> = MovableTokioFramed<S>;

/// Signing in never has to ask anything else on the network. It would only do
/// so for a company's server, and that shouldn't be reached through here.
struct NoNetwork;

impl NetworkClient for NoNetwork {
    async fn send(&mut self, _request: &NetworkRequest) -> ConnectorResult<Vec<u8>> {
        Err(ConnectorError::new(
            "sign in",
            ConnectorErrorKind::AccessDenied,
        ))
    }
}

struct Handler;
impl GraphicsPipelineHandler for Handler {}

fn refused(error: ConnectorError) -> ScreenError {
    let whole = error.report().to_string();
    tracing::debug!(error = whole, "RDP sign-in failed");
    match error.kind() {
        ConnectorErrorKind::Credssp(_) | ConnectorErrorKind::AccessDenied => ScreenError::Refused,
        // Some hang up like this when they can't show their screen.
        _ if whole.contains("disconnect provider ultimatum") => ScreenError::Closed,
        _ => strange(whole),
    }
}

impl From<SessionError> for ScreenError {
    fn from(error: SessionError) -> Self {
        strange(error.report().to_string())
    }
}

#[expect(deprecated, reason = "every field has to be named, also the old one")]
fn config(sign_in: SignIn) -> Result<Config> {
    let (domain, username) = match sign_in.username.split_once('\\') {
        Some((domain, name)) => (Some(domain.to_owned()), name.to_owned()),
        None => (None, sign_in.username),
    };
    let codecs = client_codecs_capabilities(&[]).map_err(strange)?;
    Ok(Config {
        credentials: Credentials::UsernamePassword {
            username,
            password: sign_in.password,
        },
        domain,
        enable_tls: true,
        enable_credssp: true,
        // The kind from before TLS, which was never safe.
        enable_standard_rdp_security: false,
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_layout: 0,
        keyboard_functional_keys_count: 12,
        connection_type: ConnectionType::Lan,
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        desktop_size: DesktopSize {
            // It has to be even.
            width: sign_in.width.clamp(*WIDTHS.start(), *WIDTHS.end()) & !1,
            height: sign_in.height.clamp(*HEIGHTS.start(), *HEIGHTS.end()) & !1,
        },
        monitor_layout: None,
        bitmap: Some(BitmapConfig {
            lossy_compression: true,
            color_depth: 32,
            codecs,
            drawing_orders: false,
        }),
        client_build: 0,
        client_name: "Porchside".into(),
        client_dir: String::new(),
        platform: MajorPlatformType::UNIX,
        enable_server_pointer: true,
        pointer_software_rendering: false,
        request_data: None,
        autologon: true,
        enable_audio_playback: false,
        enable_audio_capture: false,
        redirect_multiple_audio_devices: false,
        audio_playback_mode: None,
        compression_type: Some(CompressionType::Rdp61),
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: true,
        rdp_version: RdpVersion::V5_PLUS,
        performance_flags: PerformanceFlags::default() | PerformanceFlags::ENABLE_FONT_SMOOTHING,
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        hardware_id: None,
        license_cache: None,
        timezone_info: TimezoneInfo::default(),
        dynamic_time_zone: None,
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: RailSupportLevel::empty(),
    })
}

pub async fn run(
    line: impl Line,
    sign_in: SignIn,
    view: &View,
    said: mpsc::Receiver<Said>,
) -> Result<()> {
    let only_with_proof = sign_in.only_with_proof;
    let config = config(sign_in)?;
    let (clipboard, events) = mpsc::unbounded_channel();
    let signing_in = start(line, config, clipboard, only_with_proof);
    let (result, mut framed) = timeout(SIGN_IN_TIMEOUT, signing_in)
        .await
        .map_err(|_| ScreenError::Timeout)??;

    let image = nothing_yet(result.desktop_size)?;
    let stage = ActiveStageBuilder {
        static_channels: result.static_channels,
        user_channel_id: result.user_channel_id,
        io_channel_id: result.io_channel_id,
        message_channel_id: result.message_channel_id,
        share_id: result.share_id,
        compression_type: result.compression_type,
        enable_server_pointer: result.enable_server_pointer,
        pointer_software_rendering: result.pointer_software_rendering,
    }
    .build();
    let mut screen = Screen {
        stage,
        image,
        view,
        size: (0, 0),
        unfinished: 0,
        input: Database::new(),
        buttons: 0,
        down: HashMap::new(),
        waiting: VecDeque::new(),
        next: Instant::now(),
        events,
        copied: String::new(),
    };
    screen.check_size()?;
    let restart = result.activation_factory;
    screen.follow(&mut framed, said, || restart.create()).await
}

fn nothing_yet(DesktopSize { width, height }: DesktopSize) -> Result<DecodedImage> {
    if !is_possible(width.into(), height.into()) {
        return Err(strange("its size"));
    }
    Ok(DecodedImage::new(PixelFormat::RgbA32, width, height))
}

async fn start<S: Line>(
    line: S,
    config: Config,
    clipboard: mpsc::UnboundedSender<Event>,
    only_with_proof: bool,
) -> Result<(ConnectionResult, Framed<tokio_rustls::client::TlsStream<S>>)> {
    static TLS: Once = Once::new();
    // It fails if something else has chosen one already, which is just as good.
    TLS.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });

    let nowhere = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let graphics = GraphicsPipelineClient::new(Box::new(Handler), None);
    let channels = DrdynvcClient::new()
        .with_max_transport_message_size(MAX_CARRIED)
        .with_dynamic_channel(graphics);
    let mut connector = ClientConnector::new(config, nowhere)
        .with_static_channel(channels)
        .with_static_channel(CliprdrClient::new(Box::new(Clipboard(clipboard))));
    let mut framed = Framed::new(line);
    let upgrade = connect_begin(&mut framed, &mut connector)
        .await
        .map_err(refused)?;
    let ClientConnectorState::EnhancedSecurityUpgrade { selected_protocol } = &connector.state
    else {
        return Err(strange("how it keeps this private"));
    };
    if selected_protocol.is_standard_rdp_security() {
        return Err(ScreenError::Unsupported(
            "This device only offers an old kind of remote desktop that isn't safe.",
        ));
    }
    let proof = SecurityProtocol::HYBRID | SecurityProtocol::HYBRID_EX;
    if only_with_proof && !selected_protocol.intersects(proof) {
        return Err(strange("it wants the password itself"));
    }
    // Devices make their certificates up themselves, so there is nothing to
    // compare one with. That it is the right device is known from its SSH key,
    // and this connection stays inside of that one.
    let (line, certificate) =
        ironrdp_tls::upgrade(framed.into_inner_no_leftover(), "localhost").await?;
    let key = ironrdp_tls::extract_tls_server_public_key(&certificate)
        .ok_or_else(|| strange("its certificate"))?
        .to_owned();
    let upgraded = mark_as_upgraded(upgrade, &mut connector);
    let mut framed = Framed::new(line);
    let result = connect_finalize(
        upgraded,
        connector,
        &mut framed,
        &mut NoNetwork,
        "localhost".to_owned().into(),
        key,
        None,
    )
    .await
    .and_then(ironrdp::connector::ConnectionOutcome::into_connected)
    .map_err(refused)?;
    Ok((result, framed))
}

struct Screen<'a> {
    stage: ActiveStage,
    image: DecodedImage,
    view: &'a View,
    size: (u16, u16),
    /// How much came since the last complete picture.
    unfinished: usize,
    /// Which keys and buttons the device believes to be held.
    input: Database,
    buttons: u8,
    /// The keys that are held, and what they were sent as.
    down: HashMap<String, Pressed>,
    /// Letters that are still to be typed, and when the next ones are.
    waiting: VecDeque<Vec<Operation>>,
    next: Instant,
    events: mpsc::UnboundedReceiver<Event>,
    /// What someone copied last, for when it is pasted on the device.
    copied: String,
}

impl Screen<'_> {
    async fn follow<S: Line>(
        &mut self,
        framed: &mut Framed<S>,
        mut said: mpsc::Receiver<Said>,
        restart: impl Fn() -> ConnectionActivationSequence,
    ) -> Result<()> {
        loop {
            // Reading can be interrupted at any time without losing anything.
            let outputs = tokio::select! {
                read = framed.read_pdu() => {
                    let (action, data) = read?;
                    let at = framed.last_read_at();
                    let outputs = self.stage.process(&mut self.image, action, &data, at)?;
                    if action == Action::FastPath {
                        self.count(data.len(), &outputs)?;
                    }
                    outputs
                }
                said = said.recv(), if self.waiting.is_empty() => {
                    let Some(said) = said else {
                        return Ok(());
                    };
                    self.pass_on(framed, said).await?;
                    continue;
                }
                () = sleep_until(self.next), if !self.waiting.is_empty() => {
                    self.go_on(framed).await?;
                    continue;
                }
            };
            self.check_size()?;
            for output in outputs {
                match output {
                    ActiveStageOutput::ResponseFrame(frame) => framed.write_all(&frame).await?,
                    ActiveStageOutput::GraphicsUpdate(part) => self.draw(&part)?,
                    ActiveStageOutput::PointerHidden => self.view.point(Cursor::default()),
                    ActiveStageOutput::PointerBitmap(pointer) => self.view.point(Cursor {
                        x: pointer.hotspot_x.into(),
                        y: pointer.hotspot_y.into(),
                        width: pointer.width.into(),
                        height: pointer.height.into(),
                        pixels: pointer.bitmap_data.clone(),
                    }),
                    // Windows does this when the size changes or someone signs in.
                    ActiveStageOutput::DeactivateAll => {
                        self.start_again(framed, restart()).await?;
                    }
                    ActiveStageOutput::Terminate(reason) => {
                        use ironrdp::session::GracefulDisconnectReason::Other;
                        return Err(match reason {
                            Other(reason) => ScreenError::ClosedBecause(reason),
                            _ => ScreenError::Closed,
                        });
                    }
                    _ => {}
                }
            }
            self.exchange(framed).await?;
            // A device that never stops talking would keep this from ending.
            yield_now().await;
        }
    }

    /// Ends this if a picture never gets complete, because all of it is kept.
    fn count(&mut self, bytes: usize, outputs: &[ActiveStageOutput]) -> Result<()> {
        let nothing = |output: &ActiveStageOutput| matches!(output, ActiveStageOutput::ResponseFrame(frame) if frame.is_empty());
        self.unfinished = if outputs.iter().all(nothing) {
            self.unfinished + bytes + PIECE
        } else {
            0
        };
        if self.unfinished > MAX_UNFINISHED {
            return Err(strange("a picture without an end"));
        }
        Ok(())
    }

    /// Does what the device asked for about the clipboard.
    async fn exchange<S: Line>(&mut self, framed: &mut Framed<S>) -> Result<()> {
        while let Ok(event) = self.events.try_recv() {
            let text = self.copied.clone();
            match event {
                Event::Copied(text) => self.view.copied(text),
                Event::Offer => {
                    self.clipboard(framed, |board| board.initiate_copy(&offer(&text)))
                        .await?;
                }
                Event::Send => {
                    self.clipboard(framed, |board| board.submit_format_data(answer(&text)))
                        .await?;
                }
                Event::Fetch => {
                    let format = ClipboardFormatId::CF_UNICODETEXT;
                    self.clipboard(framed, |board| board.initiate_paste(format))
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// Not every device shares its clipboard, and everything else works without.
    async fn clipboard<S: Line>(
        &mut self,
        framed: &mut Framed<S>,
        work: impl FnOnce(&mut CliprdrClient) -> PduResult<CliprdrSvcMessages<Client>>,
    ) -> Result<()> {
        let Some(board) = self.stage.get_svc_processor_mut::<Cliprdr<Client>>() else {
            return Ok(());
        };
        if let Ok(messages) = work(board) {
            let frame = self.stage.process_svc_processor_messages(messages)?;
            framed.write_all(&frame).await?;
        }
        Ok(())
    }

    async fn start_again<S: Line>(
        &mut self,
        framed: &mut Framed<S>,
        mut steps: ConnectionActivationSequence,
    ) -> Result<()> {
        let mut answer = WriteBuf::new();
        let work = async {
            loop {
                answer.clear();
                let step = single_sequence_step_read(framed, &mut steps, &mut answer);
                if step.await.map_err(refused)?.size().is_some() {
                    framed.write_all(answer.filled()).await?;
                }
                if let Some(size) = finish(&steps, &mut self.stage) {
                    return size;
                }
            }
        };
        let size = timeout(SIGN_IN_TIMEOUT, work)
            .await
            .map_err(|_| ScreenError::Timeout)??;
        self.image = nothing_yet(size)?;
        self.unfinished = 0;
        self.check_size()
    }

    fn check_size(&mut self) -> Result<()> {
        let size = (self.image.width(), self.image.height());
        if size != self.size {
            self.size = size;
            if !self.view.resize(size.0.into(), size.1.into()) {
                return Err(strange("its size"));
            }
        }
        Ok(())
    }

    fn draw(&self, part: &InclusiveRectangle) -> Result<()> {
        let right = part.right.min(self.size.0.saturating_sub(1));
        let bottom = part.bottom.min(self.size.1.saturating_sub(1));
        if part.left > right || part.top > bottom {
            return Ok(());
        }
        let area = Area {
            x: part.left.into(),
            y: part.top.into(),
            width: usize::from(right - part.left) + 1,
            height: usize::from(bottom - part.top) + 1,
        };
        let stride = self.image.stride();
        let start = area.y * stride + area.x * self.image.bytes_per_pixel();
        let pixels = self.image.data().get(start..).unwrap_or_default();
        if self.view.draw(area, pixels, stride) {
            Ok(())
        } else {
            Err(strange("a picture outside of the screen"))
        }
    }

    async fn pass_on<S: Line>(&mut self, framed: &mut Framed<S>, said: Said) -> Result<()> {
        if let Said::Copied { text } = said {
            self.copied = text;
            let formats = offer(&self.copied);
            return self
                .clipboard(framed, |board| board.initiate_copy(&formats))
                .await;
        }
        self.waiting = self.operations(said).into();
        self.go_on(framed).await
    }

    /// Sends the next thing that waits. The device is listened to in between,
    /// because others use the same connection.
    async fn go_on<S: Line>(&mut self, framed: &mut Framed<S>) -> Result<()> {
        let events = self
            .input
            .apply(self.waiting.pop_front().unwrap_or_default());
        for output in self
            .stage
            .process_fastpath_input(&mut self.image, &events)?
        {
            if let ActiveStageOutput::ResponseFrame(frame) = output {
                framed.write_all(&frame).await?;
            }
        }
        self.next = Instant::now() + PAUSE;
        Ok(())
    }

    /// In groups, with a short pause between them.
    fn operations(&mut self, said: Said) -> Vec<Vec<Operation>> {
        let one = match said {
            Said::Pointer { x, y, buttons } => {
                let (x, y) = self.view.locate(x, y);
                let mut operations = vec![Operation::MouseMove(MousePosition { x, y })];
                for (bit, button) in [
                    (1, MouseButton::Left),
                    (2, MouseButton::Middle),
                    (4, MouseButton::Right),
                ] {
                    if (buttons ^ self.buttons) & bit != 0 {
                        operations.push(if buttons & bit != 0 {
                            Operation::MouseButtonPressed(button)
                        } else {
                            Operation::MouseButtonReleased(button)
                        });
                    }
                }
                self.buttons = buttons;
                operations
            }
            Said::Wheel { x, y } => [(y.saturating_neg(), true), (x, false)]
                .into_iter()
                .filter(|(steps, _)| *steps != 0)
                .flat_map(|(steps, is_vertical)| {
                    // More than two steps don't fit into one message.
                    let step = Operation::WheelRotations(WheelRotations {
                        is_vertical,
                        rotation_units: STEP * steps.signum(),
                    });
                    vec![step; steps.unsigned_abs().min(10).into()]
                })
                .collect(),
            Said::Key { code, key, down } => self.key(code, &key, down).into_iter().collect(),
            Said::Text { text } => {
                let letters: Vec<Operation> = text
                    .chars()
                    .flat_map(|letter| match letter {
                        '\r' => Vec::new(),
                        '\n' => press("Enter"),
                        '\t' => press("Tab"),
                        letter => vec![
                            Operation::UnicodeKeyPressed(letter),
                            Operation::UnicodeKeyReleased(letter),
                        ],
                    })
                    .collect();
                return letters
                    .chunks(LETTERS_AT_ONCE)
                    .map(<[Operation]>::to_vec)
                    .collect();
            }
            Said::Copied { .. } | Said::Drawn => Vec::new(),
        };
        vec![one]
    }

    /// Letters are sent as what they are, because the keyboard that the device
    /// knows may have them in other places. Shortcuts need the place itself.
    fn key(&mut self, code: String, key: &str, down: bool) -> Option<Operation> {
        let known = self.down.get(&code).copied();
        if !down {
            self.down.remove(&code);
            return Some(match known? {
                Pressed::Letter(letter) => Operation::UnicodeKeyReleased(letter),
                Pressed::Place(place) => Operation::KeyReleased(place),
            });
        }
        // While a key is held it stays what it was, even if Control follows.
        let pressed = known.or_else(|| {
            let shortcut = self.down.keys().any(|code| begins_shortcut(code));
            what_to_press(&code, key, shortcut)
        })?;
        if self.down.len() < MOST_KEYS {
            self.down.insert(code, pressed);
        }
        Some(match pressed {
            Pressed::Letter(letter) => Operation::UnicodeKeyPressed(letter),
            Pressed::Place(place) => Operation::KeyPressed(place),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pressed {
    Letter(char),
    Place(Scancode),
}

fn what_to_press(code: &str, key: &str, shortcut: bool) -> Option<Pressed> {
    let place = scancode(code).map(Pressed::Place);
    // An accent waits for its letter, and then both come as one.
    if key == "Dead" && !shortcut {
        return None;
    }
    let Some(letter) = character(key).filter(|letter| *letter != ' ') else {
        return place;
    };
    if !shortcut {
        return Some(Pressed::Letter(letter));
    }
    // The device thinks that this is an American keyboard, but "a" may be
    // somewhere else on the real one.
    let there = match letter.to_ascii_uppercase() {
        letter @ 'A'..='Z' => scancode(&format!("Key{letter}")),
        digit @ '0'..='9' => scancode(&format!("Digit{digit}")),
        _ => None,
    };
    let there = there.map(Pressed::Place);
    there.or(place).or(Some(Pressed::Letter(letter)))
}

fn press(code: &str) -> Vec<Operation> {
    let key = scancode(code).into_iter();
    key.flat_map(|key| [Operation::KeyPressed(key), Operation::KeyReleased(key)])
        .collect()
}

/// Tells the session how it goes on, once all steps are done.
fn finish(
    steps: &ConnectionActivationSequence,
    stage: &mut ActiveStage,
) -> Option<Result<DesktopSize>> {
    let ConnectionActivationState::Finalized {
        desktop_size,
        share_id,
        enable_server_pointer,
        pointer_software_rendering,
        static_channel_chunk_size,
        ..
    } = steps.connection_activation_state()
    else {
        return None;
    };
    let works = stage.reactivate(
        steps.io_channel_id(),
        steps.user_channel_id(),
        share_id,
        enable_server_pointer,
        pointer_software_rendering,
        static_channel_chunk_size,
    );
    Some(if works {
        Ok(desktop_size)
    } else {
        Err(strange("how it starts again"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_room_is_made_for_impossible_screens() {
        let size = |width, height| nothing_yet(DesktopSize { width, height });
        assert!(size(1280, 800).is_ok());
        assert!(size(32766, 32766).is_err());
        assert!(size(0, 800).is_err());
    }

    #[test]
    fn shortcuts_are_what_is_written_on_the_key() {
        let place = |code| scancode(code).map(Pressed::Place);
        assert_eq!(
            what_to_press("KeyQ", "a", false),
            Some(Pressed::Letter('a'))
        );
        assert_eq!(what_to_press("KeyQ", "a", true), place("KeyA"));
        assert_eq!(what_to_press("Digit1", "&", true), place("Digit1"));
        assert_eq!(what_to_press("KeyA", "\u{e5}", true), place("KeyA"));
        assert_eq!(what_to_press("Enter", "Enter", false), place("Enter"));
        assert_eq!(what_to_press("Space", " ", false), place("Space"));
        assert_eq!(what_to_press("", "Unidentified", false), None);
        assert_eq!(what_to_press("Quote", "Dead", false), None);
        assert_eq!(what_to_press("KeyE", "Dead", true), place("KeyE"));
    }
}
