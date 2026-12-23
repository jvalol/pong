use blitzkit::geometry::Geometry;
use blitzkit::keyboard::*;
use blitzkit::renderer::render_text::TextRenderer;
use blitzkit::sound::SoundSystem;
use blitzkit::Game;

use std::io::Cursor;

use crate::input::Input;
use crate::state::*;
use crate::system::*;

const BOUNCE_BYTES: &[u8] = include_bytes!("../res/sounds/4362__noisecollector__pongblipa-4.wav");

pub struct SoundPack {
    bounce: Cursor<&'static [u8]>,
}

impl SoundPack {
    pub fn new() -> Self {
        Self {
            bounce: Cursor::new(BOUNCE_BYTES),
        }
    }

    pub fn bounce(&self) -> rodio::Decoder<Cursor<&'static [u8]>> {
        rodio::Decoder::new(self.bounce.clone()).unwrap()
    }
}

#[derive(Debug, Copy, Clone)]
pub enum Event {
    ButtonPressed,
    BallBounce(glam::Vec2),
    Score,
}

pub struct PongGame {
    pub input: Input,
    events: Vec<Event>,
    state: State,
    serving_system: ServingSystem,
    play_system: PlaySystem,
    pause_system: PauseSystem,
    ball_system: BallSystem,
    game_over_system: GameOverSystem,
    visibility_system: VisibilitySystem,
    sound_pack: SoundPack,
    /// Whether this run is only here to be photographed, and whether it has
    /// been posed yet. See `refresh-screenshots` in the project above.
    ///
    /// The pose cannot be set before the window opens: everything here is laid
    /// out relative to the field, and the field is the window. So it waits for
    /// the first frame and then does what the menu does when you press a key.
    staged: bool,
    posed: bool,
}

impl PongGame {
    /// `staged` rather than a call to `crate::staged()`, so that a picture
    /// test can ask for the photographed state without putting
    /// `--screenshot` in its own arguments. `main` passes what the
    /// arguments say.
    pub fn new(staged: bool) -> Self {
        Self {
            input: Input::new(),
            events: Vec::new(),
            state: State::new(),
            serving_system: ServingSystem::new(),
            play_system: PlaySystem,
            pause_system: PauseSystem,
            ball_system: BallSystem,
            game_over_system: GameOverSystem,
            visibility_system: VisibilitySystem,
            sound_pack: SoundPack::new(),
            staged,
            posed: false,
        }
    }
}

impl Game for PongGame {
    /// The staged shot this game reads for itself.
    ///
    /// Declared because spec 0109 stops a run before the window on an option
    /// nothing declares. This one had been stopping since 2026-11-19 and
    /// nothing said so: `./refresh-screenshots` threw the status away and
    /// reported the picture as the one it already was.
    fn options(&self) -> blitzkit::Options {
        blitzkit::Options {
            says: "",
            each: &[blitzkit::Asked {
                name: "--screenshot",
                also: "",
                takes: "",
                says: "stage the shot this game's readme uses, and stop",
            }],
        }
    }

    fn initialize(
        &mut self,
        geometry: &mut Geometry,
        text_renderer: &mut TextRenderer,
        _sound_system: &SoundSystem,
        window_size: (f32, f32),
    ) {
        self.resized(window_size);
        self.serving_system.start(&mut self.state);
        self.state.initialize(geometry, text_renderer);
    }

    fn update(
        &mut self,
        dt: f32,
        geometry: &mut Geometry,
        text_renderer: &mut TextRenderer,
        sound_system: &SoundSystem,
    ) {
        self.state.delta_time = dt;

        // a photograph of the main menu says nothing about pong, so a staged
        // run serves itself and the picture is taken while the ball is in play
        if self.staged && !self.posed {
            self.posed = true;
            self.state.game_state = GameState::Serving;
            self.serving_system.start(&mut self.state);
        }

        for event in &self.events {
            match event {
                Event::ButtonPressed => {
                    sound_system.queue(self.sound_pack.bounce());
                }
                Event::BallBounce(_pos) => {
                    sound_system.queue(self.sound_pack.bounce());
                }
                Event::Score => {
                    sound_system.queue(self.sound_pack.bounce());
                }
            }
        }
        self.events.clear();

        self.visibility_system
            .update_state(&mut self.input, &mut self.state, &mut self.events);
        match self.state.game_state {
            GameState::Serving => {
                self.serving_system.update_state(
                    &mut self.input,
                    &mut self.state,
                    &mut self.events,
                );
                self.play_system
                    .update_state(&mut self.input, &mut self.state, &mut self.events);
                if self.state.game_state == GameState::Playing {
                    self.play_system.start(&mut self.state);
                }
            }
            GameState::Playing => {
                self.ball_system
                    .update_state(&mut self.input, &mut self.state, &mut self.events);
                self.play_system
                    .update_state(&mut self.input, &mut self.state, &mut self.events);
                if self.state.game_state == GameState::Serving {
                    self.serving_system.start(&mut self.state);
                } else if self.state.game_state == GameState::GameOver {
                    self.game_over_system.start(&mut self.state);
                }
            }
            GameState::Paused => {
                self.pause_system
                    .update_state(&mut self.input, &mut self.state, &mut self.events);
            }
            GameState::GameOver => {
                self.game_over_system.update_state(
                    &mut self.input,
                    &mut self.state,
                    &mut self.events,
                );
                if self.state.game_state == GameState::Serving {
                    // a fresh match, not a sixth point of the one just won
                    self.state.player1.score = 0;
                    self.state.player2.score = 0;
                    self.serving_system.start(&mut self.state);
                }
            }
            GameState::Quitting => {}
        }

        geometry.reset();
        text_renderer.reset();

        self.state.update(geometry, text_renderer);
    }

