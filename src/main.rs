use chaos_faction_rs::app::ui::GameApp;
use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "Chaos Faction 2 (Native Rust)".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = GameApp::new().await;
    loop {
        app.update_and_draw();
        next_frame().await;
    }
}
