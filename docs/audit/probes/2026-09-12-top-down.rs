//! Диагностические проверки контракта, НЕ записи запуска оригинала.
//! Временно копировать в crates/kdgame/tests/audit_20260912_top_down.rs.
//! Ожидаемые результаты сняты с 4799F0/47A1F0/46BCE0; окна не создаются.
use kdgame::core::config::SystemConfig;
use kdgame::shell::{scenes::{FilmClip, FilmScene, MenuScene}, Assets};
use skin_ui::audio::SilentPlayer;
use skin_ui::raster::Canvas;
use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{path::PathBuf, rc::Rc, time::Duration};
use winit::keyboard::KeyCode;

struct Still;
impl FrameSource for Still {
    fn next_rgba(&mut self, _: Duration) -> Option<(&[u8], u32, u32)> { Some((&[0,0,0,255],1,1)) }
    fn finished(&self) -> bool { false }
}
struct Target;
impl Scene for Target {
    fn render(&mut self, _: &mut SceneCtx) -> Canvas { Canvas::new(800,600) }
    fn as_any(&self) -> &dyn std::any::Any { self }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
}
fn films() -> FilmScene {
    FilmScene::from_clips((0..3).map(|_| FilmClip {video:Box::new(Still),audio:None}).collect(), SceneNode::Canvas(Box::new(Target)))
}
fn key(code: KeyCode) -> UiEvent { UiEvent::Key {code,state:UiElementState::Pressed,repeat:false} }
fn assets() -> Rc<Assets> {
    let base = std::env::var_os("KDR_GAME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    assert!(base.join("Data_unpacked/kdr_scripts/Scripts/interface/MainMenu.txt").is_file(), "нет контрольных ресурсов: это ошибка, не skip");
    Rc::new(Assets::new(base))
}
fn click(menu: &mut MenuScene, name: &str, ctx: &mut SceneCtx) -> SceneCmd {
    let (_, [l,t,r,b]) = menu.buttons().into_iter().find(|(n,_)| n==name).expect("кнопка должна существовать");
    menu.on_event(UiEvent::MouseMove{x:(l+r)/2,y:(t+b)/2},ctx);
    menu.on_event(UiEvent::MouseDown,ctx);
    menu.on_event(UiEvent::MouseUp,ctx)
}
#[test]
fn escape_skips_the_entire_playlist_not_one_clip() {
    let sound=SilentPlayer; let text=TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx=SceneCtx{sound:&sound,text:&text,present:None};
    assert!(matches!(films().on_event(key(KeyCode::Escape),&mut ctx),SceneCmd::Switch(_)), "Esc должен завершить весь список (46C2E6), а не один ролик");
}
#[test]
fn an_unrelated_key_does_not_skip_a_film() {
    let sound=SilentPlayer; let text=TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx=SceneCtx{sound:&sound,text:&text,present:None};
    assert!(matches!(films().on_event(key(KeyCode::KeyA),&mut ctx),SceneCmd::Continue), "46BCE0 проверяет Space/Esc, не произвольную клавишу");
}
#[test]
fn main_menu_exit_first_asks_for_confirmation() {
    let sound=SilentPlayer; let text=TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx=SceneCtx{sound:&sound,text:&text,present:None};
    let mut menu=MenuScene::open(assets(),"MainMenu",SystemConfig::default());
    assert!(!matches!(click(&mut menu,"exit",&mut ctx),SceneCmd::Quit), "4799F0 сначала показывает mm_quit; до ответа завершать процесс нельзя");
}
#[test]
fn game_menu_load_opens_the_load_form() {
    let sound=SilentPlayer; let text=TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx=SceneCtx{sound:&sound,text:&text,present:None};
    let mut menu=MenuScene::open(assets(),"GameMenu",SystemConfig::default());
    assert!(!matches!(click(&mut menu,"load",&mut ctx),SceneCmd::Continue), "кнопка load не должна оставаться пустой веткой");
}

#[test]
fn notcompleted_task_condition_accepts_an_unfinished_task() {
    use kdgame::logic::pol::{parse::parse_str, registry::RegistryBuilder, signal::SignalKind};
    let mut builder=RegistryBuilder::new();
    builder.add_file("probe.act",parse_str("counter n; trigger t = on_talk(npc) & notcompleted(dead(victim)) : inc(n);"));
    let mut registry=builder.build();
    registry.set_alive("victim",true);
    registry.take_fired();
    registry.signal(SignalKind::Talk,"npc");
    let fired=registry.take_fired();
    assert!(fired.iter().any(|event| event.name=="t"), "TaskCondition должен сравнивать состояние незавершённой задачи с 0 (62D5D0/62D840), а не оставаться вечным false");
}