    fn process_keyboard(&mut self, input: KeyboardInput) {
        self.input.update(input);
    }

    fn is_quitting(&self) -> bool {
        self.state.game_state == GameState::Quitting
    }

    fn focus_changed(&mut self, focus: bool) {
        // a staged run is photographed from behind the terminal, so it never
        // has focus and pausing on losing it would photograph the pause screen
        if self.staged {
            return;
        }

        if !focus && self.state.game_state == GameState::Playing {
            self.pause_system.start(&mut self.state);
            self.state.pause_game();
        }
    }

    fn resized(&mut self, window_size: (f32, f32)) {
        self.state.layout(window_size.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How big the picture is: the engine's own size, said once there and
    /// read here, per its spec 0062.
    const WIDE: u32 = blitzkit::picture::SIZE.0;
    const TALL: u32 = blitzkit::picture::SIZE.1;

    /// A rally in play, held against a picture of it. Spec 0005.
    ///
    /// **Through the overlay call, because pong is all overlay.** Every
    /// quad it has goes into `Geometry` and it never touches `Scene`, so
    /// the 3D-only harness photographs a blank frame of it. The engine's
    /// spec 0078 is that call.
    ///
    /// **The staging was already here.** `--screenshot` serves the game to
    /// itself, because a photograph of the main menu says nothing about
    /// pong. That is the frame `refresh-screenshots` takes, so this holds
    /// the picture that is already on show.
    ///
    /// One `update` at no time at all. The serve is set up on the first
    /// one, and a `dt` of nought means the ball does not travel between
    /// that and the shutter.
    #[test]
    fn a_rally_in_play_looks_right() {
        let reference =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pictures/in-play.png");

        blitzkit::picture::drawn_with_overlay_looks_right(
            &reference,
            (WIDE, TALL),
            |renderer, geometry, text| {
                let mut game = PongGame::new(true);
                let sound = SoundSystem::silent();
                let mut scene = blitzkit::renderer::scene::Scene::new();
                let mut camera = blitzkit::camera::Camera::new();

                game.load(renderer);
                game.initialize(geometry, text, &sound, (WIDE as f32, TALL as f32));
                game.update(0.0, geometry, text, &sound);
                game.draw(&mut scene, &mut camera);

                (scene, camera)
            },
        );
    }

    fn game_in(game_state: GameState) -> PongGame {
        let mut game = PongGame::new(false);
        game.state.layout((800.0, 600.0).into());
        game.state.game_state = game_state;
        game
    }

    #[test]
    fn losing_focus_while_playing_pauses() {
        let mut game = game_in(GameState::Playing);
        game.focus_changed(false);

        assert_eq!(game.state.game_state, GameState::Paused);
        assert_eq!(
            game.state.pause_text.render_text.text,
            crate::system::PAUSED
        );
    }

    #[test]
    fn escaping_out_of_a_pause_quits() {
        let mut game = game_in(GameState::Playing);
        game.focus_changed(false);
        assert_eq!(game.state.game_state, GameState::Paused);

        game.input.esc_pressed = true;
        let mut geometry = Geometry::new();
        let mut text_renderer = TextRenderer::new();
        let sound_system = SoundSystem::silent();
        game.update(0.016, &mut geometry, &mut text_renderer, &sound_system);

        assert_eq!(game.state.game_state, GameState::Quitting);
    }

    #[test]
    fn losing_focus_while_already_over_does_nothing() {
        let mut game = game_in(GameState::GameOver);
        game.focus_changed(false);

        assert_eq!(game.state.game_state, GameState::GameOver);
    }
}
